#!/usr/bin/env python3
"""Offline, deterministic importer for legacy XRM OKR, knowledge, product and
work-item records.

The importer reads a synthetic JSONL fixture (or a JSON array), maps every row
to one target table and writes it to a local SQLite database.  ``legacy_id`` is
the primary key of every table, so importing the same source twice inserts
nothing and reports every row as a skip.

The default mode is a dry run: it computes the same insert/update/skip plan
without creating or writing the target file.  Pass ``--apply`` to persist.

No network, credentials, external packages or production data are used.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from xrm.okr_mapping import (  # noqa: E402
    AREAS,
    adapt_row,
    area_for_table,
    version_key,
)
from xrm.okr_store import COLUMNS, Store, TABLES  # noqa: E402


def load_jsonl(path: Path) -> list[dict]:
    rows: list[dict] = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            if not line.strip():
                continue
            parsed = json.loads(line)
            if not isinstance(parsed, dict):
                raise ValueError(f"{path}: every JSONL line must be an object")
            rows.append(parsed)
    return rows


def load_source(source: Path) -> tuple[list[dict], dict]:
    if not source.exists():
        raise FileNotFoundError(f"source fixture not found: {source}")
    suffix = source.suffix.casefold()
    if suffix in {".jsonl", ".ndjson"}:
        rows = load_jsonl(source)
        kind = "jsonl"
    elif suffix == ".json":
        parsed = json.loads(source.read_text(encoding="utf-8"))
        if isinstance(parsed, dict):
            parsed = parsed.get("rows", [])
        if not isinstance(parsed, list) or not all(isinstance(row, dict) for row in parsed):
            raise ValueError(f"{source}: expected a JSON array of objects")
        rows = parsed
        kind = "json"
    else:
        raise ValueError(f"unsupported fixture extension: {source.suffix}")
    return rows, {"type": kind, "path": str(source), "rows": len(rows)}


def empty_counts() -> dict[str, dict[str, int]]:
    return {
        table: {"insert": 0, "update": 0, "skip": 0, "duplicate": 0}
        for table in TABLES
    }


def choose_current_plan(plans: list[dict]) -> str:
    def key(entity: dict) -> tuple:
        return (version_key(entity["version"]), entity["language"], entity["legacy_id"])

    if not plans:
        return ""
    marked = [entity for entity in plans if entity.get("_current")]
    return max(marked or plans, key=key)["legacy_id"]


def run(
    rows: list[dict],
    source_meta: dict,
    target: Path,
    dry_run: bool,
    area: str | None = None,
) -> dict:
    if area is not None and area not in AREAS:
        raise ValueError(f"unknown area: {area!r}")
    store = Store(target, dry_run)
    counts = empty_counts()
    warnings: list[dict] = []

    unique: dict[tuple[str, str], tuple[str, dict]] = {}
    for raw in rows:
        adapted = adapt_row(raw)
        if adapted is None:
            warnings.append({"code": "unknown_kind", "row": raw.get("kind") or raw.get("type")})
            continue
        table, entity = adapted
        if area is not None and area_for_table(table) != area:
            continue
        key = (table, entity["legacy_id"])
        if key in unique:
            counts[table]["duplicate"] += 1
            warnings.append(
                {
                    "code": "duplicate_legacy_id",
                    "table": table,
                    "legacy_id": entity["legacy_id"],
                    "note": "later row with the same legacy_id was skipped",
                }
            )
            continue
        unique[key] = (table, entity)

    plans = [entity for table, entity in unique.values() if table == "business_plans"]
    current_id = choose_current_plan(plans)
    for entity in plans:
        entity["is_current"] = int(entity["legacy_id"] == current_id)
    store.ensure_single_current(current_id)
    ordered_plans = sorted(
        (item for item in unique.values() if item[0] == "business_plans"),
        key=lambda item: item[1]["legacy_id"] == current_id,
    )
    normal = [item for item in unique.values() if item[0] != "business_plans"]

    for table, entity in [*normal, *ordered_plans]:
        row = {column: entity.get(column) for column in COLUMNS[table]}
        status, _stored = store.upsert(table, row)
        counts[table][status] += 1

    totals = {
        key: sum(counts[table][key] for table in counts)
        for key in ("insert", "update", "skip", "duplicate")
    }
    report = {
        "dry_run": dry_run,
        "area": area,
        "source": source_meta,
        "target": {"path": str(target), "written": not dry_run},
        "counts": counts,
        "totals": totals,
        "entities": store.counts(),
        "warnings": warnings,
    }
    store.close()
    return report


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Import legacy XRM OKR, knowledge, products and work items.",
    )
    parser.add_argument("--source", type=Path, required=True, help="JSONL or JSON fixture")
    parser.add_argument(
        "--target", type=Path,
        default=Path(os.environ.get("XRM_TARGET_DB", "xrm_target.db")),
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="report only (default)")
    mode.add_argument("--apply", action="store_true", help="persist to the target")
    parser.add_argument("--json", action="store_true", help="print the report as JSON only")
    parser.add_argument("--area", choices=tuple(AREAS), help="import one area only")
    args = parser.parse_args(argv)
    args.dry_run = not args.apply
    return args


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        rows, source_meta = load_source(args.source)
        report = run(rows, source_meta, args.target, dry_run=not args.apply, area=args.area)
    except (OSError, ValueError) as exc:
        print(f"xrm-okr-import: {exc}", file=sys.stderr)
        return 2

    if args.json:
        print(json.dumps(report, ensure_ascii=True, indent=2))
    else:
        mode = "DRY RUN" if report["dry_run"] else "APPLY"
        print(
            f"xrm-okr-import {mode}: {report['source']['rows']} source rows "
            f"from {report['source']['type']}"
        )
        for table in TABLES:
            row = report["counts"][table]
            print(
                f"  {table:17s} insert={row['insert']:3d} update={row['update']:3d} "
                f"skip={row['skip']:3d} duplicate={row['duplicate']:3d} "
                f"total={report['entities'][table]}"
            )
        print(
            f"  totals            insert={report['totals']['insert']:3d} "
            f"update={report['totals']['update']:3d} "
            f"skip={report['totals']['skip']:3d} "
            f"duplicate={report['totals']['duplicate']:3d}"
        )
        if report["warnings"]:
            print(f"  warnings  {len(report['warnings'])}")
        if report["dry_run"]:
            print("  target not written (use --apply to persist)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
