"""Sanitized public release record for the pilot sign-off (#3773)."""

from __future__ import annotations

import re
from datetime import date

from .common import (
    DECISION_STATES,
    EMAIL,
    IPV4,
    IPV6,
    LANE_IDS,
    OPAQUE_REF,
    PRIVATE_PATH,
    PUBLIC_SCHEMA,
    PUBLIC_STATUSES,
    REQUIRED_LANES,
    _text,
    candidate_value,
    parse_date,
    safe_label,
)
from .evaluate import Evaluation, evaluate


def public_report(
    bundle: object,
    evaluation: Evaluation | None = None,
    today: date | None = None,
) -> dict:
    """Return the only record that may leave the restricted channel."""
    if today is None:
        today = date.today()
    result = evaluation or evaluate(bundle, today)
    candidate = bundle.get("candidate") if isinstance(bundle, dict) else {}
    if not isinstance(candidate, dict):
        candidate = {}
    report = {
        "schema": PUBLIC_SCHEMA,
        "classification": "public",
        "as_of": today.isoformat(),
        "build_id": safe_label(candidate_value(candidate, "build_id")),
        "decision": {
            "state": result.decision,
            "owner": safe_label(candidate_value(candidate, "review_owner")),
            "expires": result.expires.isoformat() if result.expires else None,
        },
        "lanes": [lane.as_public() for lane in result.lanes],
        "untested": list(result.untested),
    }
    problems = public_safety_problems(report)
    if problems:
        raise ValueError("refusing to emit an unsafe public record: " + "; ".join(problems))
    return report


def redact(bundle: object, today: date | None = None) -> dict:
    """Compatibility alias for callers that only need the public summary."""
    return public_report(bundle, today=today)


def _public_strings(value: object, path: str = "") -> list[tuple[str, str]]:
    found: list[tuple[str, str]] = []
    if isinstance(value, dict):
        for key, item in value.items():
            found.extend(_public_strings(item, f"{path}.{key}" if path else str(key)))
    elif isinstance(value, list):
        for index, item in enumerate(value):
            found.extend(_public_strings(item, f"{path}[{index}]"))
    elif isinstance(value, str):
        found.append((path, value))
    return found


def public_safety_problems(report: object) -> list[str]:
    """Reject anything beyond the sanitized public release record."""
    if not isinstance(report, dict):
        return ["public record must be an object"]
    problems: list[str] = []
    allowed = {
        "schema", "classification", "as_of", "build_id", "decision", "lanes", "untested"
    }
    extra = sorted(set(report) - allowed)
    missing = sorted(allowed - set(report))
    if extra:
        problems.append(f"unexpected public keys: {', '.join(extra)}")
    if missing:
        problems.append(f"missing public keys: {', '.join(missing)}")
    if report.get("schema") != PUBLIC_SCHEMA:
        problems.append("public schema is wrong")
    if report.get("classification") != "public":
        problems.append("public classification must be public")
    if parse_date(report.get("as_of")) is None:
        problems.append("as_of must be an ISO date")
    if not _text(report.get("build_id")) or report.get("build_id") == "unknown":
        problems.append("build_id must be a non-empty identifier")

    decision = report.get("decision")
    if not isinstance(decision, dict):
        problems.append("decision must be an object")
    else:
        if set(decision) != {"state", "owner", "expires"}:
            problems.append("decision must contain only state, owner and expires")
        if decision.get("state") not in DECISION_STATES:
            problems.append("decision state is invalid")
        if not _text(decision.get("owner")):
            problems.append("decision owner is missing")
        if parse_date(decision.get("expires")) is None:
            problems.append("decision expires must be an ISO date")

    lanes = report.get("lanes")
    if not isinstance(lanes, list) or len(lanes) != len(REQUIRED_LANES):
        problems.append("public record must list every required lane exactly once")
    else:
        seen: list[str] = []
        for lane in lanes:
            if not isinstance(lane, dict):
                problems.append("lane entry must be an object")
                continue
            if set(lane) != {"lane", "status", "evidence_ref"}:
                problems.append("lane entry must contain only lane, status and evidence_ref")
            lane_id = lane.get("lane")
            if lane_id not in LANE_IDS:
                problems.append(f"unknown lane in public record: {lane_id!r}")
            elif lane_id in seen:
                problems.append(f"duplicate lane in public record: {lane_id}")
            else:
                seen.append(lane_id)
            if lane.get("status") not in PUBLIC_STATUSES:
                problems.append(f"invalid public lane status: {lane.get('status')!r}")
            if not isinstance(lane.get("evidence_ref"), str) or OPAQUE_REF.fullmatch(
                lane["evidence_ref"]
            ) is None:
                problems.append("evidence_ref must be an opaque restricted://pilot/<hash>")

    untested = report.get("untested")
    if not isinstance(untested, list) or any(item not in LANE_IDS for item in untested):
        problems.append("untested must be a list of required lane ids")

    for path, text in _public_strings(report):
        if EMAIL.search(text):
            problems.append(f"{path}: email address in public record")
        if IPV4.search(text) or IPV6.search(text):
            problems.append(f"{path}: IP address in public record")
        if re.search(r"https?://", text):
            problems.append(f"{path}: URL in public record")
        if "restricted://" in text and OPAQUE_REF.fullmatch(text) is None:
            problems.append(f"{path}: non-opaque restricted reference")
        if PRIVATE_PATH.search(text):
            problems.append(f"{path}: filesystem path in public record")
    return problems
