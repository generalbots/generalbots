#!/usr/bin/env python3
"""Source contract for the recovery objectives (#3586).

``ops/recovery-objectives.yaml`` is only evidence when its routes, payload
fields, runbooks and rehearsals exist in the repository. This module checks
that; it reads files, never a socket, so it runs on every push.
"""

from __future__ import annotations

import re
from pathlib import Path

from recovery_common import ROOT, Objective, headings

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
        (URLS, "const HEALTH"),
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
