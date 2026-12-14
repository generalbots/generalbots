#!/usr/bin/env python3
"""Render the recovery-exercise Markdown report from verified data (#3586, #3777).

The report is part of the evidence contract: a failed dependency must never be
printed as restored, an absent measurement must never look like zero, and an
unknown outcome must not raise. Every value here comes either from the
evaluator's typed result or from the schema helpers that derive dependency
states from verified data only.
"""

from __future__ import annotations

from typing import Any

from recovery_exercise_schema import DEPENDENCIES, dependency_states, seconds


def _invalid_timeline(item: dict) -> bool:
    """True when a metric was rejected, rather than simply absent."""
    missing = (None, "unmeasured", "missing_ready_at", "missing_newest_recoverable_at")
    for key in ("rto", "rpo"):
        if item.get(f"{key}_state") == "invalid" and item.get(f"{key}_reason") not in missing:
            return True
    return False


def timing_cell(item: dict, key: str) -> str:
    """Never render rejected evidence as a zero-second measurement."""
    if _invalid_timeline(item) and item.get(f"{key}_state") == "invalid":
        return f"invalid — {item.get(f'{key}_reason')}"
    return seconds(item.get(f"{key}_seconds"))


def timing_verdict(item: dict) -> str:
    """Report timing separately from whether the workflow evidence is complete."""
    if _invalid_timeline(item):
        return "INVALID"
    met = (item.get("rto_met"), item.get("rpo_met"))
    if any(value is False for value in met):
        return "FAIL"
    if all(value is True for value in met):
        return "PASS"
    return "unverified"


def render_report(objectives: Any, exercise: Any, result: Any) -> str:
    """Render the report from verified data only; never invent a measurement."""
    objectives = objectives if isinstance(objectives, dict) else {}
    exercise = exercise if isinstance(exercise, dict) else {}
    result = result if isinstance(result, dict) else {}
    reported = result.get("failures")
    if isinstance(reported, list):
        findings = reported
    else:
        findings = [str(reported)] if reported else []
    passed = not findings
    dependencies = result.get("dependencies")
    if not isinstance(dependencies, dict) or not dependencies:
        dependencies = dependency_states(exercise)
    measured = result.get("workflows") if isinstance(result.get("workflows"), list) else []
    workflows = [item if isinstance(item, dict) else {} for item in measured]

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
        "| workflow | workflow evidence | RTO actual | RTO objective | RPO actual | RPO objective | Timing verdict |",
        "|---|---|---:|---:|---:|---:|---|",
    ]
    for item in workflows:
        if item.get("missing"):
            evidence_verdict = "FAIL"
        elif item.get("evidence_met") is True:
            evidence_verdict = "PASS"
        elif item.get("evidence_met") is False:
            evidence_verdict = "FAIL"
        else:
            evidence_verdict = "unverified"
        lines.append(
            f"| `{item.get('id') or 'unknown'}` | {evidence_verdict} | "
            f"{timing_cell(item, 'rto')} | {seconds(item.get('rto_objective'))} | "
            f"{timing_cell(item, 'rpo')} | {seconds(item.get('rpo_objective'))} | "
            f"{timing_verdict(item)} |"
        )
    elapsed = result.get("elapsed_service_seconds")
    if isinstance(elapsed, (int, float)) and not isinstance(elapsed, bool):
        lines += ["", f"Service restoration elapsed: **{seconds(elapsed)}** from the outage.", ""]
    lines += ["", "## Trace", "", "| workflow | steps recorded |", "|---|---|"]
    for item in workflows:
        steps = item.get("steps") if isinstance(item.get("steps"), list) else []
        recorded = ", ".join(str(step) for step in steps) or "none"
        lines.append(f"| `{item.get('id') or 'unknown'}` | {recorded} |")
    lines += [
        "",
        "## Dependency evidence",
        "",
        "| dependency | state | verified at | evidence reference |",
        "|---|---|---|---|",
    ]
    for name in DEPENDENCIES:
        state = dependencies.get(name) if isinstance(dependencies.get(name), dict) else {}
        lines.append(
            f"| {name} | {state.get('state', 'unverified')} | "
            f"{state.get('verified_at') or 'unavailable'} | `{state.get('reference') or 'unavailable'}` |"
        )
    lines += ["", "## Integrity checks", ""]
    checks = exercise.get("integrity_checks")
    for check in checks if isinstance(checks, list) else []:
        if isinstance(check, dict):
            lines.append(f"- {check.get('kind', '')}: {'PASS' if check.get('passed') else 'FAIL'} — "
                         f"`{check.get('evidence_reference', '')}`")
    lines += ["", "## Decisions and failures", ""]
    failures = exercise.get("failures") if isinstance(exercise.get("failures"), list) else []
    if failures:
        for failure in failures:
            if not isinstance(failure, dict):
                continue
            lines.append(
                f"- {failure.get('summary', '')} — decision: {failure.get('decision', '')}; "
                f"corrective action: {failure.get('corrective_action', '')} "
                f"(owner `{failure.get('owner_role', '')}`, due {failure.get('due_at', '')})"
            )
    else:
        lines.append("- none recorded")
    cleanup = exercise.get("cleanup")
    cleanup = cleanup if isinstance(cleanup, dict) else {}
    completed = cleanup.get("completed")
    artifacts = cleanup.get("synthetic_artifacts_remaining")
    lines += [
        "",
        "## Cleanup",
        "",
        f"- completed: {completed if completed is not None else 'unavailable'} at "
        f"{cleanup.get('verified_at') or 'unavailable'}; synthetic artifacts remaining: "
        f"{artifacts if artifacts is not None else 'unavailable'}",
        f"- evidence: `{cleanup.get('evidence_reference') or 'unavailable'}`",
    ]
    if findings:
        lines += ["", "## Findings", ""] + [f"- {finding}" for finding in findings]
    lines += [
        "",
        "A passing report is exercise evidence, not a certification. A missed objective stays open until the "
        "corrective action and repeat exercise pass.",
        "",
    ]
    return "\n".join(lines)
