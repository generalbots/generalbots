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
import re
import sys
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path

from recovery_common import (
    ROOT,
    ChecklistError,
    FakeClock,
    HealthFixture,
    http_get,
)

INCIDENT_MOD = Path("botserver/crates/botcompliance/src/incident_response/mod.rs")
INCIDENT_STATUS = Path("botserver/crates/botcompliance/src/incident_response/is_active.rs")
INCIDENT_SEVERITY = Path("botserver/crates/botcompliance/src/incident_response/from_label.rs")
BOTBOOK = Path("botbook/src/09-security/incident-response.md")
RUNBOOK_DIR = Path("botbook/src/10-configuration-deployment/operations")

EXPECTED_CHAIN = (
    "New",
    "Triaging",
    "Investigating",
    "Containing",
    "Eradicating",
    "Recovering",
    "PostIncident",
    "Resolved",
    "Closed",
)


@dataclass(frozen=True)
class Phase:
    """One checklist phase, tied to a status and a runbook."""

    id: str
    status: str
    title: str
    iso_control: str
    evidence: str
    runbook: str = ""


PHASES: tuple[Phase, ...] = (
    Phase(
        "detect",
        "New",
        "Detect the signal on a real health surface",
        "A.5.25",
        "/api/health and /api/ready",
    ),
    Phase(
        "triage",
        "Triaging",
        "Score severity and start the response clock",
        "A.5.26",
        BOTBOOK.as_posix(),
        BOTBOOK.as_posix(),
    ),
    Phase(
        "contain",
        "Containing",
        "Bound the blast radius with the signal's runbook",
        "A.5.26",
        "runbook mitigation section",
        "botbook/src/10-configuration-deployment/operations/runbook-identity-secrets-outage.md",
    ),
    Phase(
        "recover",
        "Recovering",
        "Restore the service and meet the recovery objective",
        "A.5.29/A.5.30",
        "ops/recovery-objectives.yaml",
        "botbook/src/10-configuration-deployment/operations/runbook-restore-backup.md",
    ),
    Phase(
        "verify",
        "PostIncident",
        "Prove health is green and failing[] is empty",
        "A.5.27",
        "/api/ready",
        "botbook/src/10-configuration-deployment/operations/runbook-restore-backup.md",
    ),
    Phase(
        "close",
        "Closed",
        "Record lessons learned before closing",
        "A.5.27",
        "private incident log",
        BOTBOOK.as_posix(),
    ),
)

CONTAIN_RUNBOOKS = {
    "vault": "botbook/src/10-configuration-deployment/operations/runbook-identity-secrets-outage.md",
    "postgres": "botbook/src/10-configuration-deployment/operations/runbook-restore-backup.md",
    "drive": "botbook/src/10-configuration-deployment/operations/runbook-disk-and-queue.md",
    "cache": "botbook/src/10-configuration-deployment/operations/runbook-disk-and-queue.md",
    "llm": "botbook/src/10-configuration-deployment/operations/runbook-llm-outage.md",
    "api": "botbook/src/10-configuration-deployment/operations/runbook-edge-failover.md",
}

SIGNAL_SEVERITY = (
    ("vault: sealed", "Critical"),
    ("vault: uninitialized", "Critical"),
    ("postgres: probe failed", "Critical"),
    ("status: unavailable", "Critical"),
    ("database", "Critical"),
    ("drive", "High"),
    ("llm", "High"),
    ("api", "High"),
    ("status: degraded", "High"),
    ("cache", "Medium"),
)


def read(relative: Path, root: Path = ROOT) -> str:
    try:
        return (root / relative).read_text(encoding="utf-8")
    except OSError as error:
        print(f"cannot read {relative}: {error}", file=sys.stderr)
        return ""


def headings(text: str) -> set[str]:
    """Heading titles plus their first word, so `## Mitigation — disk` is Mitigation."""
    titles: set[str] = set()
    for match in re.finditer(r"^##\s+(.+)$", text, re.MULTILINE):
        title = match.group(1).strip().lower()
        titles.add(title)
        first = re.split(r"[\s—–\-]", title, maxsplit=1)[0].strip(" ,:.")
        if first:
            titles.add(first)
    return titles


def status_variants(mod_text: str) -> list[str]:
    match = re.search(r"pub enum IncidentStatus\s*\{(?P<body>.*?)\n\}", mod_text, re.DOTALL)
    if not match:
        return []
    return re.findall(r"^\s{4}([A-Z][A-Za-z]+),", match.group("body"), re.MULTILINE)


def status_chain(status_text: str) -> list[str]:
    """Follow the ``next_status`` implementation from New to Closed."""
    pairs = dict(re.findall(r"Self::(\w+)\s*=>\s*Some\(Self::(\w+)\)", status_text))
    if not pairs:
        return []
    chain = ["New"]
    while chain[-1] in pairs and len(chain) <= len(pairs) + 1:
        chain.append(pairs[chain[-1]])
    return chain


def severity_tables(severity_text: str) -> tuple[dict[str, str], dict[str, int]]:
    labels = {
        label: variant
        for variant, label in re.findall(r'Self::(\w+)\s*=>\s*"([a-z_]+)"', severity_text)
    }
    minutes = {
        variant: int(value)
        for variant, value in re.findall(r"Self::(\w+)\s*=>\s*(\d+)", severity_text)
    }
    return labels, minutes


def validate_contract(root: Path = ROOT) -> list[str]:
    """Every phase tied to a real status, runbook and severity table."""
    problems: list[str] = []
    mod_text = read(INCIDENT_MOD, root)
    status_text = read(INCIDENT_STATUS, root)
    severity_text = read(INCIDENT_SEVERITY, root)
    botbook_text = read(BOTBOOK, root)

    variants = status_variants(mod_text)
    if not variants:
        problems.append(f"{INCIDENT_MOD}: IncidentStatus variants not found")
    chain = status_chain(status_text)
    if tuple(chain) != EXPECTED_CHAIN:
        problems.append(
            f"{INCIDENT_STATUS}: next_status chain is {chain or 'unreadable'}, "
            f"expected {list(EXPECTED_CHAIN)}"
        )

    labels, minutes = severity_tables(severity_text)
    if not labels or not minutes:
        problems.append(f"{INCIDENT_SEVERITY}: severity labels or response times not found")
    for label in ("critical", "high", "medium", "low", "informational"):
        if label not in labels:
            problems.append(f"{INCIDENT_SEVERITY}: severity label {label!r} is missing")

    positions = []
    for phase in PHASES:
        if phase.status not in variants:
            problems.append(f"{phase.id}: status {phase.status!r} is not in IncidentStatus")
        if phase.status in chain:
            positions.append(chain.index(phase.status))
        else:
            problems.append(f"{phase.id}: status {phase.status!r} is not on the next_status chain")
        if phase.runbook:
            runbook = root / phase.runbook
            if not runbook.is_file():
                problems.append(f"{phase.id}: runbook {phase.runbook!r} does not exist")
            elif phase.runbook == BOTBOOK.as_posix():
                found = headings(runbook.read_text(encoding="utf-8"))
                if "roles, not people" not in found:
                    problems.append(f"{phase.id}: {phase.runbook} has no role table")
                if "intake and triage" not in found:
                    problems.append(f"{phase.id}: {phase.runbook} has no intake and triage")
            else:
                found = headings(runbook.read_text(encoding="utf-8"))
                if "diagnosis" not in found:
                    problems.append(f"{phase.id}: {phase.runbook} has no '## Diagnosis'")
                if not ({"mitigation", "recovery", "restore"} & found):
                    problems.append(f"{phase.id}: {phase.runbook} has no mitigation/recovery step")
                if "verification" not in found:
                    problems.append(f"{phase.id}: {phase.runbook} has no '## Verification'")
    if positions != sorted(positions):
        problems.append("phases are not ordered along the IncidentStatus chain")

    for name, runbook_path in CONTAIN_RUNBOOKS.items():
        if not (root / runbook_path).is_file():
            problems.append(f"containment runbook for {name!r} does not exist: {runbook_path}")

    botbook_headings = headings(botbook_text)
    if "roles, not people" not in botbook_headings:
        problems.append(f"{BOTBOOK}: the role table is missing")
    if "intake and triage" not in botbook_headings:
        problems.append(f"{BOTBOOK}: the intake and triage procedure is missing")
    return problems


def severity_for(signals: list[str]) -> tuple[str, int]:
    """Map the most severe observed signal to a label and a response time."""
    labels, minutes = severity_tables(read(INCIDENT_SEVERITY))
    chosen = "Informational"
    for prefix, severity in SIGNAL_SEVERITY:
        if any(signal == prefix or signal.startswith(prefix) for signal in signals):
            chosen = severity
            break
    variant = labels.get(chosen.lower(), chosen)
    return chosen.lower(), minutes.get(variant, 10080)


@dataclass
class Detection:
    healthy: bool
    signals: list[str]
    severity: str
    response_minutes: int
    evidence: list[str] = field(default_factory=list)


def detect(base_url: str, token: str | None = None) -> Detection:
    """Read the real liveness/readiness surfaces and name every signal."""
    signals: list[str] = []
    evidence: list[str] = []

    liveness = http_get(base_url, "/api/health", token)
    evidence.append(f"/api/health HTTP {liveness.status or 'ERR'} in {liveness.elapsed_ms:.1f}ms")
    if liveness.error:
        signals.append("api: unreachable")
    elif isinstance(liveness.json, dict):
        if liveness.status >= 500 or liveness.json.get("status") == "unavailable":
            signals.append(str(liveness.json.get("reason") or "status: unavailable"))
        elif liveness.json.get("status") == "degraded":
            signals.append("status: degraded")

    readiness = None
    if token:
        readiness = http_get(base_url, "/api/ready", token)
        evidence.append(
            f"/api/ready HTTP {readiness.status or 'ERR'} in {readiness.elapsed_ms:.1f}ms"
        )
        if isinstance(readiness.json, dict):
            for name in readiness.json.get("failing", []):
                signals.append(f"{name}: probe failed")
            for reason in readiness.json.get("reasons", []):
                signals.append(str(reason))
            if (
                readiness.json.get("status") == "degraded"
                and not readiness.json.get("failing")
            ):
                signals.append("status: degraded")

    deduplicated: list[str] = []
    for signal in signals:
        if signal and signal not in deduplicated:
            deduplicated.append(signal)
    label, minutes = severity_for(deduplicated)
    healthy = not deduplicated and not liveness.error and (
        readiness is None or not readiness.error
    )
    if readiness is not None and readiness.status == 401:
        evidence.append("readiness skipped: 401 (pass --token/GB_TOKEN)")
    return Detection(healthy, deduplicated, label, minutes, evidence)


@dataclass
class Entry:
    phase: str
    status: str
    evidence: str
    actor: str
    automated: bool
    at_ms: int


class IncidentChecklist:
    """A phase order that cannot be skipped and cannot close without learning."""

    def __init__(self, clock: FakeClock | None = None) -> None:
        self.clock = clock
        self.entries: list[Entry] = []
        self.lessons_learned = ""
        self.expected = 0

    def record(self, phase_id: str, evidence: str, actor: str, automated: bool = False) -> Entry:
        if self.expected >= len(PHASES):
            raise ChecklistError("every phase is already recorded; close the incident")
        expected = PHASES[self.expected]
        if phase_id != expected.id:
            raise ChecklistError(
                f"cannot record {phase_id!r} now: the next phase is {expected.id!r} "
                f"(status {expected.status})"
            )
        if not evidence.strip():
            raise ChecklistError(f"phase {phase_id!r} needs evidence before it is recorded")
        at_ms = self.clock() if self.clock else int(time.monotonic() * 1000)
        entry = Entry(phase_id, expected.status, evidence.strip(), actor, automated, at_ms)
        self.entries.append(entry)
        self.expected += 1
        return entry

    def close(self, lessons_learned: str) -> None:
        if self.expected < len(PHASES):
            missing = [phase.id for phase in PHASES[self.expected:]]
            raise ChecklistError(f"cannot close before: {', '.join(missing)}")
        if len(lessons_learned.split()) < 3:
            raise ChecklistError("closing needs recorded lessons learned, not a blank line")
        self.lessons_learned = lessons_learned.strip()


def run_offline_lifecycle(
    fixture: HealthFixture, checklist: IncidentChecklist, recover_service: bool = True
) -> bool:
    """Detect → triage → contain → recover → verify → close, with evidence."""
    detection = detect(fixture.base_url)
    if detection.healthy:
        return False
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
    if recover_service:
        fixture.healthy()
    checklist.record("recover", "health fixture restored to the production ok payload", "on-call")
    verified = detect(fixture.base_url)
    if not verified.healthy:
        return False
    checklist.record("verify", "; ".join(verified.evidence), "incident-commander", automated=True)
    checklist.record("close", "timeline and evidence attached to the incident record", "incident-commander")
    checklist.close("Restore the Vault before the response deadline and add a sealed-Vault alert")
    return True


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
            [entry.phase for entry in checklist.entries]
            == [phase.id for phase in PHASES],
            "the recorded order is the declared phase order",
        )
        check(
            all(entry.evidence for entry in checklist.entries),
            "every phase carries evidence",
        )
        check(checklist.lessons_learned != "", "closure records lessons learned")

        # The sealed-Vault signal is Critical and takes the source's 15-minute clock.
        fixture.fail_vault()
        sealed = detection_for(fixture)
        check(sealed.severity == "critical", "a sealed Vault triages to critical")
        check(sealed.response_minutes == 15, "critical response time comes from from_label.rs")
        fixture.healthy()

        # Phase order is enforced: detection cannot jump to recovery.
        skipped = IncidentChecklist(clock)
        skipped.record("detect", "vault: sealed", "monitor", automated=True)
        try:
            skipped.record("recover", "fixture restored", "on-call")
        except ChecklistError:
            check(True, "a skipped phase is refused")
        else:
            check(False, "a skipped phase must be refused")

        # Closure is refused until lessons learned exist.
        early = IncidentChecklist(clock)
        for phase in PHASES:
            early.record(phase.id, "evidence", "on-call")
        try:
            early.close("")
        except ChecklistError:
            check(True, "closure without lessons learned is refused")
        else:
            check(False, "closure without lessons learned must be refused")

        # Verification must fail while the service is still sealed.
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

    # Contract drift: dropping a status variant or a runbook must fail.
    import tempfile

    with tempfile.TemporaryDirectory(prefix="incident-selftest-") as directory:
        root = Path(directory)
        for path in (INCIDENT_MOD, INCIDENT_STATUS, INCIDENT_SEVERITY, BOTBOOK):
            (root / path).parent.mkdir(parents=True, exist_ok=True)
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
        (root / BOTBOOK).write_text("## Roles, not people\n\n## Intake and triage\n", encoding="utf-8")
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
        check(not validate_contract(root), "a clean incident fixture passes the contract")
        (root / INCIDENT_STATUS).write_text(
            "Self::New => Some(Self::Closed),\n", encoding="utf-8"
        )
        check(validate_contract(root), "a broken next_status chain is drift")

    for failure in failures:
        print(f"self-test FAILED: {failure}", file=sys.stderr)
    print(f"self-test: {checks - len(failures)}/{checks} checks passed")
    return 0 if not failures else 1


def detection_for(fixture: HealthFixture) -> Detection:
    return detect(fixture.base_url)


def render_text(detection: Detection | None, checklist: IncidentChecklist | None, problems: list[str]) -> str:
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
