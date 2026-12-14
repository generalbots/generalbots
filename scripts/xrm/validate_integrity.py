#!/usr/bin/env python3
"""Validate and repair XRM portfolio migration and pipeline integrity.

The tool reads the SQLite mirror produced by ``scripts/xrm/import_entities.py``
(``accounts``/``contacts``/``leads``) plus, when present, the pipeline tables
``pipelines``/``pipeline_stages``/``deals`` (prefixed ``xrm_`` names are also
accepted).  It reports every disagreement and, with ``--apply``, writes a
deterministic repair.  The default is a dry run: an existing target is opened
read-only and nothing is created or written.

Repairs are idempotent: the plan is derived from the stored rows, so a second
``--apply`` finds nothing left to change.  Issues that would require inventing
data (a contact pointing at an account that does not exist, duplicate default
pipelines, unknown categories) are reported as *unrepairable* for a human.

Run::

    python3 scripts/xrm/validate_integrity.py --target /tmp/xrm_target.db
    python3 scripts/xrm/validate_integrity.py --target /tmp/xrm_target.db --apply
"""

from __future__ import annotations

import argparse
import json
import os
import sqlite3
import sys
from pathlib import Path
from typing import Any

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from xrm import integrity  # noqa: E402
from xrm import pipeline_integrity as stage_rules  # noqa: E402

PORTFOLIO_TABLES = ("accounts", "contacts", "leads")
PIPELINE_TABLES = ("pipelines", "pipeline_stages", "deals")
TABLE_ALIASES = {
    "accounts": ("accounts", "xrm_accounts"),
    "contacts": ("contacts", "xrm_contacts"),
    "leads": ("leads", "xrm_leads"),
    "pipelines": ("pipelines", "xrm_pipelines"),
    "pipeline_stages": ("pipeline_stages", "xrm_pipeline_stages"),
    "deals": ("deals", "xrm_deals"),
}


def _quote(name: str) -> str:
    return '"' + name.replace('"', '""') + '"'


class Target:
    """SQLite target that never writes during a dry run."""

    def __init__(self, path: Path, dry_run: bool):
        if not path.exists():
            raise FileNotFoundError(f"target not found: {path}")
        self.path = path
        self.dry_run = dry_run
        source = f"file:{path}?mode=ro" if dry_run else str(path)
        self.conn = sqlite3.connect(source, uri=dry_run)
        self.conn.row_factory = sqlite3.Row
        self._tables = {
            row["name"]
            for row in self.conn.execute("SELECT name FROM sqlite_master WHERE type='table'")
        }
        self._columns: dict[str, set[str]] = {}

    def resolve(self, logical: str) -> str | None:
        for name in TABLE_ALIASES[logical]:
            if name in self._tables:
                return name
        return None

    def columns(self, actual: str) -> set[str]:
        if actual not in self._columns:
            self._columns[actual] = {
                row["name"] for row in self.conn.execute(f"PRAGMA table_info({_quote(actual)})")
            }
        return self._columns[actual]

    def read(self, actual: str) -> list[dict[str, Any]]:
        rows = self.conn.execute(f"SELECT * FROM {_quote(actual)}").fetchall()
        return [dict(row) for row in rows]

    def update(self, actual: str, row_id: str, values: dict[str, Any]) -> None:
        if self.dry_run:
            return
        allowed = {key: value for key, value in values.items() if key in self.columns(actual)}
        if not allowed:
            return
        assignments = ", ".join(f"{_quote(key)} = ?" for key in allowed)
        self.conn.execute(
            f"UPDATE {_quote(actual)} SET {assignments} WHERE id = ?",
            [*allowed.values(), row_id],
        )

    def insert(self, actual: str, values: dict[str, Any]) -> None:
        if self.dry_run:
            return
        allowed = {key: value for key, value in values.items() if key in self.columns(actual)}
        if not allowed:
            return
        columns = ", ".join(_quote(key) for key in allowed)
        placeholders = ", ".join("?" for _ in allowed)
        self.conn.execute(
            f"INSERT OR REPLACE INTO {_quote(actual)} ({columns}) VALUES ({placeholders})",
            list(allowed.values()),
        )

    def close(self) -> None:
        if not self.dry_run:
            self.conn.commit()
        self.conn.close()


def _violation(table: str, row_id: str, values: dict[str, Any], codes: list[str]) -> dict[str, Any]:
    return {"table": table, "id": row_id, "codes": codes, "values": values}


def _portfolio_report(target: Target, dry_run: bool) -> dict[str, Any]:
    rows_by_table: dict[str, list[dict[str, Any]]] = {}
    repairs: list[dict[str, Any]] = []
    issues: list[dict[str, Any]] = []
    for table in PORTFOLIO_TABLES:
        actual = target.resolve(table)
        if actual is None:
            rows_by_table[table] = []
            continue
        rows = target.read(actual)
        rows_by_table[table] = rows
        for row in rows:
            values, codes = integrity.plan_row(table, row)
            row_id = str(row.get("id") or "")
            if not row_id:
                issues.append({"code": "missing_id", "table": table, "id": "", "detail": "row has no id"})
                continue
            if values:
                repairs.append(_violation(table, row_id, values, codes))
    account_ids = {str(row.get("id") or "") for row in rows_by_table["accounts"]}
    issues.extend(integrity.unrepaired_contact_links(rows_by_table["contacts"], account_ids))
    if not dry_run:
        for repair in repairs:
            actual = target.resolve(repair["table"])
            if actual is not None:
                target.update(actual, repair["id"], repair["values"])
    return {
        "rows": integrity.portfolio_summary(rows_by_table),
        "categories": integrity.portfolio_counts(rows_by_table),
        "violations": repairs + issues,
        "repairs": repairs,
        "unrepairable": issues,
    }


def _pipeline_report(target: Target, dry_run: bool) -> dict[str, Any]:
    actual = {logical: target.resolve(logical) for logical in PIPELINE_TABLES}
    present = any(actual.values())
    report: dict[str, Any] = {
        "present": present,
        "rows": {logical: 0 for logical in PIPELINE_TABLES},
        "categories": {},
        "violations": [],
        "repairs": [],
        "unrepairable": [],
    }
    if not present:
        return report

    pipelines = target.read(actual["pipelines"]) if actual["pipelines"] else []
    stages = target.read(actual["pipeline_stages"]) if actual["pipeline_stages"] else []
    deals = target.read(actual["deals"]) if actual["deals"] else []
    report["rows"] = {"pipelines": len(pipelines), "pipeline_stages": len(stages), "deals": len(deals)}

    pipelines, pipeline_updates, pipeline_issues = stage_rules.plan_pipelines(pipelines)
    stages, stage_updates, stage_inserts = stage_rules.plan_stages(stages, pipelines)
    deal_updates, deal_issues = stage_rules.plan_deals(deals, stages, pipelines)

    issues: list[dict[str, Any]] = []
    for issue in pipeline_issues + deal_issues:
        issue.setdefault("table", "pipeline_stages")
        issues.append(issue)

    repairs: list[dict[str, Any]] = []
    for update in pipeline_updates:
        repairs.append(_violation("pipelines", update["id"], update["values"], ["pipeline_metadata"]))
    for update in stage_updates:
        repairs.append(_violation("pipeline_stages", update["id"], update["values"], ["stage_metadata"]))
    for insert in stage_inserts:
        values = insert["values"]
        repairs.append(_violation("pipeline_stages", str(values.get("id") or ""), values, insert["codes"]))
    for update in deal_updates:
        repairs.append(_violation("deals", update["id"], update["values"], update["codes"]))

    report["violations"] = repairs + issues
    report["repairs"] = repairs
    report["unrepairable"] = issues
    pipeline_category = {
        str(row.get("id") or ""): str(row.get("category_slug") or "") for row in pipelines
    }
    counts: dict[str, int] = {}
    for stage in stages:
        category = str(stage.get("category_slug") or "") or pipeline_category.get(
            str(stage.get("pipeline_id") or ""), "global"
        )
        counts[category] = counts.get(category, 0) + 1
    report["categories"] = dict(sorted(counts.items()))

    if not dry_run:
        for update in pipeline_updates:
            if actual["pipelines"]:
                target.update(actual["pipelines"], update["id"], update["values"])
        for update in stage_updates:
            if actual["pipeline_stages"]:
                target.update(actual["pipeline_stages"], update["id"], update["values"])
        for insert in stage_inserts:
            if actual["pipeline_stages"]:
                target.insert(actual["pipeline_stages"], insert["values"])
        for update in deal_updates:
            if actual["deals"]:
                target.update(actual["deals"], update["id"], update["values"])
    return report


def run(target_path: Path, dry_run: bool = True) -> dict[str, Any]:
    """Validate ``target_path``; write repairs only when ``dry_run`` is false."""
    target = Target(target_path, dry_run)
    try:
        portfolio = _portfolio_report(target, dry_run)
        pipelines = _pipeline_report(target, dry_run)
    finally:
        target.close()

    violations = len(portfolio["violations"]) + len(pipelines["violations"])
    unrepairable = len(portfolio["unrepairable"]) + len(pipelines["unrepairable"])
    return {
        "dry_run": dry_run,
        "target": {"path": str(target_path), "written": not dry_run},
        "portfolio": portfolio,
        "pipelines": pipelines,
        "totals": {
            "violations": violations,
            "repairs": len(portfolio["repairs"]) + len(pipelines["repairs"]),
            "unrepairable": unrepairable,
        },
    }


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Validate/repair XRM portfolio migration and pipeline integrity."
    )
    parser.add_argument(
        "--target",
        type=Path,
        default=Path(os.environ.get("XRM_TARGET_DB", "xrm_target.db")),
        help="SQLite mirror to validate (default: XRM_TARGET_DB or xrm_target.db)",
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="report only, write nothing (default)")
    mode.add_argument("--apply", action="store_true", help="persist the repair plan")
    parser.add_argument("--json", action="store_true", help="print the report as JSON only")
    return parser.parse_args(argv)


def _print_report(report: dict[str, Any]) -> None:
    mode = "DRY RUN" if report["dry_run"] else "APPLY"
    print(f"xrm-integrity {mode}: {report['target']['path']}")
    portfolio = report["portfolio"]
    rows = portfolio["rows"]
    print(
        "  portfolio  accounts={accounts} contacts={contacts} leads={leads} "
        "portfolios={portfolio_rows}".format(**rows)
    )
    used = ", ".join(
        f"{slug}={sum(counts.values())}"
        for slug, counts in portfolio["categories"].items()
        if sum(counts.values())
    )
    if used:
        print(f"             {used}")
    pipelines = report["pipelines"]
    if pipelines["present"]:
        count = pipelines["rows"]
        print(
            f"  pipelines  pipelines={count['pipelines']} stages={count['pipeline_stages']} "
            f"deals={count['deals']}"
        )
    else:
        print("  pipelines  not present in this target (stage checks skipped)")
    totals = report["totals"]
    print(
        f"  totals     violations={totals['violations']} repairs={totals['repairs']} "
        f"unrepairable={totals['unrepairable']}"
    )
    for issue in portfolio["unrepairable"] + pipelines["unrepairable"]:
        print(f"    manual   {issue['code']}: {issue['table']} {issue['id']} {issue.get('detail', '')}")
    if report["dry_run"] and totals["repairs"]:
        print("  target not written (use --apply to persist the repair plan)")


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        report = run(args.target, dry_run=not args.apply)
    except (OSError, sqlite3.Error) as exc:
        print(f"xrm-integrity: {exc}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(report, ensure_ascii=True, indent=2, sort_keys=True))
    else:
        _print_report(report)
    return 1 if report["totals"]["unrepairable"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
