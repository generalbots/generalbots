#!/usr/bin/env python3
"""Approved recovery-exercise objectives and shared parsing for #3586.

The objectives are the source of truth for the two business measurements:
recovery time (RTO) and recovery point (RPO), per critical workflow. They also
name the service owners and the six dependencies that an exercise must restore
and verify: authentication, database, object storage, key recovery, search
indexes and queues. Degraded operation and escalation criteria are required so
a missed objective has a defined consequence instead of a silent retry.

This is the schema for the end-to-end exercise record. The operational health
objectives used by ``scripts/recovery_objectives.py`` stay in
``ops/recovery-objectives.yaml``; they prove the detection surface, not that a
saved document and a pending workflow survived a restore.
"""

from __future__ import annotations

from datetime import datetime, timezone
from typing import Any

DEPENDENCIES = (
    "authentication",
    "database",
    "object_storage",
    "key_recovery",
    "search_indexes",
    "queues",
)
STEP_REQUIREMENTS = {
    "saved_document": ("restore", "sign_in", "access_check", "reopen"),
    "pending_workflow": ("restore", "sign_in", "access_check", "reopen", "queue_resume"),
}
INTEGRITY_KINDS = (
    "schema",
    "row_counts",
    "tenant_isolation",
    "document_checksum",
    "queue_state",
)
PRIVATE_PREFIXES = ("private:", "restricted:")


def text(value: Any) -> bool:
    return isinstance(value, str) and bool(value.strip())


def integer(value: Any, minimum: int = 0) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= minimum


def moment(value: Any) -> datetime | None:
    if not isinstance(value, str):
        return None
    try:
        parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return None
    return parsed.replace(tzinfo=timezone.utc) if parsed.tzinfo is None else parsed.astimezone(timezone.utc)


def evidence(value: Any) -> bool:
    return text(value) and value.strip().startswith(PRIVATE_PREFIXES)


def require(value: Any, shape: str, label: str, problems: list[str]) -> bool:
    if shape == "text" and not text(value):
        problems.append(f"{label} is required")
        return False
    if shape == "evidence" and not evidence(value):
        problems.append(f"{label} must be a restricted evidence reference (private: or restricted:)")
        return False
    if shape == "time" and moment(value) is None:
        problems.append(f"{label} must be an ISO-8601 timestamp")
        return False
    if shape == "positive" and not integer(value, 1):
        problems.append(f"{label} must be a positive integer")
        return False
    if shape == "nonnegative" and not integer(value, 0):
        problems.append(f"{label} must be a non-negative integer")
        return False
    return True


def seconds(value: Any) -> str:
    """Format a measured duration without rounding a near miss into a pass."""
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return "unavailable"
    return f"{value:.6f}".rstrip("0").rstrip(".") + "s"


def dependency_state(entry: Any, verified: bool) -> str:
    """A dependency is restored only when that fact is itself verified."""
    if not isinstance(entry, dict):
        return "missing"
    if entry.get("restored") is False:
        return "failed"
    return "restored" if entry.get("restored") is True and verified else "unverified"


def dependency_states(exercise: Any) -> dict[str, dict]:
    """Derive each dependency state once, from verified data only."""
    source = exercise.get("dependencies") if isinstance(exercise, dict) else None
    source = source if isinstance(source, dict) else {}
    states: dict[str, dict] = {}
    for name in DEPENDENCIES:
        entry = source.get(name)
        verified = (
            isinstance(entry, dict)
            and moment(entry.get("verified_at")) is not None
            and evidence(entry.get("evidence_reference"))
        )
        states[name] = {
            "state": dependency_state(entry, verified),
            "verified_at": entry.get("verified_at") if isinstance(entry, dict) else None,
            "reference": entry.get("evidence_reference") if isinstance(entry, dict) else None,
        }
    return states


def missing_measurement(objective: dict) -> dict:
    """An identified row for a required workflow that was never observed."""
    return {
        "id": objective.get("id"),
        "kind": objective.get("kind"),
        "steps": [],
        "missing": True,
        "evidence_met": False,
        "rto_seconds": None,
        "rto_objective": objective.get("rto_seconds"),
        "rpo_seconds": None,
        "rpo_objective": objective.get("rpo_seconds"),
        "rto_met": None,
        "rpo_met": None,
    }


def objective_findings(objectives: Any) -> list[str]:
    """Every reason the objectives are not approved, owned and measurable."""
    problems: list[str] = []
    if not isinstance(objectives, dict):
        return ["objectives must be a JSON object"]
    for key in ("version", "owner_role", "approved_by_role"):
        require(objectives.get(key), "text", f"objectives.{key}", problems)
    require(objectives.get("approved_at"), "time", "objectives.approved_at", problems)
    require(objectives.get("evidence_reference"), "evidence", "objectives.evidence_reference", problems)
    require(objectives.get("degraded_operation"), "text", "objectives.degraded_operation", problems)
    require(objectives.get("escalation"), "text", "objectives.escalation", problems)
    require(objectives.get("review_period_days"), "positive", "objectives.review_period_days", problems)

    dependencies = objectives.get("dependencies")
    if not isinstance(dependencies, dict):
        problems.append("objectives.dependencies must be an object")
    else:
        for name in DEPENDENCIES:
            entry = dependencies.get(name)
            if not isinstance(entry, dict):
                problems.append(f"objectives.dependencies.{name} is missing")
                continue
            require(entry.get("owner_role"), "text", f"objectives.dependencies.{name}.owner_role", problems)
            require(entry.get("recovery"), "text", f"objectives.dependencies.{name}.recovery", problems)

    workflows = objectives.get("workflows")
    if not isinstance(workflows, list) or not workflows:
        problems.append("objectives.workflows must list the critical workflows")
        return problems
    seen: set[str] = set()
    kinds: set[str] = set()
    for index, workflow in enumerate(workflows):
        label = f"objectives.workflows[{index}]"
        if not isinstance(workflow, dict):
            problems.append(f"{label} must be an object")
            continue
        identifier = workflow.get("id")
        if not text(identifier):
            problems.append(f"{label}.id is required")
        elif identifier in seen:
            problems.append(f"{label}.id `{identifier}` is duplicated")
        else:
            seen.add(identifier)
        kind = workflow.get("kind")
        if not isinstance(kind, str) or kind not in STEP_REQUIREMENTS:
            problems.append(f"{label}.kind must be one of {', '.join(STEP_REQUIREMENTS)}")
        else:
            kinds.add(kind)
        require(workflow.get("business_impact"), "text", f"{label}.business_impact", problems)
        require(workflow.get("owner_role"), "text", f"{label}.owner_role", problems)
        require(workflow.get("rto_seconds"), "positive", f"{label}.rto_seconds", problems)
        require(workflow.get("rpo_seconds"), "nonnegative", f"{label}.rpo_seconds", problems)
    for kind in STEP_REQUIREMENTS:
        if kind not in kinds:
            problems.append(f"objectives must include a `{kind}` critical workflow")
    return problems


def objectives_template() -> dict:
    return {
        "version": "REPLACE-WITH-APPROVED-VERSION",
        "owner_role": "REPLACE",
        "approved_by_role": "REPLACE",
        "approved_at": "REPLACE-ISO-8601",
        "review_period_days": 0,
        "evidence_reference": "private:REPLACE",
        "degraded_operation": "REPLACE-DEGRADED-MODE",
        "escalation": "REPLACE-ESCALATION-CRITERIA",
        "dependencies": {
            name: {"owner_role": "REPLACE", "recovery": "REPLACE"}
            for name in DEPENDENCIES
        },
        "workflows": [
            {
                "id": "saved-document",
                "kind": "saved_document",
                "business_impact": "REPLACE",
                "owner_role": "REPLACE",
                "rto_seconds": 0,
                "rpo_seconds": 0,
            },
            {
                "id": "pending-workflow",
                "kind": "pending_workflow",
                "business_impact": "REPLACE",
                "owner_role": "REPLACE",
                "rto_seconds": 0,
                "rpo_seconds": 0,
            },
        ],
    }


def exercise_template() -> dict:
    return {
        "exercise_id": "REPLACE",
        "objectives_version": "REPLACE",
        "approved": False,
        "isolated": False,
        "synthetic": False,
        "owner_role": "REPLACE",
        "evidence_reference": "private:REPLACE",
        "outage_started_at": "REPLACE-ISO-8601",
        "started_at": "REPLACE-ISO-8601",
        "service_restored_at": "REPLACE-ISO-8601",
        "dependencies": {
            name: {
                "restored": False,
                "verified_at": "REPLACE-ISO-8601",
                "evidence_reference": "private:REPLACE",
            }
            for name in DEPENDENCIES
        },
        "workflows": [],
        "integrity_checks": [],
        "failures": [],
        "cleanup": {
            "completed": False,
            "verified_at": "REPLACE-ISO-8601",
            "synthetic_artifacts_remaining": 1,
            "evidence_reference": "private:REPLACE",
        },
    }
