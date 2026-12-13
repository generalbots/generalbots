#!/usr/bin/env python3
"""Evaluate a recovery exercise against the approved objectives (#3586).

This module is the check, not a test: it consumes the record produced by an
approved isolated exercise and refuses to pass a manifest self-test, an
incomplete trace, a missed RTO or RPO, an unverified dependency or a cleanup
that left synthetic artifacts behind. It reports elapsed recovery time and the
newest recoverable transaction (the actual recovery point) separately.
"""

from __future__ import annotations

from datetime import datetime
from typing import Any

from recovery_exercise_schema import (
    DEPENDENCIES,
    INTEGRITY_KINDS,
    STEP_REQUIREMENTS,
    integer,
    moment,
    objective_findings,
    require,
    text,
)


def workflow_findings(workflow: dict, objective: dict, outage: datetime, exercise: dict) -> tuple[list[str], dict]:
    """Check one complete trace and return its two independent measurements."""
    problems: list[str] = []
    identifier = objective.get("id")
    kind = objective.get("kind")
    if workflow.get("kind") != kind:
        problems.append(f"workflow `{identifier}` kind is `{workflow.get('kind')}`, expected `{kind}`")
    ready = moment(workflow.get("ready_at"))
    if ready is None:
        problems.append(f"workflow `{identifier}`.ready_at is required")
    newest = moment(workflow.get("newest_recoverable_at"))
    if newest is None:
        problems.append(f"workflow `{identifier}`.newest_recoverable_at is required")
    service = moment(exercise.get("service_restored_at"))
    if newest and service and newest > service:
        problems.append(f"workflow `{identifier}` newest recoverable transaction is after service restoration")

    trace = workflow.get("trace")
    steps: dict[str, dict] = {}
    times: list[datetime] = []
    if not isinstance(trace, list) or not trace:
        problems.append(f"workflow `{identifier}`.trace must record the recovery steps")
    else:
        for index, entry in enumerate(trace):
            label = f"workflow `{identifier}`.trace[{index}]"
            if not isinstance(entry, dict):
                problems.append(f"{label} must be an object")
                continue
            step = entry.get("step")
            if not text(step):
                problems.append(f"{label}.step is required")
                continue
            if step in steps:
                problems.append(f"workflow `{identifier}` repeats step `{step}`")
            steps[step] = entry
            require(entry.get("evidence_reference"), "evidence", f"{label}.evidence_reference", problems)
            at = moment(entry.get("at"))
            if at is None:
                problems.append(f"{label}.at must be an ISO-8601 timestamp")
            else:
                times.append(at)
            if entry.get("ok") is not True:
                problems.append(f"workflow `{identifier}` step `{step}` did not succeed")
    if len(times) == len(trace or []) and times != sorted(times):
        problems.append(f"workflow `{identifier}` trace must be chronological")
    for step in STEP_REQUIREMENTS[kind]:
        if step not in steps:
            problems.append(f"workflow `{identifier}` is missing the `{step}` step")

    sign_in = steps.get("sign_in", {})
    if sign_in:
        if sign_in.get("signed_in") is not True:
            problems.append(f"workflow `{identifier}` sign-in did not complete")
        if sign_in.get("tenant_matches") is not True:
            problems.append(f"workflow `{identifier}` sign-in did not preserve the synthetic tenant")
        require(sign_in.get("synthetic_identity"), "text", f"workflow `{identifier}` sign-in identity", problems)
    access = steps.get("access_check", {})
    if access:
        if access.get("own_access") not in ("granted", "allowed"):
            problems.append(f"workflow `{identifier}` owner access was not granted")
        if access.get("other_tenant_access") not in ("denied", "not_found"):
            problems.append(f"workflow `{identifier}` cross-tenant access must be denied")
        if access.get("scope_matches") is not True:
            problems.append(f"workflow `{identifier}` access check did not confirm the restored scope")
    reopen = steps.get("reopen", {})
    if reopen:
        if reopen.get("reopened") is not True:
            problems.append(f"workflow `{identifier}` content did not reopen")
        before, after = reopen.get("checksum_before"), reopen.get("checksum_after")
        if not text(before) or not text(after) or before != after:
            problems.append(f"workflow `{identifier}` reopened checksum does not match")
    queue = steps.get("queue_resume", {})
    if queue:
        if queue.get("safe_resume") is not True:
            problems.append(f"workflow `{identifier}` queue resumption was not marked safe")
        if not integer(queue.get("pending_before"), 1):
            problems.append(f"workflow `{identifier}` queue must start with pending work")
        if queue.get("resumed") != queue.get("pending_before"):
            problems.append(f"workflow `{identifier}` did not resume every pending queue item")
        if queue.get("duplicates") != 0:
            problems.append(f"workflow `{identifier}` queue resumed with duplicate work")
        if queue.get("lost") != 0:
            problems.append(f"workflow `{identifier}` queue resumed with lost work")
    if ready and times and ready < max(times):
        problems.append(f"workflow `{identifier}` ready_at is before its last recovery step")

    measurement = {"id": identifier, "kind": kind, "steps": []}
    if isinstance(kind, str) and kind in STEP_REQUIREMENTS:
        required = STEP_REQUIREMENTS[kind]
        measurement["steps"] = [step for step in required if step in steps]
        measurement["steps"] += sorted(set(steps) - set(required))
    if ready and newest:
        rto_actual = max(0.0, (ready - outage).total_seconds())
        rpo_actual = max(0.0, (outage - newest).total_seconds())
        rto_limit = objective.get("rto_seconds")
        rpo_limit = objective.get("rpo_seconds")
        measurement.update(
            rto_seconds=rto_actual,
            rto_objective=rto_limit,
            rpo_seconds=rpo_actual,
            rpo_objective=rpo_limit,
            rto_met=integer(rto_limit, 1) and rto_actual <= rto_limit,
            rpo_met=integer(rpo_limit, 0) and rpo_actual <= rpo_limit,
        )
        if not measurement["rto_met"]:
            problems.append(
                f"workflow `{identifier}` missed its RTO: {rto_actual:.0f}s elapsed, "
                f"objective {rto_limit}s — corrective action and repeat exercise required"
            )
        if not measurement["rpo_met"]:
            problems.append(
                f"workflow `{identifier}` missed its RPO: {rpo_actual:.0f}s of committed work lost, "
                f"objective {rpo_limit}s — corrective action and repeat exercise required"
            )
    return problems, measurement


def evaluate(objectives: Any, exercise: Any) -> dict:
    """Return findings plus the separate RTO and RPO measurements."""
    problems = objective_findings(objectives)
    result: dict[str, Any] = {"failures": problems, "workflows": [], "missed": [], "elapsed_service_seconds": None}
    if problems:
        return result
    if not isinstance(exercise, dict):
        result["failures"] = ["exercise must be a JSON object"]
        return result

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
        result["elapsed_service_seconds"] = (service - outage).total_seconds()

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
    for identifier, objective in objective_workflows.items():
        workflow = present.get(identifier)
        if workflow is None:
            problems.append(f"exercise is missing critical workflow `{identifier}`")
            continue
        found, measurement = workflow_findings(workflow, objective, outage, exercise) if outage else ([], {})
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


def render_report(objectives: dict, exercise: dict, result: dict) -> str:
    passed = not result["failures"]
    lines = [
        "# End-to-end recovery exercise",
        "",
        f"- exercise: `{exercise.get('exercise_id', '')}`",
        f"- objectives: `{objectives.get('version', '')}` approved by `{objectives.get('approved_by_role', '')}` "
        f"on {objectives.get('approved_at', '')}, reviewed every {objectives.get('review_period_days', '')} day(s)",
        f"- owner role: `{objectives.get('owner_role', '')}`",
        f"- restricted evidence: `{exercise.get('evidence_reference', '')}`",
        f"- result: **{'PASS' if passed else 'FAIL'}**",
        "",
        "## Measurements (recovery time and recovery point are separate)",
        "",
        "| workflow | RTO actual | RTO objective | RPO actual | RPO objective | verdict |",
        "|---|---:|---:|---:|---:|---|",
    ]
    for item in result["workflows"]:
        verdict = "PASS" if item.get("rto_met") and item.get("rpo_met") else "FAIL"
        lines.append(
            f"| `{item['id']}` | {item.get('rto_seconds', 0):.0f}s | {item.get('rto_objective')}s | "
            f"{item.get('rpo_seconds', 0):.0f}s | {item.get('rpo_objective')}s | {verdict} |"
        )
    if result["elapsed_service_seconds"] is not None:
        lines += ["", f"Service restoration elapsed: **{result['elapsed_service_seconds']:.0f}s** from the outage.", ""]
    lines += ["## Trace", "", "| workflow | steps recorded |", "|---|---|"]
    for item in result["workflows"]:
        lines.append(f"| `{item['id']}` | {', '.join(item['steps'])} |")
    lines += ["", "## Dependency evidence", ""]
    for name in DEPENDENCIES:
        entry = exercise.get("dependencies", {}).get(name, {})
        lines.append(f"- {name}: restored — `{entry.get('evidence_reference', '')}`")
    lines += ["", "## Integrity checks", ""]
    for check in exercise.get("integrity_checks", []):
        if isinstance(check, dict):
            lines.append(f"- {check.get('kind', '')}: {'PASS' if check.get('passed') else 'FAIL'} — "
                         f"`{check.get('evidence_reference', '')}`")
    lines += ["", "## Decisions and failures", ""]
    failures = exercise.get("failures") or []
    if failures:
        for failure in failures:
            lines.append(
                f"- {failure.get('summary', '')} — decision: {failure.get('decision', '')}; "
                f"corrective action: {failure.get('corrective_action', '')} "
                f"(owner `{failure.get('owner_role', '')}`, due {failure.get('due_at', '')})"
            )
    else:
        lines.append("- none recorded")
    cleanup = exercise.get("cleanup") or {}
    lines += [
        "",
        "## Cleanup",
        "",
        f"- completed: {cleanup.get('completed')} at {cleanup.get('verified_at', '')}; "
        f"synthetic artifacts remaining: {cleanup.get('synthetic_artifacts_remaining')}",
        f"- evidence: `{cleanup.get('evidence_reference', '')}`",
    ]
    if result["failures"]:
        lines += ["", "## Findings", ""] + [f"- {finding}" for finding in result["failures"]]
    lines += [
        "",
        "A passing report is exercise evidence, not a certification. A missed objective stays open until the "
        "corrective action and repeat exercise pass.",
        "",
    ]
    return "\n".join(lines)
