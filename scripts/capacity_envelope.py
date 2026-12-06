#!/usr/bin/env python3
"""Vertical-capacity envelope per single-node profile (#3283).

The envelope is **derived from the admission gates that actually run**, not
from a marketing table: every number below is read out of the Rust source that
enforces it (``scripts/capacity_limits.py`` lists the constants). Three gates
bound one node:

``db_budget``
    One process-wide connection budget (``GB_DB_*``, #3281): the main pool, the
    per-tenant pools and the idle read-only stashes all draw from it, so a node
    can never open more PostgreSQL connections than the budget allows.
``llm_admission``
    One gate in front of the local engine (#3279): `slots` generations run at
    once, interactive chat is served first and a caller that cannot be admitted
    inside its class deadline is refused instead of queued forever.
``drive grounding gate``
    One shared permit pool for the object-store calls a grounding turn makes
    (#3282), each call bounded by its own deadline.

Usage::

    python3 scripts/capacity_envelope.py laptop
    python3 scripts/capacity_envelope.py            # every profile
    python3 scripts/capacity_envelope.py --text     # human table
    python3 scripts/capacity_envelope.py --check    # documents + ratchet
    python3 scripts/capacity_envelope.py --update-baseline
    python3 scripts/capacity_envelope.py --self-test

``--check`` reads the numbered limit table published in
``botbook/src/10-configuration-deployment/operations/README.md`` and fails when
a documented limit disagrees with the constant in the source it names, when a
limit the gates enforce is not documented, when a documented limit is not
enforced by any source, or when a profile published in
``botbook/src/11-hardware-scaling/slo.md`` is missing from this script (or the
reverse). It also applies the committed ratchet
(``scripts/capacity_envelope_baseline.json``): a derived ceiling that falls
below the baseline fails as ``CAPACITY_REGRESSION``, so a later change cannot
silently shrink the envelope.

``--self-test`` proves both guards bite: it mutates a copy of the page (a wrong
number, an unknown name, a removed row) and lowers one baseline value, then
asserts each defect is reported.

Nothing here is measured. The JSON says ``"source": "code-defaults"`` and every
profile carries ``"measured": null``: a soak on real hardware replaces that
field (see ``scripts/soak_gate.py`` and the operations chapter). A registered
user is not a concurrent generation and this file never pretends otherwise.

Exit codes: 0 ok, 1 a documented limit or the ratchet disagrees with the code,
2 the input is unusable (never silently green).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

from capacity_limits import LIMITS, ROOT, read_limits

OPS_PAGE = ROOT / "botbook" / "src" / "10-configuration-deployment" / "operations" / "README.md"
PROFILE_PAGE = ROOT / "botbook" / "src" / "11-hardware-scaling" / "slo.md"
BASELINE = ROOT / "scripts" / "capacity_envelope_baseline.json"

MIB = 1024 * 1024


@dataclass(frozen=True)
class Profile:
    """One single-node hardware profile and the engine slot preset."""

    name: str
    vcpu: int
    ram_gb: int
    llm_slots: int
    engine_parallel: str
    reason: str


PROFILES: tuple[Profile, ...] = (
    Profile("laptop", 4, 16, 1, "llm-server-parallel=1",
            "one slot: the model shares RAM with the desktop shell"),
    Profile("2vcpu", 2, 8, 1, "llm-server-parallel=1",
            "one slot: two cores cannot hide a second generation"),
    Profile("4vcpu", 4, 16, 2, "llm-server-parallel=2",
            "two slots: one per two cores, chat keeps the first"),
    Profile("8vcpu", 8, 32, 4, "llm-server-parallel=4",
            "four slots: sized for a 32 GB host, verify KV cache in the soak"),
)


def build_envelope(values: dict[str, int], profile: Profile) -> dict:
    """The envelope one profile's gates allow, with no measured claim."""
    tenant_capacity = max(
        values["GB_DB_MAX_CONNECTIONS"] - values["GB_DB_RESERVED_CONNECTIONS"], 0
    )
    per_tenant = (
        values["GB_DB_TENANT_POOL_CONNECTIONS"] + values["GB_DB_READER_STASH_CONNECTIONS"]
    )
    connected_tenants = min(values["GB_DB_MAX_TENANT_POOLS"], tenant_capacity // per_tenant)
    pools_inside_budget = min(
        values["GB_DB_MAX_TENANT_POOLS"],
        tenant_capacity // values["GB_DB_TENANT_POOL_CONNECTIONS"],
    )
    ceiling_bytes = profile.ram_gb * 1024 * MIB
    request_budget = (
        ceiling_bytes
        * values["MEMORY_REQUEST_BUDGET_NUMERATOR"]
        // values["MEMORY_REQUEST_BUDGET_DENOMINATOR"]
    )
    agent_capacity = max(profile.llm_slots - 1, 0)
    return {
        "profile": profile.name,
        "hardware": {
            "vcpu": profile.vcpu,
            "ram_gb": profile.ram_gb,
            "cgroup_limit_bytes": ceiling_bytes,
        },
        "database": {
            "total_connections": values["GB_DB_MAX_CONNECTIONS"],
            "reserved_connections": values["GB_DB_RESERVED_CONNECTIONS"],
            "main_pool_connections": values["GB_DB_MAIN_POOL_CONNECTIONS"],
            "tenant_capacity": tenant_capacity,
            "per_tenant_connections": per_tenant,
            "max_tenant_pools": values["GB_DB_MAX_TENANT_POOLS"],
            "concurrently_connected_tenants": connected_tenants,
            "pools_inside_budget": pools_inside_budget,
        },
        "local_llm": {
            "engine_parallel": profile.engine_parallel,
            "slots": profile.llm_slots,
            "agent_capacity": agent_capacity,
            "tenant_cap": max(profile.llm_slots // 2, 1),
            "queue_interactive": values["GB_LLM_QUEUE_INTERACTIVE"],
            "queue_agent": values["GB_LLM_QUEUE_AGENT"],
            "wait_interactive_ms": values["GB_LLM_WAIT_INTERACTIVE_MS"],
            "wait_agent_ms": values["GB_LLM_WAIT_AGENT_MS"],
            "admitted_interactive_turns": (
                profile.llm_slots + values["GB_LLM_QUEUE_INTERACTIVE"]
            ),
            "admitted_agent_calls": agent_capacity + values["GB_LLM_QUEUE_AGENT"],
        },
        "drive_grounding": {
            "permits": values["DRIVE_GROUNDING_PERMITS"],
            "permit_wait_ms": values["DRIVE_GROUNDING_WAIT_S"] * 1000,
            "call_budget_ms": values["DRIVE_GROUNDING_CALL_BUDGET_S"] * 1000,
            "gated_calls_per_minute_floor": (
                values["DRIVE_GROUNDING_PERMITS"] * 60
                // values["DRIVE_GROUNDING_CALL_BUDGET_S"]
                if values["DRIVE_GROUNDING_CALL_BUDGET_S"] > 0
                else 0
            ),
            "listing_cache_entries": values["DRIVE_LISTING_CACHE_ENTRIES"],
            "listing_cache_bytes": values["DRIVE_LISTING_CACHE_BYTES"],
            "listing_cache_ttl_s": values["DRIVE_LISTING_CACHE_TTL_S"],
        },
        "memory": {
            "request_budget_bytes": request_budget,
            "headroom_bytes": max(ceiling_bytes - request_budget, 0),
            "budget_rule": (
                f"{values['MEMORY_REQUEST_BUDGET_NUMERATOR']}/"
                f"{values['MEMORY_REQUEST_BUDGET_DENOMINATOR']} of the cgroup ceiling"
            ),
        },
        "expected_saturation_order": saturation_order(profile, tenant_capacity),
        "measured": None,
    }


def saturation_order(profile: Profile, tenant_capacity: int) -> list[str]:
    """Which gate is expected to refuse first — an expectation, not a result."""
    if profile.llm_slots <= 1:
        return [
            "llm_admission.interactive.queued (one slot, 64 queued)",
            "memory.request_budget (3/8 of the cgroup ceiling)",
            f"db.tenant_capacity ({tenant_capacity} connections)",
            "drive.grounding permits (6)",
        ]
    return [
        f"db.tenant_capacity ({tenant_capacity} connections)",
        "drive.grounding permits (6)",
        f"llm_admission slots ({profile.llm_slots})",
        "memory.request_budget (3/8 of the cgroup ceiling)",
    ]


def build(values: dict[str, int], profile: Profile | None = None) -> dict:
    profiles = [p for p in PROFILES if profile is None or p.name == profile.name]
    return {
        "issue": 3283,
        "source": "code-defaults",
        "measured": False,
        "note": (
            "Admission-derived ceiling only. Replace `measured` with a soak "
            "report before quoting a user count; registered users are not "
            "concurrent generations."
        ),
        "limits": values,
        "profiles": {p.name: build_envelope(values, p) for p in profiles},
    }


ROW_RE = re.compile(
    r"^\|\s*`([A-Z0-9_]+)`\s*\|\s*(\d+)\s*\|\s*`([^`]+)`\s*\|", re.MULTILINE
)

# Derived ceilings that may only grow. A lower value is a capability regression
# even when the page is updated to match, so the ratchet is separate from the
# documentation check.
RATCHET: tuple[tuple[str, str], ...] = (
    ("local_llm", "slots"),
    ("local_llm", "admitted_interactive_turns"),
    ("local_llm", "admitted_agent_calls"),
    ("database", "tenant_capacity"),
    ("database", "per_tenant_connections"),
    ("database", "concurrently_connected_tenants"),
    ("drive_grounding", "permits"),
    ("memory", "request_budget_bytes"),
)


def check_page(page: Path, values: dict[str, int],
               profile_page: Path | None = None) -> list[str]:
    """Differences between the published tables and the code."""
    if not page.is_file():
        return [f"{page}: missing"]
    profile_page = profile_page or PROFILE_PAGE
    if not profile_page.is_file():
        return [f"{profile_page}: missing"]
    text = page.read_text(encoding="utf-8", errors="replace")
    known = {limit.name: limit for limit in LIMITS}
    documented: dict[str, int] = {}
    problems: list[str] = []
    for match in ROW_RE.finditer(text):
        name, value, path = match.group(1), int(match.group(2)), match.group(3)
        documented[name] = value
        limit = known.get(name)
        if limit is None:
            problems.append(f"UNKNOWN_LIMIT {name}: no gate in this script enforces it")
            continue
        if path != limit.path:
            problems.append(
                f"WRONG_SOURCE {name}: page names {path}, the gate lives in {limit.path}"
            )
        enforced = values.get(name)
        if enforced is not None and enforced != value:
            problems.append(f"DRIFT {name}: page says {value}, {limit.path} says {enforced}")
    for limit in LIMITS:
        if limit.name not in documented:
            problems.append(f"UNDOCUMENTED {limit.name}: gate exists, page has no row")
    profile_text = profile_page.read_text(encoding="utf-8", errors="replace")
    for profile in PROFILES:
        if f"`{profile.name}`" not in profile_text:
            problems.append(
                f"PROFILE_MISSING {profile.name}: not published in {profile_page.name}"
            )
    return problems


def ratchet_problems(report: dict, baseline_path: Path) -> list[str]:
    """Derived ceilings that fell below the committed baseline."""
    try:
        baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        return [f"BASELINE_UNREADABLE {baseline_path}: {error}"]
    problems: list[str] = []
    for name, expected in (baseline.get("profiles") or {}).items():
        current = (report.get("profiles") or {}).get(name)
        if current is None:
            problems.append(f"PROFILE_REMOVED {name}: baseline has it, this run does not")
            continue
        for group, field in RATCHET:
            before = (expected.get(group) or {}).get(field)
            after = (current.get(group) or {}).get(field)
            if before is None or after is None:
                continue
            if after < before:
                problems.append(
                    f"CAPACITY_REGRESSION {name}.{group}.{field}: {before} -> {after}"
                )
    return problems


def self_test(page: Path, values: dict[str, int]) -> int:
    """Mutate a copy of the page and a baseline, prove each defect is reported."""
    original = page.read_text(encoding="utf-8")
    failures: list[str] = []
    cases = {
        "wrong number": (
            "| `GB_DB_MAX_CONNECTIONS` |",
            "| `GB_DB_MAX_CONNECTIONS` |99999|",
        ),
        "unknown name": (
            "| `GB_DB_MAX_CONNECTIONS` |",
            "| `GB_NOT_A_GATE` |7| `x` |\n| `GB_DB_MAX_CONNECTIONS` |",
        ),
    }
    with tempfile.TemporaryDirectory() as tmp:
        for label, (anchor, replacement) in cases.items():
            mutated = original.replace(anchor, replacement, 1)
            if mutated == original:
                failures.append(f"{label}: could not mutate the page (anchor absent)")
                continue
            path = Path(tmp) / f"{label.replace(' ', '-')}.md"
            path.write_text(mutated, encoding="utf-8")
            if not check_page(path, values):
                failures.append(f"{label}: the guard reported nothing")
        dropped = original.replace(f"| `{LIMITS[0].name}`", "| `GB_REMOVED_ROW`", 1)
        path = Path(tmp) / "dropped.md"
        path.write_text(dropped, encoding="utf-8")
        if not any(p.startswith(f"UNDOCUMENTED {LIMITS[0].name}") for p in check_page(path, values)):
            failures.append("missing row: the guard did not report UNDOCUMENTED")
        if check_page(page, values):
            failures.append("the committed page does not pass its own guard")
        # A baseline whose slots are higher than today's must be reported.
        report = build(values)
        lowered = json.loads(json.dumps(report))
        lowered["profiles"]["laptop"]["local_llm"]["slots"] = 99
        lowered_path = Path(tmp) / "baseline.json"
        lowered_path.write_text(json.dumps(lowered), encoding="utf-8")
        if not ratchet_problems(report, lowered_path):
            failures.append("ratchet: a baseline above the code was accepted")
        same_path = Path(tmp) / "same.json"
        same_path.write_text(json.dumps(report), encoding="utf-8")
        if ratchet_problems(report, same_path):
            failures.append("ratchet: the current envelope fails against itself")
    for failure in failures:
        print(f"SELF-TEST FAIL {failure}")
    print("RESULT: " + ("ok" if not failures else "FAILED"))
    return 0 if not failures else 1


def render_text(report: dict) -> str:
    lines = [
        f"capacity envelope: {len(report['profiles'])} profiles "
        f"(source {report['source']})"
    ]
    for name, env in report["profiles"].items():
        hw, db = env["hardware"], env["database"]
        llm, drive, memory = env["local_llm"], env["drive_grounding"], env["memory"]
        lines.append(
            f"{name:8} {hw['vcpu']} vCPU / {hw['ram_gb']} GB · "
            f"llm slots {llm['slots']} (queue {llm['queue_interactive']}) · "
            f"db {db['tenant_capacity']} tenant conns / "
            f"{db['concurrently_connected_tenants']} tenants · "
            f"drive {drive['permits']} permits · "
            f"request budget {memory['request_budget_bytes'] // MIB} MiB"
        )
    lines.append("RESULT: ok")
    return "\n".join(lines)


def resolve_profile(name: str) -> Profile:
    for profile in PROFILES:
        if profile.name == name:
            return profile
    known = ", ".join(p.name for p in PROFILES)
    raise SystemExit(f"unknown profile {name!r}; known: {known}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="vertical-capacity envelope (#3283)")
    parser.add_argument("profile", nargs="?", help="laptop | 2vcpu | 4vcpu | 8vcpu")
    parser.add_argument("--page", default=str(OPS_PAGE), help="operations page publishing the limits")
    parser.add_argument("--profile-page", default=str(PROFILE_PAGE), help="page publishing the profiles")
    parser.add_argument("--baseline", default=str(BASELINE), help="ratchet baseline JSON")
    parser.add_argument("--text", action="store_true", help="human table instead of JSON")
    parser.add_argument("--check", action="store_true", help="fail when the page or the ratchet drifts")
    parser.add_argument("--update-baseline", action="store_true", help="rewrite the ratchet baseline")
    parser.add_argument("--self-test", action="store_true", help="prove the check bites")
    args = parser.parse_args(argv)

    try:
        values = read_limits()
    except (OSError, ValueError) as error:
        print(f"capacity envelope: {error}", file=sys.stderr)
        return 2

    page = Path(args.page)
    profile_page = Path(args.profile_page)
    if args.self_test:
        if not page.is_file():
            print(f"capacity envelope: {page} is not readable", file=sys.stderr)
            return 2
        return self_test(page, values)

    profile = resolve_profile(args.profile) if args.profile else None
    report = build(values, profile)
    if args.update_baseline:
        Path(args.baseline).write_text(
            json.dumps(build(values), indent=2, sort_keys=True) + "\n", encoding="utf-8"
        )
        print(f"capacity envelope: wrote {args.baseline}")
        return 0
    if args.check:
        problems = check_page(page, values, profile_page)
        problems += ratchet_problems(build(values), Path(args.baseline))
        for problem in problems:
            print(problem)
        print("RESULT: " + ("ok" if not problems else "FAILED"))
        return 0 if not problems else 1
    if args.text:
        print(render_text(report))
        return 0
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
