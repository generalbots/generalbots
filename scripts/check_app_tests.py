#!/usr/bin/env python3
"""Validate the offline utility-app smoke/journey contract (#4019).

Usage:
  python3 scripts/check_app_tests.py
The contract distinguishes available, blocked, failed and untested claims.
This check only reads repository files; it does not start services or browsers.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEST_DIR = ROOT / "botui/ui/suite/tests/webtest-apps"
CONTRACT = ROOT / "issues/app-contracts/utility-apps.toml"
STATUS_VALUES = {"available", "blocked", "failed", "untested"}

# Apps that must have a webtest-apps/<app>.js suite.
REQUIRED_APPS = [
    "timer",
    "notes",
    "notepad",
    "recycle",
    "snapshot",
    "calculator",
    "weather",
    "store",
    "timeclock",
    "lists",
    "photos",
]
UTILITY_APPS = (*REQUIRED_APPS, "translation")


def contract_rows():
    try:
        import tomllib
        with CONTRACT.open("rb") as handle:
            payload = tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError, ModuleNotFoundError) as error:
        raise ValueError(f"cannot read {CONTRACT}: {error}") from error
    apps = payload.get("app")
    if not isinstance(apps, dict):
        raise ValueError("contract has no [app.<id>] records")
    rows = []
    for app in UTILITY_APPS:
        entry = apps.get(app)
        if not isinstance(entry, dict):
            raise ValueError(f"{app}: missing contract record")
        for kind in ("smoke", "journey"):
            status = str(entry.get(kind, "")).strip().lower()
            evidence = str(entry.get(kind + "_evidence", "")).strip()
            if status not in STATUS_VALUES:
                raise ValueError(f"{app}: {kind} has invalid status {status!r}")
            if not evidence:
                raise ValueError(f"{app}: {kind}_evidence is required")
            if status != "available" and not str(entry.get(kind + "_reason", "")).strip():
                raise ValueError(f"{app}: {kind}_reason is required for {status}")
            rows.append({"app": app, "kind": kind, "status": status, "evidence": evidence})
    return rows


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    missing = []
    present = []
    for app in REQUIRED_APPS:
        test_file = TEST_DIR / f"{app}.js"
        if test_file.exists():
            present.append(app)
        else:
            missing.append(app)

    print("webtest-apps budget (#2418)")
    print(f"  test dir: {TEST_DIR}")
    print(f"  required: {len(REQUIRED_APPS)}")
    print(f"  present : {len(present)}")
    for app in present:
        print(f"    ✓ {app} -> {TEST_DIR / (app + '.js')}")
    if missing:
        print(f"  missing : {len(missing)}")
        for app in missing:
            print(f"    ✗ {app} (expected {TEST_DIR / (app + '.js')})")
        return 1

    try:
        rows = contract_rows()
    except ValueError as error:
        print(f"  contract: ERROR: {error}", file=sys.stderr)
        return 1
    counts = {status: sum(row["status"] == status for row in rows) for status in sorted(STATUS_VALUES)}
    print("  contract: " + ", ".join(f"{key}={value}" for key, value in counts.items()))
    if args.report:
        args.report.write_text(json.dumps({"issue": 4019, "rows": rows}, indent=2) + "\n", encoding="utf-8")
    print("  result  : OK (suite files and offline contract agree)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
