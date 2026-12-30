#!/usr/bin/env python3
"""Offline plan/dry-run + loopback API runner for #4752 Mail wave4 retest.

Default offline modes are pure local JSON operations: no browser, server,
network, cargo or credentials. Live API mode is explicit, loopback-only and
requires an owner-only session file; it never claims browser UAT.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from uat_mail_wave4_lib import (  # noqa: E402
    Wave4Error, assert_no_secrets, canonical_json, load_session_headers,
    validate_live_config, HttpTransport,
)
from uat_mail_wave4_live import run_live_api  # noqa: E402
from uat_mail_wave4_plan import (  # noqa: E402
    DRY_RUN_SCHEMA, SCHEMA, build_dry_run, build_plan, validate_plan,
)


def _write_output(text: str, output: str | None) -> None:
    if output:
        path = Path(output)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def _live_api(args) -> int:
    if not args.session_file:
        raise Wave4Error("--live-api requires --session-file (owner-only 0600 JSON)")
    config = validate_live_config(args.base_url, args.cdp_url,
                                  args.max_requests, args.timeout_s)
    session = load_session_headers(args.session_file)
    try:
        transport = HttpTransport(config, session)
        report = run_live_api(transport)
    finally:
        session.clear()
    text = canonical_json(report)
    assert_no_secrets(json.loads(text), "live report output")
    _write_output(text + "\n", args.output)
    print(text)
    return 0 if report["status"] == "PASS" else 1


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="#4752 Mail wave4 offline plan and loopback API runner")
    parser.add_argument("--plan", action="store_true", help="emit deterministic wave4 retest plan JSON")
    parser.add_argument("--dry-run", action="store_true", help="emit deterministic non-executing dry-run JSON")
    parser.add_argument("--validate-plan", metavar="PATH", help="validate a plan JSON file")
    parser.add_argument("--live-api", action="store_true", help="run loopback-only API retest checks")
    parser.add_argument("--base-url", default="http://127.0.0.1:3000", help="loopback API base URL")
    parser.add_argument("--cdp-url", default="ws://127.0.0.1:9222/", help="loopback CDP URL (validated config only)")
    parser.add_argument("--session-file", help="owner-only JSON cookie list for --live-api")
    parser.add_argument("--max-requests", type=int, default=160)
    parser.add_argument("--timeout-s", type=float, default=20)
    parser.add_argument("--output", help="write JSON/text output to this file")
    args = parser.parse_args(argv)
    try:
        if args.validate_plan:
            try:
                data = json.loads(Path(args.validate_plan).read_text(encoding="utf-8"))
            except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
                print(canonical_json({"valid": False, "errors": [f"invalid plan JSON: {error}"]}))
                return 1
            errors = validate_plan(data)
            text = canonical_json({"valid": not errors, "errors": errors})
            _write_output(text + "\n", args.output)
            print(text)
            return 0 if not errors else 1
        if args.live_api:
            return _live_api(args)
        if args.dry_run:
            data = build_dry_run(build_plan())
            assert_no_secrets(data, "dry-run")
            text = canonical_json(data)
        else:
            data = build_plan()
            errors = validate_plan(data)
            if errors:
                raise Wave4Error("plan self-validation failed: " + "; ".join(errors[:3]))
            assert_no_secrets(data, "plan")
            text = canonical_json(data)
        _write_output(text + "\n", args.output)
        print(text)
        return 0
    except Wave4Error as error:
        print(canonical_json({"error": str(error)}), file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
