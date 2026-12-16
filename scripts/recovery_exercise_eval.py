#!/usr/bin/env python3
"""Evaluate a recovery exercise against the approved objectives (#3586).

This module is the check, not a test: it consumes the record produced by an
approved isolated exercise and refuses to pass a manifest self-test, an
incomplete trace, a missed RTO or RPO, an unverified dependency or a cleanup
that left synthetic artifacts behind. It reports elapsed recovery time and the
newest recoverable transaction (the actual recovery point) separately.
"""

from __future__ import annotations

from datetime import datetime, timedelta
from typing import Any

from recovery_exercise_report import render_report
from recovery_exercise_schema import (
    DEPENDENCIES,
    INTEGRITY_KINDS,
    STEP_REQUIREMENTS,
    dependency_states,
    integer,
    missing_measurement,
    moment,
    objective_findings,
    require,
    seconds,
    text,
)

__all__ = ["evaluate", "render_report", "workflow_findings"]


def workflow_findings(
    workflow: dict, objective: dict, bounds: dict
) -> tuple[list[str], dict]:
    """Check one complete trace and return its two independent measurements.

    ``bounds`` carries the parsed exercise timestamps (outage, exercise start and
    service restoration). Invalid evidence is classified before a duration is
    calculated, so a trace from another day cannot be clamped into a zero-second
    RTO or RPO. A genuinely measured zero is still reported as zero.
    """
    problems: list[str] = []
    evidence_problems: list[str] = []
    outage = bounds.get("outage")
    started = bounds.get("started")
    service = bounds.get("service")

    def note(message: str, evidence_issue: bool = True) -> None:
        problems.append(message)
        if evidence_issue:
            evidence_problems.append(message)

    def require_evidence(value: Any, shape: str, label: str) -> None:
        before = len(problems)
        require(value, shape, label, problems)
        evidence_problems.extend(problems[before:])

    identifier = objective.get("id")
    kind = objective.get("kind")
    if workflow.get("kind") != kind:
        note(f"workflow `{identifier}` kind is `{workflow.get('kind')}`, expected `{kind}`")
    ready = moment(workflow.get("ready_at"))
    if ready is None:
        note(f"workflow `{identifier}`.ready_at is required", evidence_issue=False)
    newest = moment(workflow.get("newest_recoverable_at"))
    if newest is None:
        note(f"workflow `{identifier}`.newest_recoverable_at is required", evidence_issue=False)

    trace = workflow.get("trace")
    steps: dict[str, dict] = {}
    times: list[datetime] = []
    if not isinstance(trace, list) or not trace:
        note(f"workflow `{identifier}`.trace must record the recovery steps")
    else:
        for index, entry in enumerate(trace):
            label = f"workflow `{identifier}`.trace[{index}]"
            if not isinstance(entry, dict):
                note(f"{label} must be an object")
                continue
            step = entry.get("step")
            if not text(step):
                note(f"{label}.step is required")
                continue
            if step in steps:
                note(f"workflow `{identifier}` repeats step `{step}`")
            steps[step] = entry
            require_evidence(entry.get("evidence_reference"), "evidence", f"{label}.evidence_reference")
            at = moment(entry.get("at"))
            if at is None:
                note(f"{label}.at must be an ISO-8601 timestamp")
            else:
                times.append(at)
            if entry.get("ok") is not True:
                note(f"workflow `{identifier}` step `{step}` did not succeed")
    chronological = len(times) == len(trace or []) and times == sorted(times)
    if len(times) == len(trace or []) and not chronological:
        note(f"workflow `{identifier}` trace must be chronological")
    for step in STEP_REQUIREMENTS.get(kind, ()) if isinstance(kind, str) else ():
        if step not in steps:
            note(f"workflow `{identifier}` is missing the `{step}` step")

    sign_in = steps.get("sign_in", {})
    if sign_in:
        if sign_in.get("signed_in") is not True:
            note(f"workflow `{identifier}` sign-in did not complete")
        if sign_in.get("tenant_matches") is not True:
            note(f"workflow `{identifier}` sign-in did not preserve the synthetic tenant")
        require_evidence(sign_in.get("synthetic_identity"), "text", f"workflow `{identifier}` sign-in identity")
    access = steps.get("access_check", {})
    if access:
        if access.get("own_access") not in ("granted", "allowed"):
            note(f"workflow `{identifier}` owner access was not granted")
        if access.get("other_tenant_access") not in ("denied", "not_found"):
            note(f"workflow `{identifier}` cross-tenant access must be denied")
        if access.get("scope_matches") is not True:
            note(f"workflow `{identifier}` access check did not confirm the restored scope")
    reopen = steps.get("reopen", {})
    if reopen:
        if reopen.get("reopened") is not True:
            note(f"workflow `{identifier}` content did not reopen")
        before, after = reopen.get("checksum_before"), reopen.get("checksum_after")
        if not text(before) or not text(after) or before != after:
            note(f"workflow `{identifier}` reopened checksum does not match")
    queue = steps.get("queue_resume", {})
    if queue:
        if queue.get("safe_resume") is not True:
            note(f"workflow `{identifier}` queue resumption was not marked safe")
        if not integer(queue.get("pending_before"), 1):
            note(f"workflow `{identifier}` queue must start with pending work")
        if queue.get("resumed") != queue.get("pending_before"):
            note(f"workflow `{identifier}` did not resume every pending queue item")
        if queue.get("duplicates") != 0:
            note(f"workflow `{identifier}` queue resumed with duplicate work")
        if queue.get("lost") != 0:
            note(f"workflow `{identifier}` queue resumed with lost work")
    # Ordering: a trace outside the exercise, or readiness after the whole
    # service, is not a slow recovery — it is not a recovery measurement at all.
    trace_outside = bool(started and any(at < started for at in times))
    trace_outside = trace_outside or bool(ready and any(at > ready for at in times))
    ready_outside = bool(ready is not None and outage is not None and ready < outage)
    if ready_outside:
        note(
            f"workflow `{identifier}`: trace_outside_recovery — ready_at must not precede "
            "the outage"
        )
    elif trace_outside:
        note(
            f"workflow `{identifier}`: trace_outside_recovery — every trace step must fall "
            "between exercise start and readiness"
        )

    # The RPO marker is the last recoverable *pre-outage* commit. Equality at the
    # outage is the only genuine zero-loss case; a later marker is invalid evidence.
    rpo_reason: str | None = None
    if newest is None:
        rpo_reason = "missing_newest_recoverable_at"
    else:
        ceiling = outage
        if ready is not None and (ceiling is None or ready < ceiling):
            ceiling = ready
        if ceiling is not None and newest > ceiling:
            note(
                f"workflow `{identifier}`: invalid_recovery_point — the newest recoverable "
                "transaction must be at or before the outage and before readiness"
            )
            rpo_reason = "invalid_recovery_point"
        elif service is not None and newest > service:
            note(
                f"workflow `{identifier}`: invalid_recovery_point — the newest recoverable "
                "transaction is after service restoration"
            )
            rpo_reason = "invalid_recovery_point"

    rto_reason: str | None = None
    if ready is None:
        rto_reason = "missing_ready_at"
    elif ready_outside or trace_outside:
        rto_reason = "trace_outside_recovery"
    elif len(times) != len(trace or []):
        rto_reason = "incomplete_trace"
    elif not chronological:
        rto_reason = "trace_not_chronological"

    measurement = {
        "id": identifier,
        "kind": kind,
        "steps": [],
        "missing": False,
        "evidence_met": False,
        "rto_seconds": None,
        "rto_objective": objective.get("rto_seconds"),
        "rpo_seconds": None,
        "rpo_objective": objective.get("rpo_seconds"),
        "rto_met": None,
        "rpo_met": None,
        "rto_state": "unmeasured",
        "rpo_state": "unmeasured",
        "rto_reason": None,
        "rpo_reason": None,
    }
    if isinstance(kind, str) and kind in STEP_REQUIREMENTS:
        required = STEP_REQUIREMENTS[kind]
        measurement["steps"] = [step for step in required if step in steps]
        measurement["steps"] += sorted(set(steps) - set(required))
    if ready is not None and outage is not None and rto_reason is None:
        rto_actual = (ready - outage).total_seconds()
        rto_limit = objective.get("rto_seconds")
        measurement["rto_seconds"] = rto_actual
        measurement["rto_met"] = integer(rto_limit, 1) and rto_actual <= rto_limit
        measurement["rto_state"] = "measured"
        if not measurement["rto_met"]:
            note(
                f"workflow `{identifier}` missed its RTO: {seconds(rto_actual)} elapsed, "
                f"objective {seconds(rto_limit)} — corrective action and repeat exercise required",
                evidence_issue=False,
            )
    else:
        measurement["rto_state"] = "invalid"
        measurement["rto_reason"] = rto_reason or "unmeasured"
    if newest is not None and outage is not None and rpo_reason is None:
        rpo_actual = (outage - newest).total_seconds()
        rpo_limit = objective.get("rpo_seconds")
        measurement["rpo_seconds"] = rpo_actual
        measurement["rpo_met"] = integer(rpo_limit, 0) and rpo_actual <= rpo_limit
        measurement["rpo_state"] = "measured"
        if not measurement["rpo_met"]:
            note(
                f"workflow `{identifier}` missed its RPO: {seconds(rpo_actual)} of committed work lost, "
                f"objective {seconds(rpo_limit)} — corrective action and repeat exercise required",
                evidence_issue=False,
            )
    else:
        measurement["rpo_state"] = "invalid"
        measurement["rpo_reason"] = rpo_reason or "unmeasured"
    measurement["evidence_met"] = not evidence_problems
    return problems, measurement


def evaluate(objectives: Any, exercise: Any) -> dict:
    """Return findings plus the separate RTO and RPO measurements."""
    problems = objective_findings(objectives)
    result: dict[str, Any] = {
        "failures": problems,
        "workflows": [],
        "missed": [],
        "elapsed_service_seconds": None,
        "dependencies": {},
    }
    if problems:
        return result
    if not isinstance(exercise, dict):
        result["failures"] = ["exercise must be a JSON object"]
        return result
    result["dependencies"] = dependency_states(exercise)

    for flag in ("approved", "isolated", "synthetic"):
        if exercise.get(flag) is not True:
            problems.append(f"exercise.{flag} must be true")
    require(exercise.get("exercise_id"), "text", "exercise.exercise_id", problems)
    require(exercise.get("owner_role"), "text", "exercise.owner_role", problems)
    require(exercise.get("evidence_reference"), "evidence", "exercise.evidence_reference", problems)
    if exercise.get("objectives_version") != objectives.get("version"):
        problems.append("exercise.objectives_version must match the approved objectives version")
    if text(exercise.get("owner_role")) and exercise.get("owner_role") != objectives.get("owner_role"):
        problems.append("exercise.owner_role must be the objective owner role")

    outage = moment(exercise.get("outage_started_at"))
    started = moment(exercise.get("started_at"))
    service = moment(exercise.get("service_restored_at"))
    for value, label in ((outage, "outage_started_at"), (started, "started_at"), (service, "service_restored_at")):
        if value is None:
            problems.append(f"exercise.{label} must be an ISO-8601 timestamp")
    if outage and started and service:
        if started < outage:
            problems.append("exercise.started_at must not precede the outage")
        if service < started:
            problems.append("exercise.service_restored_at must not precede recovery start")
        if service >= outage:
            result["elapsed_service_seconds"] = (service - outage).total_seconds()

    approved_at = moment(objectives.get("approved_at"))
    review_days = objectives.get("review_period_days")
    if approved_at and started:
        if approved_at > started:
            problems.append(
                "objectives.approved_at must not follow exercise.started_at: "
                "a retrospective assessment cannot approve a past exercise"
            )
        elif integer(review_days, 1) and started > approved_at + timedelta(days=review_days):
            problems.append("objectives.approved_at is outside its review window for this exercise")

    dependencies = exercise.get("dependencies")
    if not isinstance(dependencies, dict):
        problems.append("exercise.dependencies must record every dependency restore")
    else:
        for name in DEPENDENCIES:
            entry = dependencies.get(name)
            if not isinstance(entry, dict):
                problems.append(f"exercise.dependencies.{name} is missing")
                continue
            if entry.get("restored") is not True:
                problems.append(f"exercise.dependencies.{name} was not restored")
            require(entry.get("verified_at"), "time", f"exercise.dependencies.{name}.verified_at", problems)
            require(entry.get("evidence_reference"), "evidence", f"exercise.dependencies.{name}.evidence_reference", problems)

    workflows = exercise.get("workflows")
    if not isinstance(workflows, list):
        problems.append("exercise.workflows must trace each critical workflow")
        workflows = []
    present: dict[str, dict] = {}
    for index, workflow in enumerate(workflows):
        if not isinstance(workflow, dict) or not text(workflow.get("id")):
            problems.append(f"exercise.workflows[{index}].id is required")
            continue
        if workflow["id"] in present:
            problems.append(f"exercise.workflows repeats `{workflow['id']}`")
        present[workflow["id"]] = workflow
    if not present:
        problems.append("exercise.workflows is empty: a manifest self-test alone cannot close this item")
    objective_workflows = {workflow["id"]: workflow for workflow in objectives["workflows"]}
    bounds = {"outage": outage, "started": started, "service": service}
    for identifier, objective in objective_workflows.items():
        workflow = present.get(identifier)
        if workflow is None:
            problems.append(f"exercise is missing critical workflow `{identifier}`")
            result["workflows"].append(missing_measurement(objective))
            continue
        found, measurement = workflow_findings(workflow, objective, bounds)
        problems.extend(found)
        result["workflows"].append(measurement)
        missed = [key for key in ("rto_met", "rpo_met") if measurement.get(key) is False]
        if missed:
            result["missed"].append({"workflow": identifier, "objectives": missed})
    for identifier in sorted(set(present) - set(objective_workflows)):
        problems.append(f"exercise.workflows contains `{identifier}`, which the objectives do not own")

    checks = exercise.get("integrity_checks")
    kinds: set[str] = set()
    if not isinstance(checks, list) or not checks:
        problems.append("exercise.integrity_checks must record the runtime integrity checks")
    else:
        for index, check in enumerate(checks):
            label = f"exercise.integrity_checks[{index}]"
            if not isinstance(check, dict):
                problems.append(f"{label} must be an object")
                continue
            require(check.get("name"), "text", f"{label}.name", problems)
            require(check.get("kind"), "text", f"{label}.kind", problems)
            require(check.get("evidence_reference"), "evidence", f"{label}.evidence_reference", problems)
            if check.get("passed") is not True:
                problems.append(f"{label} `{check.get('kind')}` failed")
            if text(check.get("kind")):
                kinds.add(check["kind"])
        for kind in INTEGRITY_KINDS:
            if kind not in kinds:
                problems.append(f"exercise.integrity_checks is missing a passed `{kind}` check")
        if kinds <= {"manifest", "manifest_self_test", "self_test"}:
            problems.append("integrity checks are only a manifest self-test; a real recovery trace is required")

    cleanup = exercise.get("cleanup")
    if not isinstance(cleanup, dict):
        problems.append("exercise.cleanup must record removal of the synthetic environment")
    else:
        if cleanup.get("completed") is not True:
            problems.append("exercise.cleanup did not complete")
        require(cleanup.get("verified_at"), "time", "exercise.cleanup.verified_at", problems)
        require(cleanup.get("evidence_reference"), "evidence", "exercise.cleanup.evidence_reference", problems)
        if cleanup.get("synthetic_artifacts_remaining") != 0:
            problems.append("exercise.cleanup must leave no synthetic artifacts behind")

    failures = exercise.get("failures")
    if failures is None:
        failures = []
    if not isinstance(failures, list):
        problems.append("exercise.failures must be a list")
        failures = []
    for index, failure in enumerate(failures):
        label = f"exercise.failures[{index}]"
        if not isinstance(failure, dict):
            problems.append(f"{label} must be an object")
            continue
        for key in ("summary", "decision", "owner_role", "corrective_action"):
            require(failure.get(key), "text", f"{label}.{key}", problems)
        require(failure.get("due_at"), "time", f"{label}.due_at", problems)
        if failure.get("status") == "closed":
            require(failure.get("closed_at"), "time", f"{label}.closed_at", problems)

    if result["missed"]:
        repeat = exercise.get("repeat_exercise")
        repeats = repeat if isinstance(repeat, list) else [repeat] if isinstance(repeat, dict) else []
        for missed in result["missed"]:
            match = next((entry for entry in repeats if entry.get("workflow_id") == missed["workflow"]), None)
            if match is None:
                problems.append(f"workflow `{missed['workflow']}` missed an objective and needs a repeat exercise")
                continue
            require(match.get("corrective_action"), "text", f"repeat exercise `{missed['workflow']}`.corrective_action", problems)
            require(match.get("scheduled_for"), "time", f"repeat exercise `{missed['workflow']}`.scheduled_for", problems)
            if match.get("status") != "passed":
                problems.append(f"workflow `{missed['workflow']}` repeat exercise has not passed")

    result["failures"] = problems
    return result
