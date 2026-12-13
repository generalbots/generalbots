#!/usr/bin/env python3
"""End-to-end recovery against the declared objectives (#3586).

ISO 27001 A.5.29 (information security during disruption), A.5.30 (ICT
readiness for business continuity) and ISO 22301 expect three things to be
provable, not asserted in prose: the objective exists, the health signal that
detects its breach is real, and the recovery path was rehearsed.

This script is the executable checklist for all three:

1. **Contract** — every objective in ``ops/recovery-objectives.yaml`` names a
   route mounted in the Rust source, a field the readiness payload publishes,
   a runbook with Diagnosis/Mitigation/Verification headings, and (when
   present) a rehearsal that supports ``--self-test``.
2. **Drill** — the same objectives are exercised against an HTTP surface with
   the production payload shape, from failure through recovery to a healthy
   verdict, measuring elapsed time against the objective's RTO and the backup
   age against its RPO.
3. **Live** — ``--live`` repeats the observation against a running botserver
   (``http://localhost:8080`` by default). Readiness is authenticated; pass
   ``--token`` or ``GB_TOKEN``.

Usage::

    python3 scripts/recovery_objectives.py                    # contract only
    python3 scripts/recovery_objectives.py --self-test        # offline drill
    python3 scripts/recovery_objectives.py --live             # running server
    python3 scripts/recovery_objectives.py --live --wait-seconds 60
    python3 scripts/recovery_objectives.py --json --self-test

Exit codes: 0 pass, 1 a breach/drift, 2 unusable configuration.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import tempfile
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Callable

from recovery_common import (
    DEFAULT_OBJECTIVES,
    FAILED,
    HEALTHY,
    FakeClock,
    Objective,
    Observation,
    classify,
    http_get,
    load_objectives,
    render_snapshot,
)
from recovery_contract import validate_contract
from recovery_fixture import HealthFixture


@dataclass
class ObjectiveResult:
    objective: str
    tier: int
    initial: str
    final: str
    recovered: bool
    elapsed_ms: int
    rto_ms: int
    rpo_minutes: int
    rpo_ok: bool | None
    passes: bool
    evidence: list[str] = field(default_factory=list)


Probe = Callable[[Objective], Observation]


def run_drill(
    objectives: list[Objective],
    probe: Probe,
    clock: Callable[[], int],
    tick: Callable[[], None],
    recover: Callable[[Objective], None],
    last_backup_minutes_ago: int | None = None,
    max_wait_ms: int | None = None,
) -> list[ObjectiveResult]:
    """Drive every objective from its first observation to a verdict."""
    results: list[ObjectiveResult] = []
    for objective in objectives:
        deadline = objective.rto_ms
        if max_wait_ms is not None:
            deadline = min(deadline, max_wait_ms)
        started = clock()
        first = probe(objective)
        verdict = classify(objective, first)
        evidence = [render_snapshot(objective, first), verdict.detail]
        initial_state = verdict.state
        final_state = verdict.state
        recovered = final_state == HEALTHY

        if not recovered:
            recover(objective)
            while clock() - started < deadline:
                observation = probe(objective)
                verdict = classify(objective, observation)
                evidence.append(render_snapshot(objective, observation) + f" → {verdict.state}")
                final_state = verdict.state
                if final_state == HEALTHY:
                    recovered = True
                    break
                tick()
            if not recovered:
                evidence.append(
                    f"no healthy read within {deadline // 60_000} min "
                    f"(objective RTO {objective.rto_minutes} min)"
                )

        elapsed = clock() - started
        rpo_ok: bool | None = None
        if objective.rpo_minutes > 0 and last_backup_minutes_ago is not None:
            rpo_ok = last_backup_minutes_ago <= objective.rpo_minutes
            if not rpo_ok:
                evidence.append(
                    f"backup is {last_backup_minutes_ago} min old; RPO is {objective.rpo_minutes} min"
                )
        passes = recovered and elapsed <= objective.rto_ms and rpo_ok is not False
        results.append(
            ObjectiveResult(
                objective=objective.id,
                tier=objective.tier,
                initial=initial_state,
                final=final_state,
                recovered=recovered,
                elapsed_ms=elapsed,
                rto_ms=objective.rto_ms,
                rpo_minutes=objective.rpo_minutes,
                rpo_ok=rpo_ok,
                passes=passes,
                evidence=evidence,
            )
        )
    return results


def render_text(results: list[ObjectiveResult], problems: list[str]) -> str:
    lines = []
    if problems:
        lines.append(f"recovery objectives: {len(problems)} contract problem(s)")
        lines.extend(f"  DRIFT {problem}" for problem in problems)
    if not results and not problems:
        lines.append("recovery objectives: contract ok")
    for result in results:
        status = "PASS" if result.passes else "FAIL"
        rpo = "n/a" if result.rpo_ok is None else ("PASS" if result.rpo_ok else "FAIL")
        lines.append(
            f"  {status} {result.objective} tier={result.tier} "
            f"{result.initial}→{result.final} {result.elapsed_ms}ms "
            f"(RTO {result.rto_ms}ms, RPO {rpo})"
        )
        if not result.passes:
            lines.extend(f"    {item}" for item in result.evidence[-4:])
    if results:
        passed = sum(1 for result in results if result.passes)
        lines.append(
            f"RESULT: {'ok' if passed == len(results) and not problems else 'FAILED'} "
            f"({passed}/{len(results)} objectives)"
        )
    return "\n".join(lines)


def _clean_fixture_tree(root: Path) -> None:
    """Build the smallest source tree the contract accepts."""
    (root / "botserver/src/main_module/routes").mkdir(parents=True, exist_ok=True)
    (root / "botserver/src/main_module").mkdir(parents=True, exist_ok=True)
    (root / "botserver/crates/botcore/src/urls").mkdir(parents=True, exist_ok=True)
    (root / "botserver/crates/botsettings/src").mkdir(parents=True, exist_ok=True)
    (root / "botserver/src/main_module/routes/api_setup.rs").write_text(
        '.route("/health", get(x))\n.route("/api/ready", get(x))\n'
        '.route("/ready", get(x))\n.route(ApiUrls::HEALTH, get(x))\n',
        encoding="utf-8",
    )
    (root / "botserver/crates/botcore/src/urls/users.rs").write_text(
        'const HEALTH: &str = "/api/health";', encoding="utf-8"
    )
    (root / "botserver/src/main_module/health.rs").write_text(
        '"status": status,', encoding="utf-8"
    )
    (root / "botserver/src/main_module/readiness.rs").write_text(
        '"status": verdict.status,\n"dependencies": {\n'
        '    "postgres": postgres,\n    "cache": cache,\n'
        '    "drive": drive,\n    "llm": llm,\n    "vault": vault\n}',
        encoding="utf-8",
    )
    (root / "botserver/crates/botsettings/src/ops.rs").write_text(
        '.route("/api/ops/status", get(x))\n.route("/api/ops/services/health", get(x))\n'
        '("api", db, "HTTP API"), ("database", db, "PostgreSQL"), '
        '("cache", c, "Valkey"), ("drive", d, "OtterIO")',
        encoding="utf-8",
    )


def self_test(objectives_path: Path) -> int:
    """Prove the contract and the drill fail closed, with no live server."""
    checks = 0
    failures: list[str] = []

    def check(condition: bool, label: str) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            failures.append(label)

    try:
        objectives = load_objectives(objectives_path)
    except (OSError, ValueError) as error:
        print(f"self-test: cannot load {objectives_path}: {error}", file=sys.stderr)
        return 1

    problems = validate_contract(objectives)
    check(not problems, f"committed objectives pass the source contract: {problems}")
    check(len(objectives) >= 6, "objectives cover every dependency and the request path")

    with tempfile.TemporaryDirectory(prefix="recovery-selftest-") as directory:
        root = Path(directory)
        _clean_fixture_tree(root)
        runbook_path = root / objectives[0].runbook
        runbook_path.parent.mkdir(parents=True, exist_ok=True)
        runbook_path.write_text("## Diagnosis\n\n## Mitigation\n\n## Verification\n", encoding="utf-8")
        fixture_objective = validate_contract(
            [
                Objective(
                    id="fixture",
                    service="botserver",
                    endpoint="/api/health",
                    probe="status",
                    healthy=("ok",),
                    degraded=(),
                    rto_minutes=5,
                    rpo_minutes=0,
                    runbook=objectives[0].runbook,
                )
            ],
            root,
        )
        check(not fixture_objective, "a clean fixture tree passes the contract")
        runbook_path.unlink()
        check(
            validate_contract(
                [
                    Objective("fixture", "botserver", "/api/health", "status", ("ok",), (), 5, 0, objectives[0].runbook)
                ],
                root,
            ),
            "a missing runbook is drift",
        )
        runbook_path.write_text("## Diagnosis\n\n## Mitigation\n\n## Verification\n", encoding="utf-8")
        dependency = Objective(
            "fixture-db", "postgres", "/api/ready", "dependencies.postgres.status",
            ("ok",), (), 5, 5, objectives[0].runbook,
        )
        (root / "botserver/src/main_module/readiness.rs").write_text(
            '"status": verdict.status,\n"dependencies": {', encoding="utf-8"
        )
        check(validate_contract([dependency], root), "a probe absent from the payload is drift")

    # Drill: the real production payloads, served over HTTP by the fixture.
    with HealthFixture() as fixture:
        clock = FakeClock()
        by_id = {objective.id: objective for objective in objectives}

        def probe(objective: Objective) -> Observation:
            return http_get(fixture.base_url, objective.endpoint)

        def tick() -> None:
            clock.advance(15_000)

        vault = by_id["vault"]
        fixture.fail_vault()
        results = run_drill(
            [vault], probe, clock, tick, lambda _objective: fixture.healthy(),
            max_wait_ms=vault.rto_ms,
        )
        check(results[0].passes, "a recovery inside the RTO passes the objective")
        check(results[0].initial == FAILED, "the sealed Vault is detected as a failure")

        clock = FakeClock()
        fixture.fail_vault()
        restore_at = vault.rto_ms + 15_000

        def late_probe(objective: Objective) -> Observation:
            if clock() >= restore_at:
                fixture.healthy()
            return http_get(fixture.base_url, objective.endpoint)

        late = run_drill([vault], late_probe, clock, tick, lambda _objective: None)
        check(not late[0].passes, "a recovery after the RTO fails the objective")
        check(late[0].final == FAILED, "the late drill still records the failed state")

        fixture.degrade_cache()
        cache = by_id["cache"]
        cache_state = classify(cache, http_get(fixture.base_url, cache.endpoint))
        check(cache_state.state == FAILED, "a failing optional dependency fails its objective")
        readiness = by_id["readiness"]
        readiness_verdict = classify(readiness, http_get(fixture.base_url, readiness.endpoint))
        check(readiness_verdict.state == "degraded", "readiness answers degraded for an optional fault")

        fixture.healthy()
        database = by_id["database"]
        stale = run_drill([database], probe, FakeClock(), lambda: None, lambda _o: None, last_backup_minutes_ago=20)
        check(not stale[0].passes, "a backup older than the RPO fails the database objective")
        fresh = run_drill([database], probe, FakeClock(), lambda: None, lambda _o: None, last_backup_minutes_ago=1)
        check(fresh[0].passes, "a backup inside the RPO passes the database objective")

        fixture.set_html("/api/ops/services/health", '<div class="service-row" data-service="database"><span class="service-dot unhealthy"></span><span class="service-status unhealthy">Unreachable</span></div>')
        ops = classify(by_id["ops_services"], http_get(fixture.base_url, "/api/ops/services/health"))
        check(ops.state == FAILED, "an unhealthy ops-dashboard row fails the objective")
        fixture.healthy()
        ops = classify(by_id["ops_services"], http_get(fixture.base_url, "/api/ops/services/health"))
        check(ops.state == HEALTHY, "all-healthy ops rows pass the objective")

    for failure in failures:
        print(f"self-test FAILED: {failure}", file=sys.stderr)
    print(f"self-test: {checks - len(failures)}/{checks} checks passed")
    return 0 if not failures else 1


def run(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Recovery objectives and end-to-end drill (#3586).")
    parser.add_argument("--objectives", default=str(DEFAULT_OBJECTIVES), help="objective file")
    parser.add_argument("--live", action="store_true", help="probe a running botserver")
    parser.add_argument("--base-url", default=os.environ.get("GB_HEALTH_URL", "http://localhost:8080"))
    parser.add_argument("--token", default=os.environ.get("GB_TOKEN", ""), help="bearer token for /api/ready")
    parser.add_argument("--wait-seconds", type=int, default=0, help="live drill wait per objective")
    parser.add_argument("--last-backup-minutes-ago", type=int, help="backup age for the RPO check")
    parser.add_argument("--objective", action="append", help="only drill this objective id")
    parser.add_argument("--json", action="store_true", help="print the report as JSON")
    parser.add_argument("--self-test", action="store_true", help="offline drill, fails closed")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test(Path(args.objectives))

    try:
        objectives = load_objectives(Path(args.objectives))
    except (OSError, ValueError) as error:
        print(f"recovery_objectives: {error}", file=sys.stderr)
        return 2

    problems = validate_contract(objectives)
    selected = [objective for objective in objectives if not args.objective or objective.id in args.objective]
    if args.objective and not selected:
        print(f"recovery_objectives: no objective named {args.objective}", file=sys.stderr)
        return 2

    results: list[ObjectiveResult] = []
    if args.live:
        if args.wait_seconds < 0:
            print("recovery_objectives: --wait-seconds cannot be negative", file=sys.stderr)
            return 2
        if not args.token:
            protected = [objective.id for objective in selected if objective.needs_authentication]
            if protected:
                print(
                    "recovery_objectives: warning — no --token/GB_TOKEN; skipping "
                    f"authenticated objectives: {', '.join(protected)}",
                    file=sys.stderr,
                )
            selected = [objective for objective in selected if not objective.needs_authentication]
            if not selected:
                print(
                    "recovery_objectives: nothing to probe without a token "
                    "(/api/healthy is public, /api/ready and /api/ops are authenticated)",
                    file=sys.stderr,
                )
                return 2

        def probe(objective: Objective) -> Observation:
            return http_get(args.base_url, objective.endpoint, args.token or None)

        results = run_drill(
            selected,
            probe,
            lambda: int(time.monotonic() * 1000),
            lambda: time.sleep(0.25),
            lambda _objective: None,
            last_backup_minutes_ago=args.last_backup_minutes_ago,
            max_wait_ms=args.wait_seconds * 1000,
        )

    if args.json:
        print(json.dumps({"problems": problems, "results": [asdict(r) for r in results]}, indent=2))
    else:
        print(render_text(results, problems))

    if problems:
        return 1
    return 0 if all(result.passes for result in results) else 1


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
