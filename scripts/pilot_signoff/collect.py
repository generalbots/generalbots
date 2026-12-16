"""Build-pinned evidence collection for the pilot sign-off (#3773)."""

from __future__ import annotations

import copy

from .common import (
    LANE_IDS,
    LANE_RESULTS,
    SCHEMA,
    _build_digest,
    _config,
    _lane_result,
    _text,
    artifact_digest,
    lane_value,
    stable_ref,
    validate_candidate,
)


def collect_evidence(
    candidate: object,
    records: list[object],
    source_names: list[object] | None = None,
    *,
    strict: bool = True,
) -> dict:
    """Pin raw lane records to one exact candidate build.

    Each raw record is hashed and given an opaque private reference. With
    ``strict`` (the CLI default) a record whose digest or config differs from
    the candidate is rejected rather than silently mixed into the bundle.
    """
    candidate_errors = validate_candidate(candidate)
    if candidate_errors:
        raise ValueError("invalid candidate: " + "; ".join(candidate_errors))
    assert isinstance(candidate, dict)
    names = list(source_names) if source_names is not None else [None] * len(records)
    if len(names) != len(records):
        raise ValueError("source_names must match the evidence record count")
    digest = _build_digest(candidate)
    config = _config(candidate)
    pinned: list[dict] = []
    seen: set[str] = set()
    for index, record in enumerate(records):
        if not isinstance(record, dict):
            raise ValueError(f"evidence {index + 1} must be an object")
        lane_id = _text(lane_value(record, "lane"))
        if lane_id not in LANE_IDS:
            raise ValueError(f"evidence {index + 1} has an unknown lane {lane_id!r}")
        if lane_id in seen:
            raise ValueError(f"evidence {index + 1} duplicates lane {lane_id}")
        seen.add(lane_id)
        result = _lane_result(record)
        if result not in LANE_RESULTS:
            raise ValueError(f"evidence {index + 1} status must be pass, fail or missing")
        if strict and result != "missing":
            if _build_digest(record) != digest:
                raise ValueError(
                    f"evidence {lane_id} was collected for a different build digest"
                )
            if _config(record) != config:
                raise ValueError(
                    f"evidence {lane_id} was collected for a different config revision"
                )
        item = copy.deepcopy(record)
        raw_hash = artifact_digest(item)
        item["evidence_sha256"] = raw_hash
        if not _text(lane_value(item, "private_evidence_ref")):
            item["private_evidence_ref"] = stable_ref(
                digest, lane_id, raw_hash, names[index]
            )
        pinned.append(item)
    return {
        "schema": SCHEMA,
        "classification": "restricted",
        "candidate": copy.deepcopy(candidate),
        "lanes": pinned,
    }
