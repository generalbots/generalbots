#!/usr/bin/env python3
"""Fail-closed evaluator for the private pilot sign-off (#3773).

The public report contains only lane states and a decision. Evidence references,
raw traces, topology and cohort details stay in the restricted review system.
This module is deliberately offline: it validates a supplied JSON record and
never probes a deployment or contacts a delivery sink.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import sys
from pathlib import Path
from typing import Any

LANES = (
    "identity_organization",
    "durable_data",
    "collaboration_mobile",
    "import_ai",
    "operations",
)
PASS = "pass"


def _date(value: Any) -> dt.date | None:
    if not isinstance(value, str):
        return None
    try:
        return dt.date.fromisoformat(value[:10])
    except ValueError:
        return None


def _opaque_ref(value: Any) -> bool:
    """Accept private locator syntax, reject public URLs and empty values."""
    return isinstance(value, str) and 8 <= len(value) <= 240 and not value.startswith(("http://", "https://"))


def evaluate(record: dict[str, Any], today: dt.date | None = None) -> dict[str, Any]:
    today = today or dt.date.today()
    candidate = record.get("candidate") if isinstance(record.get("candidate"), dict) else {}
    digest = candidate.get("build_digest")
    required = record.get("required_lanes") or list(LANES)
    controls = record.get("controls") if isinstance(record.get("controls"), list) else []
    by_lane: dict[str, dict[str, Any]] = {}
    errors: list[str] = []

    if not isinstance(digest, str) or len(digest) < 12:
        errors.append("candidate.build_digest is required")
    if not _opaque_ref(record.get("private_evidence_root")):
        errors.append("private_evidence_root must be an opaque private reference")
    if not isinstance(required, list) or set(required) != set(LANES):
        errors.append("required_lanes must contain exactly the five pilot lanes")
        required = list(LANES)

    for control in controls:
        if not isinstance(control, dict):
            errors.append("a control is not an object")
            continue
        lane = control.get("lane")
        if lane not in LANES or lane in by_lane:
            errors.append(f"invalid or duplicate lane: {lane!r}")
            continue
        by_lane[lane] = control

    public_lanes = []
    for lane in LANES:
        control = by_lane.get(lane)
        status = PASS
        reasons: list[str] = []
        if control is None:
            status = "missing"
            reasons.append("no control record")
        else:
            if control.get("result") != PASS:
                status = str(control.get("result") or "missing")
                reasons.append("control did not pass")
            if control.get("build_digest") != digest:
                status = "blocked"
                reasons.append("build digest does not match candidate")
            if not _opaque_ref(control.get("private_evidence_ref")):
                status = "blocked"
                reasons.append("private evidence reference is missing or public")
            if not isinstance(control.get("approved_by"), str) or not control["approved_by"].strip():
                status = "blocked"
                reasons.append("approver is missing")
            expiry = _date(control.get("expires_at"))
            if expiry is None or expiry < today:
                status = "expired" if expiry else "blocked"
                reasons.append("approval is expired or has no valid expiry")
        public_lanes.append({"lane": lane, "status": status, "reasons": reasons})

    eligible = not errors and all(row["status"] == PASS for row in public_lanes)
    return {
        "decision": "eligible" if eligible else "blocked",
        "build_digest": digest if isinstance(digest, str) else None,
        "lanes": public_lanes,
        "errors": errors,
        "private_evidence": "redacted",
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="evaluate a private #3773 pilot sign-off record")
    parser.add_argument("record", type=Path, help="JSON record from the restricted review channel")
    parser.add_argument("--today", help="override date for offline review, YYYY-MM-DD")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    try:
        record = json.loads(args.record.read_text(encoding="utf-8"))
        result = evaluate(record, _date(args.today) if args.today else None)
    except (OSError, ValueError, TypeError) as error:
        print(f"sign-off: unusable record: {error}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(result, indent=2, sort_keys=True))
    else:
        print(f"decision: {result['decision']} build={result['build_digest'] or 'unknown'}")
        for lane in result["lanes"]:
            print(f"  {lane['status']:8} {lane['lane']}")
        for error in result["errors"]:
            print(f"  ERROR    {error}")
    return 0 if result["decision"] == "eligible" else 1


if __name__ == "__main__":
    raise SystemExit(main())
