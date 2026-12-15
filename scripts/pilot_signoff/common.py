"""Shared constants and validation for the pilot sign-off evidence (#3773).

Everything here is pure, standard-library only and safe to import from the
other ``pilot_signoff`` modules. The private/public boundary lives in this
file: ``safe_label`` and ``stable_ref`` never copy raw private identifiers to a
public record.
"""

from __future__ import annotations

import hashlib
import json
import re
from datetime import date

SCHEMA = "generalbots.pilot.signoff/1.0"
PUBLIC_SCHEMA = "generalbots.pilot.signoff.public/1.0"

# The five lanes in the #3773 table. Keeping the list closed means an unknown
# lane cannot be smuggled into the public record as a "pass".
REQUIRED_LANES: tuple[tuple[str, str], ...] = (
    ("identity_boundaries", "Identity and organization boundaries"),
    ("durable_data", "Durable data and derived files"),
    ("collaboration_mobile", "Collaboration and mobile"),
    ("import_ai", "Import and AI integrations"),
    ("operations", "Operations"),
)
LANE_IDS = tuple(lane for lane, _ in REQUIRED_LANES)
LANE_TITLES = dict(REQUIRED_LANES)
LANE_RESULTS = ("pass", "fail", "missing")
PUBLIC_STATUSES = ("pass", "fail", "missing", "blocked")
DECISION_STATES = ("go", "no_go", "expired")

DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
DIGEST = re.compile(r"^(?:sha256:)?[0-9a-f]{64}$")
EMAIL = re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")
IPV4 = re.compile(r"\b(?:\d{1,3}\.){3}\d{1,3}\b")
IPV6 = re.compile(r"\b(?:[0-9a-fA-F]{1,4}:){2,7}[0-9a-fA-F]{1,4}\b")
PRIVATE_PATH = re.compile(
    r"(?:^|[\s\"'])/(?:home|Users|tmp|var|etc|opt|srv)/\S*"
)
CONTROL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")
OPAQUE_REF = re.compile(r"^restricted://pilot/[0-9a-f]{16}$")
CANDIDATE_REQUIRED = (
    "build_id",
    "build_digest",
    "edition",
    "config_revision",
    "feature_inventory",
    "cohort",
    "review_owner",
    "reviewed_at",
    "expires",
)
CANDIDATE_ALIASES = {
    "build_id": ("build_id", "buildId"),
    "build_digest": ("build_digest", "buildDigest", "artifact_digest", "artifactDigest"),
    "edition": ("edition",),
    "config_revision": ("config_revision", "configRevision", "config"),
    "feature_inventory": ("feature_inventory", "featureInventory"),
    "cohort": ("cohort",),
    "review_owner": ("review_owner", "reviewOwner", "owner"),
    "reviewed_at": ("reviewed_at", "reviewedAt"),
    "expires": ("expires", "expiresAt", "expiry"),
}
LANE_REQUIRED = (
    "lane",
    "status",
    "build_digest",
    "config_revision",
    "private_evidence_ref",
    "approved_by",
    "reviewed_at",
    "expires",
)
LANE_ALIASES = {
    "lane": ("lane", "lane_id", "laneId"),
    "status": ("status", "result"),
    "build_digest": ("build_digest", "buildDigest", "artifact_digest", "artifactDigest"),
    "config_revision": ("config_revision", "configRevision", "config"),
    "private_evidence_ref": (
        "private_evidence_ref",
        "privateEvidenceRef",
        "evidence_ref",
        "evidenceRef",
    ),
    "approved_by": ("approved_by", "approvedBy", "reviewer"),
    "reviewed_at": ("reviewed_at", "reviewedAt"),
    "expires": ("expires", "expiresAt", "expiry"),
}
RISK_ALIASES = {
    "severity": ("severity",),
    "scope": ("scope",),
    "approved_by": ("approved_by", "approvedBy", "reviewer"),
    "expires": ("expires", "expiresAt", "expiry"),
    "private_evidence_ref": (
        "private_evidence_ref",
        "privateEvidenceRef",
        "evidence_ref",
        "evidenceRef",
    ),
}
RESIDUAL_SEVERITIES = ("high", "medium", "low")


def parse_date(value: object) -> date | None:
    if not isinstance(value, str) or DATE.fullmatch(value) is None:
        return None
    try:
        return date.fromisoformat(value)
    except ValueError:
        return None


def normalize_digest(value: object) -> str | None:
    """Return a canonical ``sha256:<hex>`` or None for malformed input."""
    if not isinstance(value, str):
        return None
    text = value.strip().lower()
    if text.startswith("sha256:"):
        text = text[7:]
    if DIGEST.fullmatch(text) is None:
        return None
    return f"sha256:{text}"


def _text(value: object) -> str:
    return value.strip() if isinstance(value, str) else ""


def _value(record: dict, *keys: str):
    """First non-empty value among aliases, so fixtures can use result/status."""
    for key in keys:
        if key in record and record[key] not in (None, ""):
            return record[key]
    return None


def _lane_result(record: dict) -> str | None:
    value = _value(record, "status", "result")
    return value.strip().lower() if isinstance(value, str) else None


def _build_digest(record: dict) -> str | None:
    return normalize_digest(
        _value(
            record,
            "build_digest",
            "buildDigest",
            "artifact_digest",
            "artifactDigest",
            "digest",
        )
    )


def _config(record: dict) -> str:
    return _text(_value(record, "config_revision", "configRevision", "config"))


def candidate_value(candidate: dict, key: str):
    return _value(candidate, *CANDIDATE_ALIASES[key])


def lane_value(record: dict, key: str):
    return _value(record, *LANE_ALIASES[key])


def risk_value(risk: dict, key: str):
    return _value(risk, *RISK_ALIASES[key])


def stable_ref(*parts: object) -> str:
    """Opaque, deterministic private reference. Raw inputs never appear."""
    material = "\x1f".join(str(part) for part in parts)
    return "restricted://pilot/" + hashlib.sha256(material.encode("utf-8")).hexdigest()[:16]


def artifact_digest(value: object) -> str:
    """Hash one JSON evidence value without writing it anywhere."""
    encoded = json.dumps(
        value, sort_keys=True, separators=(",", ":"), ensure_ascii=True
    ).encode("utf-8")
    return "sha256:" + hashlib.sha256(encoded).hexdigest()


def safe_label(value: object) -> str:
    """Bound a public label and strip data that must never be published."""
    text = str(value or "").strip()
    text = EMAIL.sub("[redacted-email]", text)
    text = IPV6.sub("[redacted-ip]", text)
    text = IPV4.sub("[redacted-ip]", text)
    text = re.sub(r"https?://\S+", "[redacted-url]", text)
    text = re.sub(
        r"\b(?:asset|tenant|doc|document|session|user)[-_]?id[:=]\S+",
        "[redacted-id]",
        text,
        flags=re.IGNORECASE,
    )
    text = PRIVATE_PATH.sub(" [redacted-path]", text)
    text = CONTROL.sub("", text)
    text = " ".join(text.split())
    return text[:120] or "unknown"


def validate_candidate(candidate: object, where: str = "candidate") -> list[str]:
    if not isinstance(candidate, dict):
        return [f"{where}: must be an object"]
    errors: list[str] = []
    missing = [
        key
        for key in CANDIDATE_REQUIRED
        if candidate_value(candidate, key) in (None, "")
    ]
    if missing:
        errors.append(f"{where}: missing {', '.join(missing)}")
    if not _text(candidate_value(candidate, "build_id")):
        errors.append(f"{where}: build_id must be a non-empty string")
    if _build_digest(candidate) is None:
        errors.append(f"{where}: build_digest must be sha256:<64 hex>")
    for key in ("edition", "config_revision", "review_owner"):
        if not _text(candidate_value(candidate, key)):
            errors.append(f"{where}: {key} must be a non-empty string")

    inventory = candidate_value(candidate, "feature_inventory")
    if not isinstance(inventory, list) or not inventory:
        errors.append(f"{where}: feature_inventory must be a non-empty list")
    elif any(not isinstance(item, str) or not item.strip() for item in inventory):
        errors.append(f"{where}: feature_inventory entries must be non-empty strings")
    elif len(set(inventory)) != len(inventory):
        errors.append(f"{where}: feature_inventory contains duplicates")

    cohort = candidate_value(candidate, "cohort")
    if not isinstance(cohort, dict):
        errors.append(f"{where}: cohort must be an object")
    else:
        if not _text(_value(cohort, "id", "cohort_id", "cohortId")):
            errors.append(f"{where}: cohort.id must be a non-empty string")
        maximum = _value(cohort, "max_accounts", "maxAccounts")
        if not isinstance(maximum, int) or isinstance(maximum, bool) or maximum <= 0:
            errors.append(f"{where}: cohort.max_accounts must be a positive integer")
        external = _value(cohort, "external", "is_external", "isExternal")
        if external is not None and not isinstance(external, bool):
            errors.append(f"{where}: cohort.external must be a boolean")

    reviewed = parse_date(candidate_value(candidate, "reviewed_at"))
    expires = parse_date(candidate_value(candidate, "expires"))
    if reviewed is None:
        errors.append(f"{where}: reviewed_at must be an ISO date")
    if expires is None:
        errors.append(f"{where}: expires must be an ISO date")
    if reviewed is not None and expires is not None and reviewed > expires:
        errors.append(f"{where}: reviewed_at must not be after expires")
    return errors


def validate_bundle(bundle: object) -> list[str]:
    """Structural checks only; eligibility is decided by ``evaluate``."""
    if not isinstance(bundle, dict):
        return ["bundle: must be an object"]
    errors: list[str] = []
    if bundle.get("schema") != SCHEMA:
        errors.append(f"bundle: schema must be {SCHEMA}")
    if bundle.get("classification") != "restricted":
        errors.append("bundle: classification must be restricted")
    errors.extend(validate_candidate(bundle.get("candidate")))

    lanes = bundle.get("lanes")
    if not isinstance(lanes, list) or not lanes:
        return errors + ["bundle: lanes must be a non-empty list"]

    seen: set[str] = set()
    for number, lane in enumerate(lanes, 1):
        where = f"lane {number}"
        if not isinstance(lane, dict):
            errors.append(f"{where}: must be an object")
            continue
        lane_id = _text(lane_value(lane, "lane"))
        if lane_id not in LANE_IDS:
            errors.append(f"{where}: unknown lane {lane_id!r}")
        elif lane_id in seen:
            errors.append(f"{where}: duplicate lane {lane_id}")
        else:
            seen.add(lane_id)
        result = _lane_result(lane)
        if result not in LANE_RESULTS:
            errors.append(f"{where}: status must be pass, fail or missing")
            continue
        if result == "missing":
            continue
        if _build_digest(lane) is None:
            errors.append(f"{where}: build_digest must be sha256:<64 hex>")
        if not _config(lane):
            errors.append(f"{where}: config_revision must be a non-empty string")
        if not _text(lane_value(lane, "private_evidence_ref")).startswith("restricted://"):
            errors.append(f"{where}: private_evidence_ref must start restricted://")
        if not _text(lane_value(lane, "approved_by")):
            errors.append(f"{where}: approved_by must be a non-empty string")
        reviewed = parse_date(lane_value(lane, "reviewed_at"))
        expires = parse_date(lane_value(lane, "expires"))
        if reviewed is None:
            errors.append(f"{where}: reviewed_at must be an ISO date")
        if expires is None:
            errors.append(f"{where}: expires must be an ISO date")
        if reviewed is not None and expires is not None and reviewed > expires:
            errors.append(f"{where}: reviewed_at must not be after expires")

    risks = bundle.get("residual_risks", [])
    if not isinstance(risks, list):
        errors.append("bundle: residual_risks must be a list when present")
    else:
        for number, risk in enumerate(risks, 1):
            where = f"residual risk {number}"
            if not isinstance(risk, dict):
                errors.append(f"{where}: must be an object")
                continue
            if risk_value(risk, "severity") not in RESIDUAL_SEVERITIES:
                errors.append(f"{where}: severity must be high, medium or low")
            for key in ("scope", "approved_by", "expires", "private_evidence_ref"):
                if not _text(risk_value(risk, key)):
                    errors.append(f"{where}: {key} must be a non-empty string")
            if parse_date(risk_value(risk, "expires")) is None:
                errors.append(f"{where}: expires must be an ISO date")
    return errors
