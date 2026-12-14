#!/usr/bin/env python3
"""Offline ISO/IEC 27001 assurance-evidence gate (#3583).

The gate keeps three things separate that customer claims often merge:

* a **code reference** (the control exists at a revision),
* a **CI result** (an independent test ran at that revision),
* an **approved process** (a policy or runbook says what should happen), and
* an **operating record** (current evidence that it happened over a period).

A documented control, a green CI run or an approved policy is not operating
evidence. An expired artifact or a skipped test never satisfies the
operating-over-time state.

Checks:
  I1..I8  the private evidence-index template is structurally complete, covers
          the four sampled claims and applies the state rules above.
  P1..P7  the published redacted summary carries scope, control states, owner
          roles, review period, next review and restricted references, and does
          not assert a certification or audit result.
  E1..E3  every edition's compliance/security page carries the same disclaimer
          and no unsupported certification claim.
  D1..D3  assessment and review dates are real ISO dates and not expired.

A current operating claim must satisfy ``start <= today <= end``. Historical
entries keep their old dates. A next-review due date counts as expired on the
due date itself; the following day is expired too.

The committed example is synthetic; a real index stays in restricted storage.
Usage:
    python3 scripts/check_iso27001_assurance.py
    python3 scripts/check_iso27001_assurance.py --index /restricted/index.json
    python3 scripts/check_iso27001_assurance.py --self-test
Exit 0 = every check passed; 1 = at least one check failed.
"""

from __future__ import annotations

import argparse
import copy
import json
import re
import sys
import tempfile
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_INDEX = Path("security/assurance/evidence-index.example.json")
COMPLIANCE = Path("botbook/src/09-security/compliance-requirements.md")
PRODUCTION = Path("botbook/src/09-security/production-verification.md")
SOC2 = Path("botbook/src/09-security/soc2-compliance.md")
EDITIONS = Path("botbook/editions")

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
EMAIL = re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")
IPV4 = re.compile(r"\b(?:\d{1,3}\.){3}\d{1,3}\b")
FORBIDDEN = re.compile(
    r"(?i)(?:ISO(?:/IEC)? 27001|SOC 2)\s+(?:certified|compliant|attested)"
    r"|we\s+(?:are|hold)\s+(?:ISO(?:/IEC)? 27001|SOC 2)"
    r"|certification\s+achieved|attestation\s+achieved|SOC 2 Type II report"
    r"|production[- ]ready"
    r'|"overall_status"\s*:\s*"compliant"'
)


def parse_date(value: object) -> date | None:
    if not isinstance(value, str) or DATE.fullmatch(value) is None:
        return None
    try:
        return date.fromisoformat(value)
    except ValueError:
        return None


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


def read(root: Path, rel: Path) -> str:
    try:
        return (root / rel).read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        return ""


def load_json(path: Path) -> dict | None:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return value if isinstance(value, dict) else None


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
            if isinstance(record, dict) and not str(record.get("reference", "")).startswith("restricted://"):
                errors.append(f"{where}: operating_over_time needs a restricted artifact")

    missing_areas = [area for area in CLAIM_AREAS if area not in areas]
    if missing_areas:
        errors.append(f"{label}: no sampled entry for {', '.join(missing_areas)}")
    return errors


def check_compliance(text: str, today: date) -> list[str]:
    errors: list[str] = []
    label = COMPLIANCE.as_posix()
    required = (
        "### Assurance states",
        "## Sampled claims (redacted)",
        "## Redacted assurance summary",
        "Documented",
        "Implemented",
        "Independently tested",
        "Operating over time",
        "Expired",
        "Unverified",
        "expired artifact",
        "skipped test",
        "operating evidence",
        "code reference",
        "CI result",
        "approved process",
        "operating record",
        "Access control",
        "Release signing",
        "Backups",
        "Monitoring",
        "Owner role:",
        "Review period:",
        "Next review:",
        "restricted://assurance/",
        "not an ISO 27001 certification",
        "not a SOC 2 examination result",
        "not production readiness",
    )
    for marker in required:
        if marker.lower() not in text.lower():
            errors.append(f"{label}: missing marker {marker!r}")

    updated = re.search(r"\*\*Last Updated\*\*:\s*(\d{4}-\d{2}-\d{2})", text)
    review = re.search(r"\*\*Next Review\*\*:\s*(\d{4}-\d{2}-\d{2})", text)
    if not updated or parse_date(updated.group(1)) is None:
        errors.append(f"{label}: Document Control needs an ISO Last Updated date")
    if not review or parse_date(review.group(1)) is None:
        errors.append(f"{label}: Document Control needs an ISO Next Review date")
    elif parse_date(review.group(1)) <= today:
        errors.append(f"{label}: Next Review is expired ({review.group(1)})")
    return errors


def check_production(text: str, today: date | None = None) -> list[str]:
    if today is None:
        today = date.today()
    label = PRODUCTION.as_posix()
    errors: list[str] = []
    required = (
        "Evidence class:",
        "independently tested, point-in-time",
        "not an operating-over-time record",
        "Assessment date:",
        "Owner role:",
        "Review period:",
        "Next review:",
        "Restricted evidence reference:",
        "restricted://assurance/",
        "does not establish ISO 27001 certification",
        "does not establish a SOC 2 examination result",
        "does not establish production readiness",
    )
    for marker in required:
        if marker.lower() not in text.lower():
            errors.append(f"{label}: missing marker {marker!r}")

    # Dates are parsed, not matched literally, so a refreshed assessment date
    # passes without a source change. The due date itself already counts as
    # expired; the following day is expired too.
    assessment = re.search(
        r"Assessment date:\s*(\d{4}-\d{2}-\d{2})", text, re.IGNORECASE
    )
    assessment_date = parse_date(assessment.group(1)) if assessment else None
    if assessment is None:
        errors.append(f"{label}: Assessment date is missing")
    elif assessment_date is None:
        errors.append(
            f"{label}: Assessment date is not a real ISO date ({assessment.group(1)})"
        )
    elif assessment_date > today:
        errors.append(
            f"{label}: Assessment date {assessment_date} is in the future (today {today})"
        )

    review = re.search(r"Next review:\s*\**\s*(\d{4}-\d{2}-\d{2})", text, re.IGNORECASE)
    review_date = parse_date(review.group(1)) if review else None
    if review is None:
        errors.append(f"{label}: Next review is missing")
    elif review_date is None:
        errors.append(f"{label}: Next review is not a real ISO date ({review.group(1)})")
    else:
        if assessment_date is not None and review_date <= assessment_date:
            errors.append(
                f"{label}: Next review {review_date} must be after the "
                f"assessment date {assessment_date}"
            )
        if review_date <= today:
            errors.append(f"{label}: Next review is expired ({review_date})")
    return errors


def check_soc2(text: str) -> list[str]:
    label = SOC2.as_posix()
    errors: list[str] = []
    required = (
        "Assessment state: no assessment",
        "illustrative response shape",
        "not an attestation",
        "does not establish ISO 27001 certification",
        "does not establish production readiness",
        "not a certification",
    )
    for marker in required:
        if marker.lower() not in text.lower():
            errors.append(f"{label}: missing marker {marker!r}")
    return errors


def check_editions(root: Path) -> list[str]:
    errors: list[str] = []
    for path in sorted((root / EDITIONS).glob("*/content.en.*.json")):
        doc = load_json(path)
        if doc is None:
            errors.append(f"{path.relative_to(root)}: cannot parse JSON")
            continue
        for key, value in doc.items():
            if not isinstance(value, str):
                continue
            lowered = key.lower()
            if not any(token in lowered for token in ("security", "compliance", "audit", "assurance")):
                continue
            if "ISO 27001" not in value and "SOC 2" not in value:
                continue
            disclaimer = (
                "not certifications",
                "not an attestation",
                "does not hold",
                "not an audit",
                "no assessment",
            )
            if not any(phrase in value.lower() for phrase in disclaimer):
                errors.append(
                    f"{path.relative_to(root)}:{key}: compliance claim lacks a disclaimer "
                    "(not certifications / not an attestation / does not hold / no assessment)"
                )
    return errors


def check_published(root: Path, today: date) -> list[str]:
    errors: list[str] = []
    texts = {
        COMPLIANCE: read(root, COMPLIANCE),
        PRODUCTION: read(root, PRODUCTION),
        SOC2: read(root, SOC2),
    }
    for rel, text in texts.items():
        if not text:
            errors.append(f"{rel.as_posix()}: missing or unreadable")
            continue
        if FORBIDDEN.search(text):
            errors.append(f"{rel.as_posix()}: unsupported certification or production claim")
    summaries = {
        COMPLIANCE: texts[COMPLIANCE].split("## Redacted assurance summary", 1)[-1].split("\n## ", 1)[0],
        PRODUCTION: texts[PRODUCTION].split("## Scope", 1)[0],
        SOC2: texts[SOC2].split("## Overview", 1)[0],
    }
    for rel, summary in summaries.items():
        if EMAIL.search(summary):
            errors.append(f"{rel.as_posix()}: personal email address in the assurance summary")
        if IPV4.search(summary):
            errors.append(f"{rel.as_posix()}: internal IP address in the assurance summary")
    errors.extend(check_compliance(texts[COMPLIANCE], today))
    errors.extend(check_production(texts[PRODUCTION], today))
    errors.extend(check_soc2(texts[SOC2]))
    errors.extend(check_editions(root))
    return errors


def run(root: Path, index_path: Path, today: date) -> list[str]:
    doc = load_json(index_path)
    errors = [] if doc is not None else [f"{index_path}: missing or unreadable index"]
    if doc is not None:
        errors.extend(check_index(doc, index_path.as_posix(), today))
    errors.extend(check_published(root, today))
    return errors


def self_test() -> int:
    today = date(2026, 12, 13)

    def entry(
        area: str, operating: bool = False, period: dict | None = None
    ) -> dict:
        if period is None:
            period = (
                {"start": "2026-10-01", "end": "2026-12-31"}
                if operating
                else {"start": "2026-07-01", "end": "2026-09-30"}
            )
        return {
            "id": f"{area}-2026Q3",
            "scope": "repository:test",
            "claim_area": area,
            "control": f"{area} control",
            "period": dict(period),
            "owner_role": "Security lead",
            "test_method": "automated_test",
            "revision": "abcdef123",
            "result": "pass",
            "next_review": "2027-01-15",
            "restricted_artifact_ref": f"restricted://assurance/{area}",
            "states": {
                "documented": True,
                "implemented": True,
                "independently_tested": True,
                "operating_over_time": operating,
                "expired": False,
                "unverified": not operating,
            },
            "claims": {
                "code_reference": "botserver/src/lib.rs",
                "ci_result": "unit-tests pass",
                "approved_process": "policy",
                "operating_record": {
                    "state": "operating_over_time" if operating else "unverified",
                    "reference": f"restricted://assurance/{area}",
                    "period": dict(period),
                },
            },
        }

    def documents(compliance_extra: str = "", production_extra: str = "") -> dict:
        compliance = f"""# Compliance
### Assurance states
Documented Implemented Independently tested Operating over time Expired Unverified
An expired artifact or a skipped test never satisfies operating evidence.
## Sampled claims (redacted)
| Claim | code reference | CI result | approved process | operating record |
| Access control | a | b | c | d |
| Release signing | a | b | c | d |
| Backups | a | b | c | d |
| Monitoring | a | b | c | d |
## Redacted assurance summary
Owner role: Security lead. Review period: 2026-07-01..2026-09-30. Next review: 2027-01-15.
restricted://assurance/AC not an ISO 27001 certification, not a SOC 2 examination result, not production readiness.
**Last Updated**: 2026-12-13
**Next Review**: 2027-06-13
{compliance_extra}"""
        production = f"""# Production
Evidence class: independently tested, point-in-time
not an operating-over-time record
Assessment date: 2026-11-06
Owner role: Security lead. Review period: 2026-11-06. Next review: 2027-05-06.
Restricted evidence reference: restricted://assurance/production
does not establish ISO 27001 certification
does not establish a SOC 2 examination result
does not establish production readiness
{production_extra}"""
        soc2 = """# SOC 2
Assessment state: no assessment
The JSON is an illustrative response shape, not an attestation.
It does not establish ISO 27001 certification. It does not establish production readiness either.
This is not a certification.
"""
        return {
            COMPLIANCE: compliance,
            PRODUCTION: production,
            SOC2: soc2,
            EDITIONS / "ops/content.en.p09.json": json.dumps(
                {"09-security/compliance-audit": "ISO 27001 frameworks are not certifications."}
            ),
        }

    def tree(base: Path, docs: dict, index: dict) -> Path:
        for rel, text in docs.items():
            path = base / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        index_path = base / DEFAULT_INDEX
        index_path.parent.mkdir(parents=True, exist_ok=True)
        index_path.write_text(json.dumps(index), encoding="utf-8")
        return index_path

    checks = 0
    failures: list[str] = []

    def expect(name: str, condition: bool) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            failures.append(name)

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        good = {"schema": "generalbots.assurance.evidence-index/1.0",
                "classification": "restricted", "as_of": "2026-12-13",
                "entries": [entry(area) for area in CLAIM_AREAS]}
        index = tree(root, documents(), good)
        good_errors = run(root, index, today)
        if good_errors:
            print("self-test fixture errors: " + "; ".join(good_errors))
        expect("good tree passes", good_errors == [])

        operating = copy.deepcopy(good)
        operating["entries"][0] = entry("access_control", operating=True)
        operating_path = root / "operating.json"
        operating_path.write_text(json.dumps(operating), encoding="utf-8")
        expect("current operating evidence passes", run(root, operating_path, today) == [])

        period_cases = {
            "valid": ({"start": "2026-10-01", "end": "2026-12-31"}, None),
            "starts today": ({"start": "2026-12-13", "end": "2026-12-31"}, None),
            "ends today": ({"start": "2026-11-01", "end": "2026-12-13"}, None),
            "expired": ({"start": "2026-07-01", "end": "2026-09-30"}, "expired"),
            "future": ({"start": "2027-01-01", "end": "2027-01-10"}, "future"),
            "inverted": ({"start": "2026-12-31", "end": "2026-10-01"}, "inverted"),
        }
        for name, (period, reason) in period_cases.items():
            case = copy.deepcopy(operating)
            case["entries"][0] = entry("access_control", operating=True, period=period)
            case_path = root / f"period-{name.replace(' ', '-')}.json"
            case_path.write_text(json.dumps(case), encoding="utf-8")
            case_errors = run(root, case_path, today)
            if reason is None:
                expect(f"{name} operating period passes", case_errors == [])
            else:
                expect(
                    f"{name} operating period fails with explicit reason",
                    any(reason in error for error in case_errors),
                )

        expired = copy.deepcopy(operating)
        expired["entries"][0]["states"]["expired"] = True
        expired_path = root / "expired.json"
        expired_path.write_text(json.dumps(expired), encoding="utf-8")
        expect("expired artifact cannot be operating",
               any("expired artifact" in error for error in run(root, expired_path, today)))

        skipped = copy.deepcopy(operating)
        skipped["entries"][0]["test_method"] = "skipped"
        skipped_path = root / "skipped.json"
        skipped_path.write_text(json.dumps(skipped), encoding="utf-8")
        expect("skipped test cannot be operating",
               any("skipped test" in error for error in run(root, skipped_path, today)))

        missing = copy.deepcopy(good)
        del missing["entries"][0]["owner_role"]
        missing_path = root / "missing.json"
        missing_path.write_text(json.dumps(missing), encoding="utf-8")
        expect("missing owner role fails", run(root, missing_path, today) != [])

        uncovered = copy.deepcopy(good)
        uncovered["entries"] = uncovered["entries"][:3]
        uncovered_path = root / "uncovered.json"
        uncovered_path.write_text(json.dumps(uncovered), encoding="utf-8")
        expect("missing sampled claim fails", run(root, uncovered_path, today) != [])

        bad_docs = documents(compliance_extra="ISO 27001 certified.")
        bad_index = tree(root / "bad-doc", bad_docs, good)
        expect("positive certification claim fails", run(root / "bad-doc", bad_index, today) != [])

        stale_docs = documents()
        stale_docs[COMPLIANCE] = stale_docs[COMPLIANCE].replace(
            "**Next Review**: 2027-06-13", "**Next Review**: 2026-01-01"
        )
        stale_index = tree(root / "stale", stale_docs, good)
        expect("expired document review fails", run(root / "stale", stale_index, today) != [])

        refreshed_docs = documents()
        refreshed_docs[PRODUCTION] = (
            refreshed_docs[PRODUCTION]
            .replace("Assessment date: 2026-11-06", "Assessment date: 2026-12-01")
            .replace("Next review: 2027-05-06", "Next review: 2027-06-01")
        )
        refreshed_index = tree(root / "refreshed", refreshed_docs, good)
        expect(
            "refreshed assessment date passes",
            run(root / "refreshed", refreshed_index, today) == [],
        )

        invalid_date_docs = documents()
        invalid_date_docs[PRODUCTION] = invalid_date_docs[PRODUCTION].replace(
            "Assessment date: 2026-11-06", "Assessment date: 2027-02-30"
        )
        invalid_date_index = tree(root / "invalid-date", invalid_date_docs, good)
        expect(
            "invalid calendar date fails with explicit reason",
            any(
                "not a real ISO date" in error
                for error in run(root / "invalid-date", invalid_date_index, today)
            ),
        )

        for name, check_day in (
            ("exact production review due date", date(2027, 5, 6)),
            ("production review day after due date", date(2027, 5, 7)),
        ):
            overdue_docs = documents()
            overdue_root = root / f"overdue-{check_day.isoformat()}"
            overdue_index = tree(overdue_root, overdue_docs, good)
            expect(
                f"{name} fails",
                any(
                    "Next review is expired" in error
                    for error in run(overdue_root, overdue_index, check_day)
                ),
            )

        bad_edition = documents()
        bad_edition[EDITIONS / "ops/content.en.p09.json"] = json.dumps(
            {"09-security/compliance-audit": "SOC 2 compliant."}
        )
        edition_index = tree(root / "edition", bad_edition, good)
        expect("edition claim without disclaimer fails",
               run(root / "edition", edition_index, today) != [])

    if failures:
        print(f"check_iso27001_assurance self-test: FAIL ({len(failures)}/{checks})")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print(f"check_iso27001_assurance self-test: PASS ({checks}/{checks})")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=str(ROOT), help="tree to inspect")
    parser.add_argument("--index", default=None, help="private evidence index to validate")
    parser.add_argument("--today", default=None, help="ISO date used for expiry checks")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    root = Path(args.root).resolve()
    index = Path(args.index) if args.index else root / DEFAULT_INDEX
    today = parse_date(args.today) if args.today else date.today()
    if today is None:
        print("error: --today must be an ISO date", file=sys.stderr)
        return 2
    errors = run(root, index, today)
    if errors:
        print(f"check_iso27001_assurance: FAIL ({len(errors)} problem(s))")
        for error in errors:
            print(f"  - {error}")
        return 1
    print(
        "check_iso27001_assurance: OK - evidence states, four sampled claims, "
        "redacted summary, edition disclaimers and assessment dates"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
