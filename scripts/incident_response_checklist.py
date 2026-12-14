#!/usr/bin/env python3
"""Incident response from detection to recovery (#3587).

ISO 27001 A.5.24–A.5.28 asks for a plan, consistent response, evidence and
learning; A.5.29/A.5.30 ask for continuity and recovery. The code base already
has the lifecycle in ``botcompliance::incident_response`` (``IncidentStatus``
with ``next_status``) and the runbooks in ``botbook/``. This script makes the
checklist executable and keeps the two from drifting apart.

What it proves
--------------
1. **Source contract** — every phase maps to a real ``IncidentStatus`` variant,
   the ``next_status`` chain really runs New → … → Closed, severity labels and
   response minutes come from ``from_label.rs``, and every runbook cited by a
   phase exists with Diagnosis/Mitigation/Verification headings.
2. **Offline lifecycle** — a sealed Vault is detected on the real ``/health``
   and ``/api/ready`` payload shapes, triaged to Critical, contained with the
   matching runbook, recovered, verified and only then closed. Skipping a phase
   or closing without lessons learned is refused.
3. **Live detection** — ``--live`` reads a running botserver (``/api/health``
   and, with a token, ``/api/ready``) and reports the same detection, triage
   and containment plan without executing any destructive step.

Usage::

    python3 scripts/incident_response_checklist.py                  # contract
    python3 scripts/incident_response_checklist.py --self-test      # offline
    python3 scripts/incident_response_checklist.py --live           # running
    python3 scripts/incident_response_checklist.py --json --self-test

Exit codes: 0 pass (or no incident live), 1 a breach/drift, 2 usage.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import tempfile
import time
from dataclasses import asdict
from pathlib import Path

from recovery_common import ChecklistError, FakeClock
from recovery_fixture import HealthFixture
from incident_contract import (
    BOTBOOK,
    CONTAIN_RUNBOOKS,
    INCIDENT_MOD,
    INCIDENT_SEVERITY,
    INCIDENT_STATUS,
    PHASES,
    EXPECTED_CHAIN,
    validate_contract,
)
from incident_model import (
    Detection,
    IncidentChecklist,
    detect,
    detection_for,
    run_offline_lifecycle,
)


def _clean_fixture_tree(root: Path) -> None:
    """Build the smallest source tree the incident contract accepts."""
    for relative in (INCIDENT_MOD, INCIDENT_STATUS, INCIDENT_SEVERITY, BOTBOOK):
        (root / relative).parent.mkdir(parents=True, exist_ok=True)
    (root / INCIDENT_MOD).write_text(
        "pub enum IncidentStatus {\n    New,\n    Triaging,\n    Investigating,\n"
        "    Containing,\n    Eradicating,\n    Recovering,\n    PostIncident,\n"
        "    Resolved,\n    Closed,\n}\n",
        encoding="utf-8",
    )
    (root / INCIDENT_STATUS).write_text(
        "use super::*;\nimpl IncidentStatus {\n"
        + "".join(
            f"            Self::{left} => Some(Self::{right}),\n"
            for left, right in zip(EXPECTED_CHAIN, EXPECTED_CHAIN[1:])
        )
        + "            Self::Closed => None,\n}\n",
        encoding="utf-8",
    )
    (root / INCIDENT_SEVERITY).write_text(
        'Self::Critical => "critical",\nSelf::High => "high",\n'
        'Self::Medium => "medium",\nSelf::Low => "low",\n'
        'Self::Informational => "informational",\n'
        "Self::Critical => 15,\nSelf::High => 60,\nSelf::Medium => 240,\n"
        "Self::Low => 1440,\nSelf::Informational => 10080,\n",
        encoding="utf-8",
    )
    for phase in PHASES:
        if phase.runbook and phase.runbook != BOTBOOK.as_posix():
            path = root / phase.runbook
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("## Diagnosis\n\n## Mitigation\n\n## Verification\n", encoding="utf-8")
    for runbook_path in CONTAIN_RUNBOOKS.values():
        path = root / runbook_path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("## Diagnosis\n\n## Mitigation\n\n## Verification\n", encoding="utf-8")
    (root / BOTBOOK).write_text("## Roles, not people\n\n## Intake and triage\n", encoding="utf-8")


def self_test() -> int:
    checks = 0
    failures: list[str] = []

    def check(condition: bool, label: str) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            failures.append(label)

    problems = validate_contract()
    check(not problems, f"committed phases pass the source contract: {problems}")
    check(len(PHASES) == 6, "detection through closure has six phases")

    with HealthFixture() as fixture:
        clock = FakeClock()
        checklist = IncidentChecklist(clock)
        fixture.fail_vault()
        check(run_offline_lifecycle(fixture, checklist), "a sealed Vault completes detection→recovery")
        check(len(checklist.entries) == len(PHASES), "every phase records exactly one entry")
        check(
            [entry.phase for entry in checklist.entries] == [phase.id for phase in PHASES],
            "the recorded order is the declared phase order",
        )
        check(all(entry.evidence for entry in checklist.entries), "every phase carries evidence")
        check(checklist.lessons_learned != "", "closure records lessons learned")

        fixture.fail_vault()
        sealed = detection_for(fixture)
        check(sealed.severity == "critical", "a sealed Vault triages to critical")
        check(sealed.response_minutes == 15, "critical response time comes from from_label.rs")
        fixture.healthy()

        skipped = IncidentChecklist(clock)
        skipped.record("detect", "vault: sealed", "monitor", automated=True)
        try:
            skipped.record("recover", "fixture restored", "on-call")
        except ChecklistError:
            check(True, "a skipped phase is refused")
        else:
            check(False, "a skipped phase must be refused")

        early = IncidentChecklist(clock)
        for phase in PHASES:
            early.record(phase.id, "evidence", "on-call")
        try:
            early.close("")
        except ChecklistError:
            check(True, "closure without lessons learned is refused")
        else:
            check(False, "closure without lessons learned must be refused")

        fixture.fail_vault()
        still_down = IncidentChecklist(clock)
        check(
            not run_offline_lifecycle(fixture, still_down, recover_service=False),
            "a still-sealed Vault cannot complete the lifecycle",
        )
        check(
            "verify" not in [entry.phase for entry in still_down.entries],
            "an unhealthy service is never recorded as verified",
        )

    with tempfile.TemporaryDirectory(prefix="incident-selftest-") as directory:
        root = Path(directory)
        _clean_fixture_tree(root)
        check(not validate_contract(root), "a clean incident fixture passes the contract")
        (root / INCIDENT_STATUS).write_text("Self::New => Some(Self::Closed),\n", encoding="utf-8")
        check(validate_contract(root), "a broken next_status chain is drift")

    for failure in failures:
        print(f"self-test FAILED: {failure}", file=sys.stderr)
    print(f"self-test: {checks - len(failures)}/{checks} checks passed")
    return 0 if not failures else 1


def render_text(
    detection: Detection | None, checklist: IncidentChecklist | None, problems: list[str]
) -> str:
    lines: list[str] = []
    if problems:
        lines.append(f"incident checklist: {len(problems)} contract problem(s)")
        lines.extend(f"  DRIFT {problem}" for problem in problems)
    if detection is not None:
        if detection.healthy:
            lines.append("incident checklist: no incident detected (health is green)")
        else:
            lines.append(
                f"incident checklist: DETECTED severity={detection.severity} "
                f"response_due={detection.response_minutes}m signals={detection.signals}"
            )
            lines.extend(f"  evidence {item}" for item in detection.evidence)
            lines.append("  triage  assign the incident commander and start the clock")
            lines.append("  contain follow the matching runbook before changing state")
            lines.append("  recover restore the service; verify /api/ready status=ok and failing=[]")
            lines.append("  close   record lessons learned in the private incident log")
    if checklist is not None:
        lines.append(f"  phases recorded: {len(checklist.entries)}/{len(PHASES)}")
        for entry in checklist.entries:
            lines.append(f"    {entry.phase}: {entry.status} ({entry.actor})")
    if not lines:
        lines.append("incident checklist: contract ok")
    return "\n".join(lines)


def run(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Incident response detection→recovery checklist (#3587).")
    parser.add_argument("--live", action="store_true", help="detect against a running botserver")
    parser.add_argument("--base-url", default=os.environ.get("GB_HEALTH_URL", "http://localhost:8080"))
    parser.add_argument("--token", default=os.environ.get("GB_TOKEN", ""), help="bearer token for /api/ready")
    parser.add_argument("--wait-seconds", type=int, default=0, help="re-probe for this long after detection")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--self-test", action="store_true", help="offline lifecycle, fails closed")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    problems = validate_contract()
    detection = None
    checklist = None
    if args.live:
        if args.wait_seconds < 0:
            print("incident_response_checklist: --wait-seconds cannot be negative", file=sys.stderr)
            return 2
        if not args.token:
            print(
                "incident_response_checklist: warning — no --token/GB_TOKEN; "
                "dependency signals from /api/ready are not read",
                file=sys.stderr,
            )
        deadline = time.monotonic() + args.wait_seconds
        while True:
            detection = detect(args.base_url, args.token or None)
            if detection.healthy or time.monotonic() >= deadline:
                break
            time.sleep(0.5)
        checklist = IncidentChecklist()
        if detection and not detection.healthy:
            checklist.record("detect", "; ".join(detection.signals), "monitor", automated=True)
            checklist.record(
                "triage",
                f"severity={detection.severity} response_due_minutes={detection.response_minutes}",
                "incident-commander",
            )
            runbook = next(
                (path for prefix, path in CONTAIN_RUNBOOKS.items()
                 if any(signal.startswith(prefix) for signal in detection.signals)),
                CONTAIN_RUNBOOKS["api"],
            )
            checklist.record("contain", runbook, "on-call")

    if args.json:
        print(json.dumps({
            "problems": problems,
            "detection": asdict(detection) if detection else None,
            "checklist": [asdict(entry) for entry in checklist.entries] if checklist else [],
        }, indent=2))
    else:
        print(render_text(detection, checklist, problems))

    if problems:
        return 1
    if detection is None:
        return 0
    return 0 if detection.healthy else 1


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
