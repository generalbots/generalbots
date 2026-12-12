#!/usr/bin/env python3
"""Compare a legacy drive catalogue with the GB Drive index.

The two sides are plain path lists (one path per line), which keeps the tool
independent of either database. Normalisation removes the bucket/prefix used by
each side so the comparison is on the object path only.

Usage:
  python3 scripts/uat/drive_parity.py --legacy /tmp/xrm_drive.txt --gb /tmp/gb_drive.txt
  python3 scripts/uat/drive_parity.py --legacy a.txt --gb b.txt --json
"""
from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Iterable


def normalise(path: str) -> str:
    """Return a comparable object path.

    Accepts a bare path, a path under ``pragmatismo.gbai/``, or a Windows-style
    path. Empty/blank lines are ignored by the caller.
    """
    value = path.strip().replace("\\", "/").strip("/")
    for prefix in ("pragmatismo.gbai/", "pragmatismogb.gbai/"):
        if value.startswith(prefix):
            value = value[len(prefix) :]
            break
    return value


def load_paths(lines: Iterable[str]) -> set[str]:
    return {normalise(line) for line in lines if line.strip()}


def compare(legacy: Iterable[str], gb: Iterable[str]) -> dict:
    legacy_set = load_paths(legacy)
    gb_set = load_paths(gb)
    missing = sorted(legacy_set - gb_set)
    extra = sorted(gb_set - legacy_set)
    return {
        "legacy": len(legacy_set),
        "gb": len(gb_set),
        "overlap": len(legacy_set & gb_set),
        "missing": len(missing),
        "extra": len(extra),
        "missing_paths": missing,
        "extra_paths": extra,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy", required=True, help="legacy path list")
    parser.add_argument("--gb", required=True, help="GB path list")
    parser.add_argument("--json", action="store_true", help="JSON output")
    args = parser.parse_args()

    with open(args.legacy, encoding="utf-8", errors="replace") as handle:
        legacy = handle.readlines()
    with open(args.gb, encoding="utf-8", errors="replace") as handle:
        gb = handle.readlines()

    result = compare(legacy, gb)
    if args.json:
        print(json.dumps(result, indent=2))
    else:
        print(
            f"legacy={result['legacy']} gb={result['gb']} "
            f"overlap={result['overlap']} missing={result['missing']} "
            f"extra={result['extra']}"
        )
        for path in result["missing_paths"][:20]:
            print("MISSING", path)
        for path in result["extra_paths"][:20]:
            print("EXTRA", path)
    return 0 if result["missing"] == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
