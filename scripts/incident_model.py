#!/usr/bin/env python3
"""Detection and lifecycle for the incident checklist (#3587).

The model reads the same real surfaces the recovery drill does — ``/api/health``
and, with a token, ``/api/ready`` — and enforces the ``IncidentStatus`` order
from the compliance crate. It performs no destructive action: "recover" is an
observation plus the matching runbook, never a command.
"""

from __future__ import annotations

import time
from dataclasses import dataclass, field

from recovery_common import ChecklistError, FakeClock, http_get
from recovery_fixture import HealthFixture
from incident_contract import (
    CONTAIN_RUNBOOKS,
    INCIDENT_SEVERITY,
    PHASES,
    SIGNAL_SEVERITY,
    read,
    severity_tables,
)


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
            if readiness.json.get("status") == "degraded" and not readiness.json.get("failing"):
                signals.append("status: degraded")
        if readiness.status == 401:
            evidence.append("readiness skipped: 401 (pass --token/GB_TOKEN)")

    deduplicated: list[str] = []
    for signal in signals:
        if signal and signal not in deduplicated:
            deduplicated.append(signal)
    label, minutes = severity_for(deduplicated)
    healthy = not deduplicated and not liveness.error and (
        readiness is None or not readiness.error
    )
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


def detection_for(fixture: HealthFixture) -> Detection:
    return detect(fixture.base_url)
