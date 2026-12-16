"""Build-pinned lane evaluation for the pilot sign-off evidence (#3773)."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import date

from .common import (
    LANE_IDS,
    LANE_RESULTS,
    REQUIRED_LANES,
    _build_digest,
    _config,
    _lane_result,
    _text,
    candidate_value,
    lane_value,
    parse_date,
    risk_value,
    safe_label,
    stable_ref,
    validate_bundle,
)


@dataclass(frozen=True)
class LaneVerdict:
    lane: str
    title: str
    measured: str
    status: str
    eligible: bool
    reasons: tuple[str, ...]
    evidence_ref: str

    def as_public(self) -> dict:
        return {
            "lane": self.lane,
            "status": self.status,
            "evidence_ref": self.evidence_ref,
        }


@dataclass(frozen=True)
class Evaluation:
    decision: str
    owner: str
    expires: date | None
    build_id: str
    build_digest: str | None
    lanes: tuple[LaneVerdict, ...]
    errors: tuple[str, ...]
    warnings: tuple[str, ...]

    @property
    def untested(self) -> tuple[str, ...]:
        return tuple(lane.lane for lane in self.lanes if lane.measured == "missing")

    @property
    def blocked_lanes(self) -> tuple[str, ...]:
        return tuple(lane.lane for lane in self.lanes if lane.status != "pass")

    def as_dict(self) -> dict:
        return {
            "decision": self.decision,
            "owner": self.owner,
            "expires": self.expires.isoformat() if self.expires else None,
            "build_id": self.build_id,
            "build_digest": self.build_digest,
            "errors": list(self.errors),
            "warnings": list(self.warnings),
            "untested": list(self.untested),
            "lanes": [
                {
                    "lane": lane.lane,
                    "title": lane.title,
                    "measured": lane.measured,
                    "status": lane.status,
                    "eligible": lane.eligible,
                    "reasons": list(lane.reasons),
                    "evidence_ref": lane.evidence_ref,
                }
                for lane in self.lanes
            ],
        }


def _lane_by_id(bundle: dict) -> dict[str, dict]:
    lanes: dict[str, dict] = {}
    raw = bundle.get("lanes")
    if not isinstance(raw, list):
        return lanes
    for lane in raw:
        if not isinstance(lane, dict):
            continue
        lane_id = _text(lane_value(lane, "lane"))
        if lane_id in LANE_IDS and lane_id not in lanes:
            lanes[lane_id] = lane
    return lanes


def _risk_blocks(risk: dict, today: date) -> str | None:
    if risk_value(risk, "severity") != "high":
        return None
    approved = bool(_text(risk_value(risk, "approved_by")))
    scope = bool(_text(risk_value(risk, "scope")))
    reference = _text(risk_value(risk, "private_evidence_ref")).startswith("restricted://")
    expires = parse_date(risk_value(risk, "expires"))
    if not (approved and scope and reference and expires is not None):
        return "high-impact residual risk lacks approval, scope, expiry or private evidence"
    if expires <= today:
        return f"high-impact residual-risk approval expired on {expires}"
    return None


def evaluate(bundle: object, today: date | None = None) -> Evaluation:
    """Measure every required lane against the candidate launch build."""
    if today is None:
        today = date.today()
    errors = validate_bundle(bundle)
    if not isinstance(bundle, dict):
        return Evaluation("no_go", "unknown", None, "unknown", None, (), tuple(errors), ())
    candidate = bundle.get("candidate") if isinstance(bundle.get("candidate"), dict) else {}
    build_id = safe_label(candidate_value(candidate, "build_id"))
    digest = _build_digest(candidate)
    config = _config(candidate)
    owner = _text(candidate_value(candidate, "review_owner")) or "unknown"
    expires = parse_date(candidate_value(candidate, "expires"))
    reviewed = parse_date(candidate_value(candidate, "reviewed_at"))

    candidate_blocks: list[str] = []
    if errors:
        candidate_blocks.append("private bundle is structurally invalid")
    if digest is None:
        candidate_blocks.append("candidate build digest is missing or malformed")
    if not config:
        candidate_blocks.append("candidate config revision is missing")
    if not _text(candidate_value(candidate, "review_owner")):
        candidate_blocks.append("review owner is missing")
    if reviewed is None:
        candidate_blocks.append("candidate review date is missing or invalid")
    elif reviewed > today:
        candidate_blocks.append("candidate review date is in the future")
    if expires is None:
        candidate_blocks.append("decision expiry is missing or invalid")
    elif expires <= today:
        candidate_blocks.append(f"decision expired on {expires}")

    records = _lane_by_id(bundle)
    verdicts: list[LaneVerdict] = []
    for lane_id, title in REQUIRED_LANES:
        record = records.get(lane_id)
        reasons: list[str] = []
        if record is None or _lane_result(record) == "missing":
            measured = "missing"
            status = "missing"
            reasons.append("no private evidence recorded for this lane")
            reference = stable_ref(digest, lane_id, "missing")
        else:
            measured = _lane_result(record) or "missing"
            status = "pass"
            reference = stable_ref(digest, lane_id, _text(lane_value(record, "private_evidence_ref")))
            if measured not in LANE_RESULTS or measured == "missing":
                measured = "missing"
                status = "missing"
                reasons.append("lane result is missing or invalid")
            elif measured == "fail":
                status = "fail"
                reasons.append("lane measured FAIL")
            else:
                if _build_digest(record) != digest:
                    status = "blocked"
                    reasons.append("evidence was collected for a different build digest")
                if _config(record) != config:
                    status = "blocked"
                    reasons.append("evidence was collected for a different config revision")
                if not _text(lane_value(record, "private_evidence_ref")).startswith(
                    "restricted://"
                ):
                    status = "blocked"
                    reasons.append("private evidence reference is missing")
                if not _text(lane_value(record, "approved_by")):
                    status = "blocked"
                    reasons.append("lane approver is missing")
                lane_reviewed = parse_date(lane_value(record, "reviewed_at"))
                lane_expires = parse_date(lane_value(record, "expires"))
                if lane_reviewed is None:
                    status = "blocked"
                    reasons.append("lane review date is missing or invalid")
                elif lane_reviewed > today:
                    status = "blocked"
                    reasons.append("lane review date is in the future")
                if lane_expires is None:
                    status = "blocked"
                    reasons.append("lane evidence expiry is missing or invalid")
                elif lane_expires <= today:
                    status = "blocked"
                    reasons.append(f"lane evidence expired on {lane_expires}")
                if status == "pass":
                    reasons.append("candidate build, config, approval and expiry all match")
        verdicts.append(
            LaneVerdict(
                lane=lane_id,
                title=title,
                measured=measured,
                status=status,
                eligible=status == "pass",
                reasons=tuple(reasons),
                evidence_ref=reference,
            )
        )

    warnings: list[str] = []
    risks = bundle.get("residual_risks", [])
    if isinstance(risks, list):
        for risk in risks:
            if isinstance(risk, dict):
                block = _risk_blocks(risk, today)
                if block:
                    candidate_blocks.append(block)

    if candidate_blocks:
        adjusted: list[LaneVerdict] = []
        for lane in verdicts:
            if lane.status == "pass":
                adjusted.append(
                    LaneVerdict(
                        lane=lane.lane,
                        title=lane.title,
                        measured=lane.measured,
                        status="blocked",
                        eligible=False,
                        reasons=lane.reasons + tuple(candidate_blocks),
                        evidence_ref=lane.evidence_ref,
                    )
                )
            else:
                adjusted.append(lane)
        verdicts = adjusted

    if expires is not None and expires <= today:
        decision = "expired"
    elif candidate_blocks or any(lane.status != "pass" for lane in verdicts):
        decision = "no_go"
    else:
        decision = "go"

    return Evaluation(
        decision=decision,
        owner=owner,
        expires=expires,
        build_id=build_id,
        build_digest=digest,
        lanes=tuple(verdicts),
        errors=tuple(errors),
        warnings=tuple(warnings),
    )
