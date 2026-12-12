#!/usr/bin/env python3
"""Pure-Python tests for the legacy XRM OKR/knowledge/product/work-item importer.

Run with::

    python3 -m unittest scripts.tests.test_xrm_import_okr -v

Every test uses a temporary SQLite target and the committed synthetic fixture.
No network, PostgreSQL, credentials or production data are involved.
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import json
import re
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

from xrm import import_okr as imp  # noqa: E402

FIXTURE = SCRIPTS / "xrm" / "fixtures" / "sample_okr.jsonl"
EXPECTED = {
    "objectives": 2,
    "key_results": 3,
    "initiatives": 2,
    "risks": 2,
    "decision_gates": 2,
    "business_plans": 3,
    "knowledge_pages": 2,
    "knowledge_entries": 2,
    "products": 2,
    "product_features": 3,
    "product_plugins": 2,
    "tasks": 3,
    "items": 2,
}


def fixture_rows() -> list[dict]:
    return [
        json.loads(line)
        for line in FIXTURE.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]


def fetch(db: Path, query: str, params: tuple = ()) -> list[sqlite3.Row]:
    conn = sqlite3.connect(db)
    conn.row_factory = sqlite3.Row
    try:
        return conn.execute(query, params).fetchall()
    finally:
        conn.close()


def one(db: Path, query: str, params: tuple = ()) -> sqlite3.Row:
    return fetch(db, query, params)[0]


class ImporterTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "xrm_okr.db"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def apply(self, rows: list[dict] | None = None, area: str | None = None) -> dict:
        source = rows if rows is not None else fixture_rows()
        return imp.run(
            source,
            {"type": "test", "rows": len(source)},
            self.db,
            dry_run=False,
            area=area,
        )

    def test_fixture_covers_every_table(self) -> None:
        report = self.apply()
        self.assertEqual(report["totals"]["insert"], sum(EXPECTED.values()))
        self.assertEqual(report["totals"]["duplicate"], 0)
        self.assertEqual(report["entities"], EXPECTED)
        for table, expected in EXPECTED.items():
            with self.subTest(table=table):
                self.assertEqual(report["counts"][table]["insert"], expected)
                self.assertEqual(len(fetch(self.db, f"SELECT * FROM {table}")), expected)

    def test_objectives_and_key_results(self) -> None:
        self.apply()
        objectives = fetch(self.db, "SELECT * FROM objectives ORDER BY code")
        self.assertEqual([row["code"] for row in objectives], ["OBJ-1", "OBJ-2"])
        self.assertEqual(objectives[0]["title"], "Example Grow Revenue")
        self.assertEqual(objectives[0]["year"], 2026)
        self.assertEqual(objectives[0]["owner"], "Example Owner One")
        self.assertEqual(objectives[0]["status"], "active")

        results = fetch(self.db, "SELECT * FROM key_results ORDER BY code")
        self.assertEqual([row["code"] for row in results], ["KR-1.1", "KR-1.2", "KR-2.1"])
        self.assertEqual(results[0]["objective_code"], "OBJ-1")
        self.assertEqual(results[0]["metric"], "Example revenue")
        self.assertEqual(results[0]["baseline"], 1000.0)
        self.assertEqual(results[0]["target"], 2000.0)
        self.assertEqual(results[0]["score"], 0.25)
        self.assertEqual(results[2]["objective_code"], "OBJ-2")
        self.assertEqual(results[2]["score"], 1.0)

    def test_initiatives_risks_and_decision_gates(self) -> None:
        self.apply()
        initiatives = fetch(self.db, "SELECT * FROM initiatives ORDER BY code")
        self.assertEqual([row["code"] for row in initiatives], ["INIT-1", "INIT-2"])
        self.assertEqual(initiatives[0]["status"], "in_progress")
        self.assertEqual(initiatives[1]["owner"], "Example Owner Two")

        risks = fetch(self.db, "SELECT * FROM risks ORDER BY code")
        self.assertEqual([(row["code"], row["status"]) for row in risks],
                         [("RISK-1", "open"), ("RISK-2", "closed")])

        gates = fetch(self.db, "SELECT * FROM decision_gates ORDER BY code")
        self.assertEqual([(row["code"], row["status"]) for row in gates],
                         [("GATE-1", "pending"), ("GATE-2", "approved")])

    def test_business_plans_have_a_single_current_flag(self) -> None:
        self.apply()
        plans = fetch(self.db, "SELECT * FROM business_plans ORDER BY version, language")
        self.assertEqual(len(plans), 3)
        current = [row for row in plans if row["is_current"] == 1]
        self.assertEqual(len(current), 1)
        self.assertEqual(current[0]["legacy_id"], "33240000-0000-4000-8000-000000000013")
        self.assertEqual(current[0]["version"], "2")
        self.assertEqual(current[0]["language"], "en")
        self.assertEqual(current[0]["body"], "Example plan body two.")

        indexes = {
            row["name"]
            for row in fetch(
                self.db,
                "SELECT name FROM sqlite_master WHERE type = 'index'",
            )
        }
        self.assertIn("idx_business_plans_current", indexes)

        conn = sqlite3.connect(self.db)
        try:
            with self.assertRaises(sqlite3.IntegrityError):
                conn.execute(
                    "INSERT INTO business_plans "
                    "(legacy_id, version, language, title, body, is_current) "
                    "VALUES (?, ?, ?, ?, ?, 1)",
                    ("33240000-0000-4000-8000-000000000099", "3", "en",
                     "Example Plan 2027", "Example body."),
                )
        finally:
            conn.rollback()
            conn.close()

    def test_plan_current_resolution_is_deterministic(self) -> None:
        rows = [
            {"area": "okr", "kind": "business_plan", "legacy_id": "plan-a",
             "version": "1", "language": "en", "title": "Example A", "current": True},
            {"area": "okr", "kind": "business_plan", "legacy_id": "plan-b",
             "version": "2", "language": "en", "title": "Example B", "current": True},
            {"area": "okr", "kind": "business_plan", "legacy_id": "plan-c",
             "version": "3", "language": "en", "title": "Example C", "current": False},
        ]
        self.apply(rows)
        plans = {row["legacy_id"]: row["is_current"] for row in fetch(self.db, "SELECT * FROM business_plans")}
        self.assertEqual(plans, {"plan-a": 0, "plan-b": 1, "plan-c": 0})

    def test_knowledge_pages_and_entries(self) -> None:
        self.apply()
        pages = fetch(self.db, "SELECT * FROM knowledge_pages ORDER BY source_path")
        self.assertEqual(
            [row["source_path"] for row in pages],
            ["knowledge/example-handbook.md", "knowledge/example-policy.md"],
        )
        self.assertEqual(pages[1]["title"], "Example Policy")
        self.assertEqual(pages[1]["body"], "Example knowledge body one.")

        entries = fetch(self.db, "SELECT * FROM knowledge_entries ORDER BY question")
        self.assertEqual(len(entries), 2)
        self.assertEqual(entries[0]["question"], "What is the example policy?")
        self.assertEqual(json.loads(entries[0]["subjects"]), ["Example", "Policy"])

    def test_products_features_and_plugins(self) -> None:
        self.apply()
        products = fetch(self.db, "SELECT * FROM products ORDER BY key")
        self.assertEqual([(row["key"], row["status"]) for row in products],
                         [("example-addon", "planned"), ("example-product", "active")])

        features = fetch(self.db, "SELECT * FROM product_features ORDER BY key")
        self.assertEqual(len(features), 3)
        self.assertEqual(features[1]["product_key"], "example-addon")
        self.assertEqual(features[0]["product_key"], "example-product")

        plugins = fetch(self.db, "SELECT * FROM product_plugins ORDER BY key")
        self.assertEqual([(row["key"], row["enabled"]) for row in plugins],
                         [("example-plugin-one", 1), ("example-plugin-two", 0)])

    def test_tasks_and_items_keep_work_item_fields(self) -> None:
        self.apply()
        tasks = fetch(self.db, "SELECT * FROM tasks ORDER BY task_key")
        self.assertEqual([row["task_key"] for row in tasks], ["TASK-1", "TASK-2", "TASK-3"])
        self.assertEqual(tasks[0]["status"], "open")
        self.assertEqual(tasks[0]["owner"], "Example Owner One")
        self.assertEqual(tasks[0]["priority"], "high")
        self.assertEqual(tasks[0]["due"], "2026-01-15")

        items = fetch(self.db, "SELECT * FROM items ORDER BY title")
        self.assertEqual([(row["item_type"], row["status"]) for row in items],
                         [("issue", "open"), ("issue", "closed")])
        self.assertEqual(items[0]["owner"], "Example Owner Two")
        self.assertEqual(items[0]["priority"], "medium")

    def test_legacy_id_is_the_primary_key(self) -> None:
        self.apply()
        changed = dict(fixture_rows()[0], title="Example Changed Title", status="paused")
        report = self.apply([changed])
        self.assertEqual(report["counts"]["objectives"]["insert"], 0)
        self.assertEqual(report["counts"]["objectives"]["update"], 1)
        self.assertEqual(len(fetch(self.db, "SELECT * FROM objectives")), 2)
        stored = one(self.db, "SELECT * FROM objectives WHERE legacy_id = ?",
                     (changed["legacy_id"],))
        self.assertEqual(stored["title"], "Example Changed Title")
        self.assertEqual(stored["status"], "paused")

        repeat = self.apply([changed])
        self.assertEqual(repeat["counts"]["objectives"]["skip"], 1)
        self.assertEqual(repeat["counts"]["objectives"]["insert"], 0)

    def test_second_run_creates_zero_inserts_and_zero_duplicates(self) -> None:
        rows = fixture_rows()
        first = self.apply(rows)
        second = self.apply(rows)
        self.assertEqual(first["totals"]["insert"], sum(EXPECTED.values()))
        self.assertEqual(second["totals"]["insert"], 0)
        self.assertEqual(second["totals"]["duplicate"], 0)
        self.assertEqual(second["totals"]["skip"], sum(EXPECTED.values()))
        self.assertEqual(first["entities"], second["entities"])
        self.assertEqual(second["entities"], EXPECTED)

    def test_dry_run_writes_nothing(self) -> None:
        rows = fixture_rows()
        report = imp.run(rows, {"type": "test", "rows": len(rows)}, self.db, dry_run=True)
        self.assertTrue(report["dry_run"])
        self.assertEqual(report["totals"]["insert"], sum(EXPECTED.values()))
        self.assertFalse(self.db.exists())

        self.apply(rows)
        before = hashlib.sha256(self.db.read_bytes()).hexdigest()
        extra = {
            "area": "okr", "kind": "objective",
            "legacy_id": "33240000-0000-4000-8000-000000000098",
            "code": "OBJ-3", "title": "Example Dry Run", "year": 2026,
            "owner": "Example Owner One", "status": "active",
        }
        dry = imp.run(rows + [extra], {"type": "test", "rows": len(rows) + 1},
                      self.db, dry_run=True)
        after = hashlib.sha256(self.db.read_bytes()).hexdigest()
        self.assertEqual(dry["counts"]["objectives"]["insert"], 1)
        self.assertEqual(before, after)
        self.assertEqual(len(fetch(self.db, "SELECT * FROM objectives")), 2)

    def test_area_filter_imports_only_that_area(self) -> None:
        report = self.apply(area="knowledge")
        self.assertEqual(report["counts"]["knowledge_pages"]["insert"], 2)
        self.assertEqual(report["counts"]["knowledge_entries"]["insert"], 2)
        self.assertEqual(report["totals"]["insert"], 4)
        for table in ("objectives", "products", "tasks", "items"):
            self.assertEqual(report["counts"][table]["insert"], 0)
        self.assertEqual(report["entities"]["objectives"], 0)
        self.assertEqual(report["entities"]["knowledge_pages"], 2)

    def test_duplicate_legacy_id_in_one_source_is_reported_and_skipped(self) -> None:
        rows = fixture_rows()
        conflicting = dict(rows[0], title="Example Conflicting Objective")
        report = self.apply([*rows, conflicting])
        self.assertEqual(report["counts"]["objectives"]["duplicate"], 1)
        self.assertEqual(report["totals"]["duplicate"], 1)
        self.assertEqual(report["warnings"][0]["code"], "duplicate_legacy_id")
        self.assertEqual(one(self.db, "SELECT title FROM objectives WHERE code = 'OBJ-1'")["title"],
                         "Example Grow Revenue")

    def test_cli_flags_and_json_output(self) -> None:
        args = imp.parse_args(["--source", "fixture.jsonl"])
        self.assertTrue(args.dry_run)
        self.assertFalse(args.apply)
        self.assertIsNone(args.area)

        applied = imp.parse_args(["--source", "fixture.jsonl", "--apply"])
        self.assertFalse(applied.dry_run)
        self.assertTrue(applied.apply)

        filtered = imp.parse_args(["--source", "fixture.jsonl", "--area", "okr", "--json"])
        self.assertEqual(filtered.area, "okr")
        self.assertTrue(filtered.json)

        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            imp.parse_args(["--source", "fixture.jsonl", "--dry-run", "--apply"])

        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            code = imp.main(["--source", str(FIXTURE), "--target", str(self.db), "--apply", "--json"])
        self.assertEqual(code, 0)
        report = json.loads(output.getvalue())
        self.assertFalse(report["dry_run"])
        self.assertEqual(report["totals"]["insert"], sum(EXPECTED.values()))

    def test_fixture_has_no_secrets_and_uses_example_data(self) -> None:
        text = FIXTURE.read_text(encoding="utf-8")
        lowered = text.casefold()
        for marker in ("password", "secret", "api_key", "apikey", "token",
                       "private key", "-----begin", "akia", "postgresql://"):
            with self.subTest(marker=marker):
                self.assertNotIn(marker, lowered)
        self.assertIn("example.com", lowered)
        domains = set(re.findall(r"\b[a-z0-9.-]+\.(?:com|org|net|io|br)\b", lowered))
        self.assertEqual(domains, {"example.com"})
        self.assertTrue(all(row.get("kind") for row in fixture_rows()))
        self.assertTrue(all(row.get("legacy_id") for row in fixture_rows()))

        source = (SCRIPTS / "xrm" / "import_okr.py").read_text(encoding="utf-8").casefold()
        self.assertNotIn("postgresql://", source)
        self.assertNotIn("pgpassword", source)


if __name__ == "__main__":
    unittest.main(verbosity=2)
