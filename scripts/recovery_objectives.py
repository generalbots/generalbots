#!/usr/bin/env python3
"""End-to-end recovery against the declared objectives (#3586).

ISO 27001 A.5.29 (information security during disruption), A.5.30 (ICT
readiness for business continuity) and ISO 22301 expect three things to be
provable, not asserted in prose: the objective exists, the health signal that
detects its breach is real, and the recovery path was rehearsed.

This script is the executable checklist for all three:

1. **Contract** — every objective in ``ops/recovery-objectives.yaml`` names a
   route that is mounted in the Rust source, a field that the readiness payload
   actually publishes, a runbook with Diagnosis/Mitigation/Verification
   headings, and (when present) a rehearsal that supports ``--self-test``.
2. **Drill** — the same objectives are exercised against an HTTP surface with
   the production payload shape, from failure through recovery to a healthy
   verdict, measuring elapsed time against the objective's RTO and the backup
   age against its RPO.
3. **Live** — ``--live`` repeats the observation against a running botserver
   (``http://localhost:8080`` by default) and reports the verdict per
   objective. Readiness is authenticated; pass ``--token`` or ``GB_TOKEN``.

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
import re
import sys
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Callable

from recovery_common import (
    DEFAULT_OBJECTIVES,
    DEGRADED,
    FAILED,
    HEALTHY,
    ROOT,
    FakeClock,
    HealthFixture,
    Objective,
    Observation,
    classify,
    http_get,
    load_objectives,
    render_snapshot,
)

API_SETUP = Path("botserver/src/main_module/routes/api_setup.rs")
HEALTH = Path("botserver/src/main_module/health.rs")
READINESS = Path("botserver/src/main_module/readiness.rs")
URLS = Path("botserver/crates/botcore/src/urls/users.rs")
OPS = Path("botserver/crates/botsettings/src/ops.rs")

# Every endpoint an objective may name must be mounted in the source that owns
# it. A route that exists only in this YAML is not a recovery surface.
ROUTE_CONTRACT: dict[str, tuple[tuple[Path, str], ...]] = {
    "/health": ((API_SETUP, '.route("/health"'),),
    "/api/health": (
        (API_SETUP, ".route(ApiUrls::HEALTH"),
        (URLS, 'const HEALTH'),
        (URLS, '"/api/health"'),
    ),
    "/api/ready": ((API_SETUP, '.route("/api/ready"'),),
    "/ready": ((API_SETUP, '.route("/ready"'),),
    "/api/ops/status": ((OPS, '.route("/api/ops/status"'),),
    "/api/ops/services/health": ((OPS, '.route("/api/ops/services/health"'),),
}

STATUS_SOURCE = {
    "/api/health": (HEALTH, '"status": status'),
    "/api/ready": (READINESS, '"status": verdict.status'),
    "/ready": (READINESS, '"status": verdict.status'),
}
OPS_SERVICES = ('("api"', '("database"', '("cache"', '("drive"')


def dependencies_block(readiness_text: str) -> set[str]:
    """The dependency names the readiness payload actually publishes."""
    match = re.search(r'"dependencies"\s*:\s*\{(?P<body>.*?)\n\s*\}', readiness_text, re.DOTALL)
    if not match:
        return set()
    return set(re.findall(r'"([a-z_]+)"\s*:', match.group("body")))


def headings(text: str) -> set[str]:
    return {
        match.group(1).strip().lower()
        for match in re.finditer(r"^##\s+(.+)$", text, re.MULTILINE)
    }


def validate_contract(objectives: list[Objective], root: Path = ROOT) -> list[str]:
    """Return every drift between an objective and the code it claims to use."""
    problems: list[str] = []

    texts: dict[Path, str] = {}
    def source(relative: Path) -> str:
        if relative not in texts:
            try:
                texts[relative] = (root / relative).read_text(encoding="utf-8")
            except OSError as error:
                problems.append(f"{relative}: {error}")
                texts[relative] = ""
        return texts[relative]

    seen: set[str] = set()
    plain_dependencies = dependencies_block(source(READINESS))
    for objective in objectives:
        if objective.id in seen:
            problems.append(f"{objective.id}: duplicated objective id")
        seen.add(objective.id)

        contract = ROUTE_CONTRACT.get(objective.endpoint)
        if contract is None:
            problems.append(
                f"{objective.id}: endpoint {objective.endpoint!r} is not a known health route"
            )
        else:
            for relative, marker in contract:
                if marker not in source(relative):
                    problems.append(
                        f"{objective.id}: {relative} no longer mounts {objective.endpoint!r} "
                        f"(missing {marker!r})"
                    )

        status_contract = STATUS_SOURCE.get(objective.endpoint)
        if status_contract and status_contract[1] not in source(status_contract[0]):
            problems.append(
                f"{objective.id}: {status_contract[0]} no longer publishes "
                f"{status_contract[1]!r}"
            )

        probe = objective.probe
        if probe.startswith("dependencies."):
            parts = probe.split(".")
            if len(parts) != 3 or parts[2] != "status":
                problems.append(f"{objective.id}: probe {probe!r} is not dependencies.<name>.status")
            elif parts[1] not in plain_dependencies:
                problems.append(
                    f"{objective.id}: readiness does not publish dependency {parts[1]!r} "
                    f"(has: {sorted(plain_dependencies)})"
                )
        elif probe == "services":
            for marker in OPS_SERVICES:
                if marker not in source(OPS):
                    problems.append(
                        f"{objective.id}: ops dashboard no longer publishes service {marker!r}"
                    )
        elif probe != "status":
            problems.append(f"{objective.id}: probe {probe!r} is not a known payload field")

        runbook = root / objective.runbook
        if not runbook.is_file():
            problems.append(f"{objective.id}: runbook {objective.runbook!r} does not exist")
        else:
            runbook_headings = headings(runbook.read_text(encoding="utf-8"))
            if "diagnosis" not in runbook_headings:
                problems.append(f"{objective.id}: runbook has no '## Diagnosis' section")
            if not ({"mitigation", "recovery", "restore"} & runbook_headings):
                problems.append(
                    f"{objective.id}: runbook has no Mitigation/Recovery/Restore section"
                )
            if "verification" not in runbook_headings:
                problems.append(f"{objective.id}: runbook has no '## Verification' section")

        if objective.rehearsal:
            rehearsal = objective.rehearsal.split()[0]
            rehearsal_path = root / rehearsal
            if not rehearsal_path.is_file():
                problems.append(f"{objective.id}: rehearsal {rehearsal!r} does not exist")
            elif rehearsal_path.suffix in (".py", ".sh"):
                text = rehearsal_path.read_text(encoding="utf-8")
                if "--self-test" not in text and "--verify-only" not in text:
                    problems.append(
                        f"{objective.id}: rehearsal {rehearsal!r} has no offline self-test"
                    )

    return problems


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
        passes = recovered and elapsed <= deadline and rpo_ok is not False
        results.append(
            ObjectiveResult(
                objective=objective.id,
                tier=objective.tier,
                initial=initial_state,
                final=final_state,
                recovered=recovered,
                elapsed_ms=elapsed,
                rto_ms=deadline,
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

    # Contract drift: a runbook that is not on disk and a route that is not mounted.
    import tempfile

    with tempfile.TemporaryDirectory(prefix="recovery-selftest-") as directory:
        fixture_root = Path(directory)
        (fixture_root / "botserver/src/main_module/routes").mkdir(parents=True)
        (fixture_root / API_SETUP).write_text(
            '.route("/health", get(x))\n'
            '.route("/api/ready", get(x))\n.route("/ready", get(x))\n'
            '.route(ApiUrls::HEALTH, get(x))\n',
            encoding="utf-8",
        )
        (fixture_root / URLS).parent.mkdir(parents=True)
        (fixture_root / URLS).write_text('const HEALTH: &str = "/api/health";', encoding="utf-8")
        (fixture_root / HEALTH).write_text('"status": status,', encoding="utf-8")
        (fixture_root / READINESS).parent.mkdir(parents=True, exist_ok=True)
        (fixture_root / READINESS).write_text(
            '"status": verdict.status,\n"dependencies": {\n'
            '    "postgres": postgres,\n    "cache": cache,\n'
            '    "drive": drive,\n    "llm": llm,\n    "vault": vault\n}',
            encoding="utf-8",
        )
        (fixture_root / OPS).parent.mkdir(parents=True, exist_ok=True)
        (fixture_root / OPS).write_text(
            '.route("/api/ops/status", get(x))\n'
            '.route("/api/ops/services/health", get(x))\n'
            '("api", db, "HTTP API"), ("database", db, "PostgreSQL"), '
            '("cache", c, "Valkey"), ("drive", d, "OtterIO")',
            encoding="utf-8",
        )
        runbook = fixture_root / objectives[0].runbook
        runbook.parent.mkdir(parents=True)
        runbook.write_text("## Diagnosis\n\n## Mitigation\n\n## Verification\n", encoding="utf-8")
        clean_fixture = [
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
        ]
        check(
            not validate_contract(clean_fixture, fixture_root),
            "a clean fixture tree passes the contract",
        )
        runbook.unlink()
        check(validate_contract(clean_fixture, fixture_root), "a missing runbook is drift")
        runbook.parent.mkdir(parents=True, exist_ok=True)
        runbook.write_text("## Diagnosis\n\n## Mitigation\n\n## Verification\n", encoding="utf-8")
        broken = fixture_root / READINESS
        broken.write_text('"status": verdict.status,\n"dependencies": {', encoding="utf-8")
        check(
            validate_contract(clean_fixture, fixture_root) == [],
            "a non-readiness objective ignores the dependency block",
        )
        dependency = Objective(
            id="fixture-db",
            service="postgres",
            endpoint="/api/ready",
            probe="dependencies.postgres.status",
            healthy=("ok",),
            degraded=(),
            rto_minutes=5,
            rpo_minutes=5,
            runbook=objectives[0].runbook,
        )
        check(
            validate_contract([dependency], fixture_root),
            "a dependency probe absent from the payload is drift",
        )

    # Drill: the real production payloads, served over HTTP by the fixture.
    with HealthFixture() as fixture:
        clock = FakeClock()
        by_id = {objective.id: objective for objective in objectives}

        def probe(objective: Objective) -> Observation:
            return http_get(fixture.base_url, objective.endpoint)

        def tick() -> None:
            clock.advance(15_000)

        fixture.fail_vault()
        vault = by_id["vault"]
        results = run_drill(
            [vault], probe, clock, tick, lambda _objective: fixture.healthy(),
            max_wait_ms=vault.rto_ms,
        )
        check(results[0].passes, "a recovery inside the RTO passes the objective")
        check(results[0].initial == FAILED, "the sealed Vault is detected as a failure")

        # Recovery that lands after the RTO must fail, naming the objective.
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

        # Degraded is not healthy for a tier-1 objective, but is evidence for tier 2.
        fixture.degrade_cache()
        cache = by_id["cache"]
        degraded = classify(cache, http_get(fixture.base_url, cache.endpoint))
        check(degraded.state == DEGRADED, "a failing optional dependency is degraded, not ok")
        readiness = by_id["readiness"]
        readiness_verdict = classify(readiness, http_get(fixture.base_url, readiness.endpoint))
        check(readiness_verdict.state == DEGRADED, "readiness answers degraded for an optional fault")

        # RPO: a stale backup fails a data objective even when the RTO passed.
        fixture.healthy()
        database = by_id["database"]
        clock = FakeClock()
        stale = run_drill([database], probe, clock, lambda: None, lambda _o: None, last_backup_minutes_ago=20)
        check(not stale[0].passes, "a backup older than the RPO fails the database objective")
        fresh = run_drill([database], probe, clock, lambda: None, lambda _o: None, last_backup_minutes_ago=1)
        check(fresh[0].passes, "a backup inside the RPO passes the database objective")

        # Ops dashboard: HTML rows are parsed, and an unhealthy row is a failure.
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

        def probe(objective: Objective) -> Observation:
            token = args.token or None
            if objective.needs_authentication and not token:
                return Observation(
                    objective.endpoint, 401, "", 0.0,
                    "no --token/GB_TOKEN; authenticated readiness was not read",
                )
            return http_get(args.base_url, objective.endpoint, token)

        results = run_drill(
            selected,
            probe,
            lambda: int(time.monotonic() * 1000),
            lambda: time.sleep(0.25),
            lambda _objective: None,
            last_backup_minutes_ago=args.last_backup_minutes_ago,
            max_wait_ms=args.wait_seconds * 1000,
        )
        if not args.token and any(o.needs_authentication for o in selected):
            print(
                "recovery_objectives: warning — set --token/GB_TOKEN to judge /api/ready objectives",
                file=sys.stderr,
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
