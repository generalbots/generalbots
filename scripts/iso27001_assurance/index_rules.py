"""Private evidence-index structure and state rules."""

from __future__ import annotations

import json
import re
from datetime import date
from pathlib import Path

CLAIM_AREAS = ("access_control", "release_signing", "backups", "monitoring")
STATES = (
    "documented",
    "implemented",
    "independently_tested",
    "operating_over_time",
    "expired",
    "unverified",
)
REQUIRED_ENTRY = (
    "id",
    "scope",
    "claim_area",
    "control",
    "period",
    "owner_role",
    "test_method",
    "revision",
    "result",
    "next_review",
    "restricted_artifact_ref",
    "states",
    "claims",
)
CLAIM_KINDS = ("code_reference", "ci_result", "approved_process", "operating_record")
TEST_METHODS = {
    "automated_test",
    "code_review",
    "ci_run",
    "restore_drill",
    "penetration_test",
    "sample_review",
    "skipped",
}
RESULTS = {"pass", "fail", "effective", "ineffective", "skipped", "unverified"}
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def parse_date(value: object) -> date | None:
    if not isinstance(value, str) or DATE.fullmatch(value) is None:
        return None
    try:
        return date.fromisoformat(value)
    except ValueError:
        return None


def load_json(path: Path) -> dict | None:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return value if isinstance(value, dict) else None


def check_period(
    period: object, where: str, today: date, current: bool
) -> tuple[date | None, date | None, list[str]]:
    """Validate one operating/review period.

    A current operating claim must satisfy ``start <= today <= end``. Historical
    entries stay valid on their old dates; only their shape and chronology are
    checked. The end date itself is still current, the following day is expired.
    """
    if not isinstance(period, dict):
        return None, None, [f"{where}: period must be an object"]
    start = parse_date(period.get("start"))
    end = parse_date(period.get("end"))
    if start is None or end is None:
        return start, end, [f"{where}: period start/end must be ISO dates"]
    if start > end:
        return start, end, [
            f"{where}: invalid operating period is inverted "
            f"(start {start} is after end {end})"
        ]
    if current and end < today:
        return start, end, [
            f"{where}: invalid operating period is expired "
            f"(ended {end}, today {today})"
        ]
    if current and start > today:
        return start, end, [
            f"{where}: invalid operating period is in the future "
            f"(starts {start}, today {today})"
        ]
    return start, end, []


def check_index(doc: dict, label: str, today: date | None = None) -> list[str]:
    if today is None:
        today = date.today()
    errors: list[str] = []
    if doc.get("schema") != "generalbots.assurance.evidence-index/1.0":
        errors.append(f"{label}: schema must be generalbots.assurance.evidence-index/1.0")
    if doc.get("classification") != "restricted":
        errors.append(f"{label}: classification must be restricted")
    if parse_date(doc.get("as_of")) is None:
        errors.append(f"{label}: as_of must be an ISO date")
    entries = doc.get("entries")
    if not isinstance(entries, list) or not entries:
        return errors + [f"{label}: entries must be a non-empty list"]

    areas = set()
    for number, entry in enumerate(entries, 1):
        where = f"{label}: entry {number}"
        if not isinstance(entry, dict):
            errors.append(f"{where}: must be an object")
            continue
        missing = [key for key in REQUIRED_ENTRY if key not in entry]
        if missing:
            errors.append(f"{where}: missing {', '.join(missing)}")
            continue
        area = entry.get("claim_area")
        if area not in CLAIM_AREAS:
            errors.append(f"{where}: claim_area {area!r} is not sampled")
        else:
            areas.add(area)
        for key in ("id", "scope", "control", "owner_role", "revision"):
            if not isinstance(entry.get(key), str) or not entry[key].strip():
                errors.append(f"{where}: {key} must be a non-empty string")
        if entry.get("test_method") not in TEST_METHODS:
            errors.append(f"{where}: unknown test_method {entry.get('test_method')!r}")
        if entry.get("result") not in RESULTS:
            errors.append(f"{where}: unknown result {entry.get('result')!r}")
        if not str(entry.get("restricted_artifact_ref", "")).startswith("restricted://"):
            errors.append(f"{where}: restricted_artifact_ref must start restricted://")

        operating_claim = (
            isinstance(entry.get("states"), dict)
            and entry["states"].get("operating_over_time") is True
        )
        period = entry.get("period")
        start, end, period_problems = check_period(
            period, where, today, operating_claim
        )
        errors.extend(period_problems)
        next_review = parse_date(entry.get("next_review"))
        if next_review is None:
            errors.append(f"{where}: next_review must be an ISO date")
        elif end is not None and next_review <= end:
            errors.append(f"{where}: next_review must be after the review period")

        states = entry.get("states")
        if not isinstance(states, dict):
            errors.append(f"{where}: states must be an object")
            continue
        if set(states) != set(STATES):
            errors.append(f"{where}: states must contain exactly {', '.join(STATES)}")
        if not all(isinstance(states.get(key), bool) for key in STATES):
            errors.append(f"{where}: every state must be a boolean")
            continue

        claims = entry.get("claims")
        if not isinstance(claims, dict):
            errors.append(f"{where}: claims must be an object")
            continue
        for kind in CLAIM_KINDS:
            if not isinstance(claims.get(kind), (str, dict)) or not claims.get(kind):
                errors.append(f"{where}: claims.{kind} is missing")
        record = claims.get("operating_record")
        if isinstance(record, dict):
            if record.get("state") not in {"operating_over_time", "expired", "unverified"}:
                errors.append(f"{where}: operating_record.state is invalid")
            if not str(record.get("reference", "")).startswith(("restricted://", "none")):
                errors.append(f"{where}: operating_record.reference must be restricted:// or none")
            record_period = record.get("period")
            record_current = operating_claim or record.get("state") == "operating_over_time"
            _, _, record_problems = check_period(
                record_period, f"{where}: operating_record", today, record_current
            )
            errors.extend(record_problems)

        operating = states.get("operating_over_time") is True
        if states.get("expired") and operating:
            errors.append(f"{where}: an expired artifact cannot be operating_over_time")
        if states.get("unverified") and operating:
            errors.append(f"{where}: an unverified entry cannot be operating_over_time")
        if entry.get("test_method") == "skipped" and (
            operating or states.get("independently_tested")
        ):
            errors.append(f"{where}: a skipped test cannot be tested or operating")
        if entry.get("result") in {"skipped", "unverified"} and operating:
            errors.append(f"{where}: a skipped/unverified result cannot be operating_over_time")
        if operating:
            if not states.get("independently_tested"):
                errors.append(f"{where}: operating_over_time requires independently_tested")
            if not isinstance(record, dict) or record.get("state") != "operating_over_time":
                errors.append(f"{where}: operating_over_time requires a current operating_record")
            if isinstance(record, dict) and not str(
                record.get("reference", "")
            ).startswith("restricted://"):
                errors.append(f"{where}: operating_over_time needs a restricted artifact")

    missing_areas = [area for area in CLAIM_AREAS if area not in areas]
    if missing_areas:
        errors.append(f"{label}: no sampled entry for {', '.join(missing_areas)}")
    return errors
