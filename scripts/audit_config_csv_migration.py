#!/usr/bin/env python3
"""Audit an exported fleet inventory before retiring the config.csv shim.

The importer records ``config-csv-import-status`` per bot.  This command is
intentionally offline: an operator exports rows from the settings store and
passes the JSON file here.  An empty, malformed, duplicate, or incomplete
inventory is never treated as proof that the shim can be removed.

Accepted input is either a JSON array of objects or an object containing a
``bots`` array.  Each row must contain a non-empty ``bot_id`` and a status
field named ``status`` or ``config_csv_import_status``.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

COMPLETE = "complete"
VALID = {"complete", "pending", "failed", "unknown"}


def load_rows(path: Path) -> list[dict[str, Any]]:
    value = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(value, dict):
        value = value.get("bots")
    if not isinstance(value, list) or not value:
        raise ValueError("inventory must contain a non-empty JSON array of bots")
    if any(not isinstance(row, dict) for row in value):
        raise ValueError("every inventory row must be an object")
    return value


def audit(rows: list[dict[str, Any]]) -> dict[str, Any]:
    seen: set[str] = set()
    counts = {state: 0 for state in sorted(VALID)}
    errors: list[str] = []
    for index, row in enumerate(rows, start=1):
        bot_id = row.get("bot_id")
        if not isinstance(bot_id, str) or not bot_id.strip():
            errors.append(f"row {index}: missing bot_id")
            continue
        bot_id = bot_id.strip()
        if bot_id in seen:
            errors.append(f"row {index}: duplicate bot_id {bot_id}")
            continue
        seen.add(bot_id)
        raw = row.get("status", row.get("config_csv_import_status"))
        status = raw.strip().lower() if isinstance(raw, str) else "unknown"
        if status not in VALID:
            errors.append(f"row {index} ({bot_id}): invalid status {raw!r}")
            status = "unknown"
        counts[status] += 1

    ready = not errors and counts["complete"] == len(rows)
    return {
        "claim_ready": ready,
        "unverified": not ready,
        "bot_count": len(rows),
        "counts": counts,
        "errors": errors,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inventory", type=Path, help="exported fleet inventory JSON")
    parser.add_argument("--json", action="store_true", help="emit JSON only")
    args = parser.parse_args(argv)
    try:
        report = audit(load_rows(args.inventory))
    except (OSError, json.JSONDecodeError, ValueError) as exc:
        report = {"claim_ready": False, "unverified": True, "errors": [str(exc)]}
    if args.json:
        print(json.dumps(report, sort_keys=True))
    else:
        verdict = "READY" if report["claim_ready"] else "UNVERIFIED"
        print(f"config.csv fleet audit: {verdict}")
        print(json.dumps(report, indent=2, sort_keys=True))
    return 0 if report["claim_ready"] else 2


def self_test() -> None:
    assert audit([{"bot_id": "a", "status": "complete"}])["claim_ready"]
    assert not audit([{"bot_id": "a", "status": "pending"}])["claim_ready"]
    assert not audit([{"bot_id": "a", "status": "complete"}, {"bot_id": "a", "status": "complete"}])["claim_ready"]
    assert not audit([{"bot_id": "a", "status": "bogus"}])["claim_ready"]


if __name__ == "__main__":
    if len(sys.argv) == 2 and sys.argv[1] == "--self-test":
        self_test()
        print("RESULT: ok")
        raise SystemExit(0)
    raise SystemExit(main())
