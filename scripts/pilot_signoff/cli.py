"""Command-line and self-test entry points for the pilot sign-off (#3773)."""

from __future__ import annotations

import argparse
import json
import sys
from datetime import date
from pathlib import Path

from .common import LANE_IDS, SCHEMA
from .collect import collect_evidence
from .evaluate import Evaluation, evaluate
from .redact import public_report, public_safety_problems


def load_json(path: Path, label: str) -> object:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ValueError(f"cannot read {label} {path}: {error}") from error


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )


def _summary(evaluation: Evaluation) -> str:
    lines = [f"PILOT DECISION: {evaluation.decision.upper()} ({evaluation.build_id})"]
    for lane in evaluation.lanes:
        detail = lane.reasons[-1] if lane.reasons else ""
        lines.append(f"  {lane.lane:22} {lane.status.upper():7} {detail}")
    if evaluation.untested:
        lines.append("  untested: " + ", ".join(evaluation.untested))
    return "\n".join(lines)


def self_test() -> int:
    today = date(2026, 12, 14)
    digest = "sha256:" + "1" * 64
    other = "sha256:" + "2" * 64

    def candidate() -> dict:
        return {
            "build_id": "synthetic-pilot-2027-01-rc1",
            "build_digest": digest,
            "edition": "standard",
            "config_revision": "synthetic-config-7",
            "feature_inventory": ["docs", "sheets", "slides", "project", "mail"],
            "cohort": {"id": "synthetic-pilot", "max_accounts": 20, "external": True},
            "review_owner": "Security lead",
            "reviewed_at": "2026-12-14",
            "expires": "2027-01-31",
        }

    def lane(lane_id: str, **overrides) -> dict:
        record = {
            "lane": lane_id,
            "status": "pass",
            "build_digest": digest,
            "config_revision": "synthetic-config-7",
            "private_evidence_ref": f"restricted://assurance/pilot/{lane_id}",
            "approved_by": "Security lead",
            "reviewed_at": "2026-12-14",
            "expires": "2027-01-31",
        }
        record.update(overrides)
        return record

    def bundle() -> dict:
        return {
            "schema": SCHEMA,
            "classification": "restricted",
            "candidate": candidate(),
            "lanes": [lane(lane_id) for lane_id in LANE_IDS],
            "residual_risks": [],
        }

    checks = 0
    failures: list[str] = []

    def expect(name: str, condition: bool) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            failures.append(name)

    good = bundle()
    result = evaluate(good, today)
    expect("all matching lanes are go", result.decision == "go")
    expect("all five lanes pass", all(item.status == "pass" for item in result.lanes))
    public = public_report(good, result, today)
    expect("public record is safe", public_safety_problems(public) == [])
    expect(
        "public record has no private reference",
        "restricted://assurance" not in json.dumps(public),
    )

    mismatch = bundle()
    mismatch["lanes"][0] = lane("identity_boundaries", build_digest=other)
    mismatch_result = evaluate(mismatch, today)
    expect("build mismatch is blocked", mismatch_result.decision == "no_go")
    expect("mismatched lane is blocked", mismatch_result.lanes[0].status == "blocked")

    missing = bundle()
    missing["lanes"] = missing["lanes"][1:]
    missing_result = evaluate(missing, today)
    expect("missing lane is no_go", missing_result.decision == "no_go")
    expect("missing lane stays explicit", missing_result.lanes[0].status == "missing")
    expect(
        "missing lane is listed as untested",
        "identity_boundaries" in missing_result.untested,
    )

    failed = bundle()
    failed["lanes"][2] = lane("collaboration_mobile", status="fail")
    failed_result = evaluate(failed, today)
    expect("failed lane is no_go", failed_result.decision == "no_go")
    expect("failed lane keeps fail status", failed_result.lanes[2].status == "fail")

    expired_lane = bundle()
    expired_lane["lanes"][3] = lane("import_ai", expires="2026-12-14")
    expired_result = evaluate(expired_lane, today)
    expect("expired lane evidence is blocked", expired_result.lanes[3].status == "blocked")

    expired_decision = bundle()
    expired_decision["candidate"]["expires"] = "2026-12-14"
    expired_result = evaluate(expired_decision, today)
    expect("expired decision is explicit", expired_result.decision == "expired")
    expect(
        "expired decision blocks pass lanes",
        all(item.status != "pass" for item in expired_result.lanes),
    )

    unapproved = bundle()
    unapproved["lanes"][4] = lane("operations", approved_by="")
    expect(
        "missing lane approver is blocked",
        evaluate(unapproved, today).lanes[4].status == "blocked",
    )

    risky = bundle()
    risky["residual_risks"] = [{
        "severity": "high",
        "scope": "synthetic document export",
        "approved_by": "Security lead",
        "expires": "2026-12-14",
        "private_evidence_ref": "restricted://assurance/pilot/risk",
    }]
    expect("expired high-risk approval is no_go", evaluate(risky, today).decision == "no_go")

    leaky = bundle()
    leaky["candidate"]["build_id"] = "pilot@example.com /home/private/build"
    leaky["candidate"]["review_owner"] = "owner@example.com"
    leaky["lanes"][0] = lane("identity_boundaries", findings="secret-acme-doc")
    leaky_public = public_report(leaky, evaluate(leaky, today), today)
    rendered = json.dumps(leaky_public)
    expect(
        "private email and path are redacted",
        "pilot@example.com" not in rendered and "/home/" not in rendered,
    )
    expect("private findings never reach public", "secret-acme-doc" not in rendered)
    expect(
        "redacted public record still passes safety",
        public_safety_problems(leaky_public) == [],
    )

    collected = collect_evidence(
        candidate(), [lane(lane_id) for lane_id in LANE_IDS], strict=True
    )
    expect(
        "collection hashes every artifact",
        all(item["evidence_sha256"].startswith("sha256:") for item in collected["lanes"]),
    )
    expect(
        "collection pins the candidate digest",
        all(item["build_digest"] == digest for item in collected["lanes"]),
    )
    expect("collected bundle is go", evaluate(collected, today).decision == "go")
    try:
        collect_evidence(candidate(), [lane("identity_boundaries", build_digest=other)])
    except ValueError:
        expect("collection rejects another build", True)
    else:
        expect("collection rejects another build", False)

    if failures:
        print(f"pilot_signoff_evidence self-test: FAIL ({len(failures)}/{checks})")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print(f"pilot_signoff_evidence self-test: PASS ({checks}/{checks})")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Private pilot security sign-off (#3773)")
    parser.add_argument("--self-test", action="store_true", help="prove the gate fails closed")
    parser.add_argument("--collect", action="store_true", help="pin raw evidence to a candidate")
    parser.add_argument("--candidate", type=Path, help="candidate build record (collect)")
    parser.add_argument(
        "--evidence",
        type=Path,
        nargs="+",
        help="raw lane evidence JSON files (collect)",
    )
    parser.add_argument("--private", type=Path, help="restricted evidence bundle")
    parser.add_argument("--private-out", type=Path, help="write the collected bundle")
    parser.add_argument("--public-out", type=Path, help="write the sanitized public record")
    parser.add_argument("--today", default=None, help="ISO date for expiry checks")
    parser.add_argument("--json", action="store_true", help="print the sanitized public record")
    parser.add_argument("--verbose", action="store_true", help="print every lane reason")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()
    try:
        today = date.fromisoformat(args.today) if args.today else date.today()
    except ValueError:
        print(f"error: --today must be YYYY-MM-DD, got {args.today!r}", file=sys.stderr)
        return 2

    if args.collect:
        if not args.candidate or not args.evidence or not args.private_out:
            print(
                "error: --collect needs --candidate, --evidence and --private-out",
                file=sys.stderr,
            )
            return 2
        try:
            candidate = load_json(args.candidate, "candidate")
            records = [load_json(path, "evidence") for path in args.evidence]
            bundle = collect_evidence(candidate, records, [path.name for path in args.evidence])
        except ValueError as error:
            print(f"error: {error}", file=sys.stderr)
            return 2
        write_json(args.private_out, bundle)
        result = evaluate(bundle, today)
        print(_summary(result))
        print(f"collected {len(bundle['lanes'])} lane record(s) into {args.private_out}")
        if result.decision != "go":
            print("note: evidence is collected but the sign-off is not yet go", file=sys.stderr)
        return 0

    if not args.private:
        parser.print_usage(sys.stderr)
        print(
            "error: --private is required unless --collect or --self-test is used",
            file=sys.stderr,
        )
        return 2
    try:
        bundle = load_json(args.private, "private bundle")
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    result = evaluate(bundle, today)
    print(_summary(result))
    if args.verbose:
        for lane in result.lanes:
            for reason in lane.reasons:
                print(f"  {lane.lane}: {reason}")
    if args.public_out or args.json:
        try:
            public = public_report(bundle, result, today)
        except ValueError as error:
            print(f"error: {error}", file=sys.stderr)
            return 2
        if args.public_out:
            write_json(args.public_out, public)
            print(f"wrote sanitized public record to {args.public_out}")
        if args.json:
            print(json.dumps(public, indent=2, sort_keys=True))
    if result.errors:
        for error in result.errors:
            print(f"error: {error}", file=sys.stderr)
    return 0 if result.decision == "go" else 1
