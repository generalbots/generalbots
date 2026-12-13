#!/usr/bin/env python3
"""Source contract for the incident checklist (#3587).

The checklist's phases, severities and containment runbooks must match the
compliance crate and the published runbooks. This module owns the mapping and
the checks; the runtime lifecycle is in ``incident_model.py``.
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass
from pathlib import Path

from recovery_common import ROOT, headings

INCIDENT_MOD = Path("botserver/crates/botcompliance/src/incident_response/mod.rs")
INCIDENT_STATUS = Path("botserver/crates/botcompliance/src/incident_response/is_active.rs")
INCIDENT_SEVERITY = Path("botserver/crates/botcompliance/src/incident_response/from_label.rs")
BOTBOOK = Path("botbook/src/09-security/incident-response.md")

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
        "detect", "New", "Detect the signal on a real health surface", "A.5.25",
        "/api/health and /api/ready",
    ),
    Phase(
        "triage", "Triaging", "Score severity and start the response clock", "A.5.26",
        BOTBOOK.as_posix(), BOTBOOK.as_posix(),
    ),
    Phase(
        "contain", "Containing", "Bound the blast radius with the signal's runbook", "A.5.26",
        "runbook mitigation section",
        "botbook/src/10-configuration-deployment/operations/runbook-identity-secrets-outage.md",
    ),
    Phase(
        "recover", "Recovering", "Restore the service and meet the recovery objective", "A.5.29/A.5.30",
        "ops/recovery-objectives.yaml",
        "botbook/src/10-configuration-deployment/operations/runbook-restore-backup.md",
    ),
    Phase(
        "verify", "PostIncident", "Prove health is green and failing[] is empty", "A.5.27",
        "/api/ready",
        "botbook/src/10-configuration-deployment/operations/runbook-restore-backup.md",
    ),
    Phase(
        "close", "Closed", "Record lessons learned before closing", "A.5.27",
        "private incident log", BOTBOOK.as_posix(),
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
    ("vault", "Critical"),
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


def status_variants(mod_text: str) -> list[str]:
    match = re.search(r"pub enum IncidentStatus\s*\{(?P<body>.*?)\n\}", mod_text, re.DOTALL)
    if not match:
        return []
    return re.findall(r"^\s+([A-Z][A-Za-z]+),", match.group("body"), re.MULTILINE)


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
