"""Published-claim checks: redacted summary, editions and assessment dates."""

from __future__ import annotations

import re
from datetime import date
from pathlib import Path

from .index_rules import load_json, parse_date

COMPLIANCE = Path("botbook/src/09-security/compliance-requirements.md")
PRODUCTION = Path("botbook/src/09-security/production-verification.md")
SOC2 = Path("botbook/src/09-security/soc2-compliance.md")
EDITIONS = Path("botbook/editions")

EMAIL = re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")
IPV4 = re.compile(r"\b(?:\d{1,3}\.){3}\d{1,3}\b")
FORBIDDEN = re.compile(
    r"(?i)(?:ISO(?:/IEC)? 27001|SOC 2)\s+(?:certified|compliant|attested)"
    r"|we\s+(?:are|hold)\s+(?:ISO(?:/IEC)? 27001|SOC 2)"
    r"|certification\s+achieved|attestation\s+achieved|SOC 2 Type II report"
    r"|production[- ]ready"
    r'|"overall_status"\s*:\s*"compliant"'
)


def read(root: Path, rel: Path) -> str:
    try:
        return (root / rel).read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        return ""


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
            if not any(
                token in lowered for token in ("security", "compliance", "audit", "assurance")
            ):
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
        COMPLIANCE: texts[COMPLIANCE]
        .split("## Redacted assurance summary", 1)[-1]
        .split("\n## ", 1)[0],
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
