#!/usr/bin/env python3
"""Offline tests for the XRM integrity validator (#3343).

Run with::

    python3 -m unittest scripts.tests.test_xrm_validate_integrity -v

Every test uses a temporary SQLite mirror.  No network, PostgreSQL, browser or
production data is involved.
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
ROOT = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

from xrm import import_entities as imp  # noqa: E402
from xrm import integrity, pipeline_integrity, validate_integrity  # noqa: E402
from xrm.categories import CANONICAL_CATEGORIES  # noqa: E402

PIPELINE_SCHEMA = (
    "CREATE TABLE pipelines (id TEXT PRIMARY KEY, category_slug TEXT, name TEXT NOT NULL, "
    "is_default INTEGER NOT NULL DEFAULT 0, branch_id TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE pipeline_stages (id TEXT PRIMARY KEY, pipeline_id TEXT, category_slug TEXT, "
    "name TEXT NOT NULL, key TEXT, label TEXT, stage_order INTEGER NOT NULL DEFAULT 0, "
    "probability INTEGER NOT NULL DEFAULT 0, is_won INTEGER NOT NULL DEFAULT 0, "
    "is_lost INTEGER NOT NULL DEFAULT 0, required_fields TEXT NOT NULL DEFAULT '[]', "
    "branch_id TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE deals (id TEXT PRIMARY KEY, category_slug TEXT, stage_id TEXT, stage TEXT, "
    "probability INTEGER, won INTEGER, branch_id TEXT NOT NULL DEFAULT '')",
)


def connect(db: Path) -> sqlite3.Connection:
    conn = sqlite3.connect(db)
    conn.row_factory = sqlite3.Row
    return conn


def create_pipeline_db(
    db: Path,
    pipelines: list[tuple] | None = None,
    stages: list[tuple] | None = None,
    deals: list[tuple] | None = None,
) -> None:
    conn = connect(db)
    for statement in PIPELINE_SCHEMA:
        conn.execute(statement)
    for row in pipelines or []:
        conn.execute("INSERT INTO pipelines VALUES (?,?,?,?,?)", row)
    for row in stages or []:
        conn.execute(
            "INSERT INTO pipeline_stages VALUES (?,?,?,?,?,?,?,?,?,?,?,?)", row
        )
    for row in deals or []:
        conn.execute("INSERT INTO deals VALUES (?,?,?,?,?,?,?)", row)
    conn.commit()
    conn.close()


def default_stages(
    category: str = "customer", pipeline: str = "p1", branch: str = "b1"
) -> list[tuple]:
    rows = []
    for index, phase in enumerate(pipeline_integrity.DEFAULT_PIPELINES[category], start=1):
        rows.append(
            (
                f"s-{category}-{phase.key}", pipeline, category, phase.key, phase.key,
                phase.label, index, phase.probability, int(phase.is_won),
                int(phase.is_lost), "[]", branch,
            )
        )
    return rows


def fetch(db: Path, query: str, params: tuple = ()) -> list[sqlite3.Row]:
    conn = connect(db)
    try:
        return conn.execute(query, params).fetchall()
    finally:
        conn.close()


def stage_of(category: str, key: str) -> tuple:
    return next(row for row in default_stages(category) if row[3] == key)


class CatalogueContractTest(unittest.TestCase):
    def test_every_canonical_category_has_a_default_pipeline(self) -> None:
        self.assertEqual(set(pipeline_integrity.DEFAULT_PIPELINES), set(CANONICAL_CATEGORIES))
        for category, phases in pipeline_integrity.DEFAULT_PIPELINES.items():
            with self.subTest(category=category):
                self.assertGreaterEqual(len(phases), 4)
                keys = [phase.key for phase in phases]
                self.assertEqual(len(keys), len(set(keys)), "phase keys must be unique")
                self.assertEqual(sum(1 for phase in phases if phase.is_won), 1)
                self.assertEqual(sum(1 for phase in phases if phase.is_lost), 1)

    def test_global_stage_seed_matches_the_six_stage_contract(self) -> None:
        keys = [phase.key for phase in pipeline_integrity.GLOBAL_STAGES]
        self.assertEqual(keys, ["new", "qualified", "proposal", "negotiation", "won", "lost"])
        self.assertTrue(pipeline_integrity.GLOBAL_STAGES[-2].is_won)
        self.assertTrue(pipeline_integrity.GLOBAL_STAGES[-1].is_lost)

    def test_portfolios_render_the_four_listed_categories(self) -> None:
        self.assertEqual(
            integrity.PORTFOLIO_CATEGORIES,
            ("investor_fund", "investor_angel", "partner", "customer"),
        )
        self.assertTrue(set(integrity.PORTFOLIO_CATEGORIES) <= set(CANONICAL_CATEGORIES))
        script = (SCRIPTS / ".." / "botui" / "ui" / "suite" / "xrm" / "xrm-relationships.js")
        text = script.read_text(encoding="utf-8")
        for category in integrity.PORTFOLIO_CATEGORIES:
            self.assertIn(f"{category}:", text)

    def test_catalogue_agrees_with_the_rust_seeds(self) -> None:
        rust = (ROOT / "botserver" / "crates" / "botxrm" / "src" / "pipeline_defaults.rs")
        text = rust.read_text(encoding="utf-8")
        for category, phases in pipeline_integrity.DEFAULT_PIPELINES.items():
            with self.subTest(category=category):
                self.assertIn(f'"{category}"', text)
                for phase in phases:
                    self.assertIn(f'"{phase.key}"', text)
        stages = (ROOT / "botserver" / "crates" / "botxrm" / "src" / "stages.rs")
        stage_text = stages.read_text(encoding="utf-8")
        for phase in pipeline_integrity.GLOBAL_STAGES:
            self.assertIn(f'("{phase.key}",', stage_text)


class PortfolioIntegrityTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "xrm_target.db"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_clean_import_has_nothing_to_repair(self) -> None:
        rows = [
            {"legacy_id": "1", "kind": "investor", "contact_type": "fund",
             "name": "Example Fund", "org_name": "Example Fund", "first_name": "User",
             "last_name": "One", "email": "u@example.com", "status": "active"},
            {"legacy_id": "2", "kind": "lead", "contact_type": "lead",
             "name": "Example Lead", "org_name": "", "email": "l@example.com"},
        ]
        imp.run(rows, {"type": "test", "rows": 2}, self.db, dry_run=False)
        report = validate_integrity.run(self.db, dry_run=True)
        self.assertEqual(report["totals"], {"violations": 0, "repairs": 0, "unrepairable": 0})
        self.assertEqual(report["portfolio"]["rows"]["accounts"], 1)
        self.assertEqual(report["portfolio"]["rows"]["leads"], 1)

    def test_repairs_category_name_flag_and_tags(self) -> None:
        conn = connect(self.db)
        conn.execute(
            "CREATE TABLE accounts (id TEXT PRIMARY KEY, legacy_id TEXT, category TEXT, "
            "legacy_kind TEXT, legacy_contact_type TEXT, name TEXT, normalized_name TEXT, "
            "email TEXT, phone TEXT, website TEXT, domain TEXT, source TEXT, status TEXT, "
            "tags TEXT, owner TEXT, do_not_contact INTEGER)"
        )
        conn.execute("INSERT INTO accounts VALUES ('a1', '1', 'other', 'investor', 'fund', "
                     "'Example Fund', 'wrong', '', '', '', '', '', '', 'not-json', '', 'yes')")
        conn.commit()
        conn.close()

        dry = validate_integrity.run(self.db, dry_run=True)
        self.assertEqual(dry["portfolio"]["repairs"][0]["values"]["category"], "investor_fund")
        validate_integrity.run(self.db, dry_run=False)
        row = fetch(self.db, "SELECT * FROM accounts WHERE id='a1'")[0]
        self.assertEqual(row["category"], "investor_fund")
        self.assertEqual(row["normalized_name"], "example fund")
        self.assertEqual(row["do_not_contact"], 1)
        self.assertEqual(row["tags"], '["not-json"]')
        self.assertEqual(validate_integrity.run(self.db, dry_run=True)["totals"]["repairs"], 0)

    def test_legacy_lead_stored_as_an_account_is_parked_in_other(self) -> None:
        conn = connect(self.db)
        for table, column in (("accounts", "name"), ("contacts", "full_name")):
            conn.execute(
                f"CREATE TABLE {table} (id TEXT PRIMARY KEY, legacy_id TEXT, category TEXT, "
                f"legacy_kind TEXT, legacy_contact_type TEXT, {column} TEXT, "
                "normalized_name TEXT, do_not_contact INTEGER, tags TEXT, account_id TEXT)"
            )
        conn.execute("INSERT INTO accounts VALUES ('a1','1','lead','lead','lead','Lead One',"
                     "'lead one',0,'[]','')")
        conn.execute("INSERT INTO contacts VALUES ('c1','2','lead','lead','lead','Lead Two',"
                     "'lead two',0,'[]','a1')")
        conn.execute("CREATE TABLE leads (id TEXT PRIMARY KEY, legacy_id TEXT, category TEXT, "
                     "legacy_kind TEXT, legacy_contact_type TEXT, title TEXT, normalized_name TEXT, "
                     "do_not_contact INTEGER, tags TEXT)")
        conn.commit()
        conn.close()
        validate_integrity.run(self.db, dry_run=False)
        self.assertEqual(fetch(self.db, "SELECT category FROM accounts")[0]["category"], "other")
        self.assertEqual(fetch(self.db, "SELECT category FROM contacts")[0]["category"], "other")

    def test_contact_without_account_is_reported_and_kept(self) -> None:
        conn = connect(self.db)
        conn.execute("CREATE TABLE accounts (id TEXT PRIMARY KEY, name TEXT)")
        conn.execute("CREATE TABLE contacts (id TEXT PRIMARY KEY, account_id TEXT, category TEXT, "
                     "legacy_kind TEXT, legacy_contact_type TEXT, full_name TEXT, "
                     "normalized_name TEXT, do_not_contact INTEGER, tags TEXT)")
        conn.execute("INSERT INTO contacts VALUES ('c1','missing','customer','customer','customer',"
                     "'Person One','person one',0,'[]')")
        conn.execute("CREATE TABLE leads (id TEXT PRIMARY KEY, category TEXT, title TEXT)")
        conn.commit()
        conn.close()
        report = validate_integrity.run(self.db, dry_run=False)
        self.assertEqual(report["portfolio"]["unrepairable"][0]["code"], "contact_without_account")
        self.assertEqual(fetch(self.db, "SELECT account_id FROM contacts")[0]["account_id"], "missing")

    def test_dry_run_never_writes(self) -> None:
        rows = [{"legacy_id": "1", "kind": "partner", "contact_type": "partner",
                 "name": "Example Partner", "org_name": "Example Partner"}]
        imp.run(rows, {"type": "test", "rows": 1}, self.db, dry_run=False)
        conn = connect(self.db)
        conn.execute("UPDATE accounts SET category='wrong', normalized_name='x', tags='bad'")
        conn.commit()
        conn.close()
        before = hashlib.sha256(self.db.read_bytes()).hexdigest()
        report = validate_integrity.run(self.db, dry_run=True)
        after = hashlib.sha256(self.db.read_bytes()).hexdigest()
        self.assertGreater(report["totals"]["repairs"], 0)
        self.assertEqual(before, after)

    def test_missing_target_is_an_error(self) -> None:
        missing = Path(self.tmp.name) / "absent.db"
        with self.assertRaises(FileNotFoundError):
            validate_integrity.run(missing)


class PipelineIntegrityTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "target.db"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_default_pipeline_and_deal_are_clean(self) -> None:
        new = stage_of("customer", "won")
        create_pipeline_db(
            self.db,
            pipelines=[("p1", "customer", "Customers", 1, "b1")],
            stages=default_stages(),
            deals=[("d1", "customer", new[0], new[3], new[7], 1, "b1")],
        )
        report = validate_integrity.run(self.db, dry_run=True)
        self.assertTrue(report["pipelines"]["present"])
        self.assertEqual(report["pipelines"]["rows"]["pipeline_stages"], 7)
        self.assertEqual(report["totals"]["violations"], 0)

    def test_order_keys_labels_probabilities_and_terminal_uniqueness(self) -> None:
        rows = default_stages()
        broken = [
            ("s1", "p1", "customer", "new", "new", "", 2, 150, 0, 0, "bad", "b1"),
            ("s2", "p1", "customer", "qualified", "qualified", "Qualified", 2, 25, 1, 1, "[]", "b1"),
            ("s3", "p1", "customer", "won", "won", "Won", 3, 100, 1, 0, "[]", "b1"),
        ]
        create_pipeline_db(self.db, pipelines=[("p1", "customer", "Customers", 1, "b1")],
                           stages=broken, deals=[])
        validate_integrity.run(self.db, dry_run=False)
        cleaned = fetch(self.db, "SELECT * FROM pipeline_stages ORDER BY stage_order")
        self.assertEqual([row["stage_order"] for row in cleaned], [1, 2, 3, 4])
        keys = [row["key"] for row in cleaned]
        self.assertEqual(len(keys), len(set(keys)))
        self.assertTrue(all(row["label"] for row in cleaned))
        self.assertTrue(all(0 <= row["probability"] <= 100 for row in cleaned))
        self.assertEqual(sum(1 for row in cleaned if row["is_won"]), 1)
        self.assertEqual(sum(1 for row in cleaned if row["is_lost"]), 1)
        self.assertGreater(len(rows), len(broken))
        self.assertEqual(validate_integrity.run(self.db, dry_run=True)["totals"]["repairs"], 0)

    def test_missing_terminal_stages_are_seeded_once(self) -> None:
        create_pipeline_db(
            self.db,
            pipelines=[("p1", "customer", "Customers", 1, "b1")],
            stages=default_stages()[:3],
            deals=[],
        )
        first = validate_integrity.run(self.db, dry_run=False)
        self.assertEqual(first["totals"]["unrepairable"], 0)
        self.assertEqual(
            [row["key"] for row in fetch(self.db, "SELECT key FROM pipeline_stages "
                                                  "WHERE is_won=1 OR is_lost=1")],
            ["won", "lost"],
        )
        second = validate_integrity.run(self.db, dry_run=True)
        self.assertEqual(second["totals"]["repairs"], 0)

    def test_empty_pipeline_is_seeded_with_its_category_phases(self) -> None:
        create_pipeline_db(
            self.db,
            pipelines=[("p1", "investor_fund", "Funds", 1, "b1")],
            stages=[],
            deals=[],
        )
        validate_integrity.run(self.db, dry_run=False)
        rows = fetch(self.db, "SELECT key, is_won, is_lost FROM pipeline_stages ORDER BY stage_order")
        self.assertEqual(len(rows), len(pipeline_integrity.DEFAULT_PIPELINES["investor_fund"]))
        self.assertEqual(rows[-2]["key"], "committed")
        self.assertEqual(rows[-2]["is_won"], 1)
        self.assertEqual(rows[-1]["key"], "passed")
        self.assertEqual(rows[-1]["is_lost"], 1)

    def test_deal_is_resolved_from_its_stage_id(self) -> None:
        won = stage_of("customer", "won")
        create_pipeline_db(
            self.db,
            pipelines=[("p1", "customer", "Customers", 1, "b1")],
            stages=default_stages(),
            deals=[("d1", "customer", won[0], "stale", 3, 0, "b1")],
        )
        validate_integrity.run(self.db, dry_run=False)
        row = fetch(self.db, "SELECT * FROM deals WHERE id='d1'")[0]
        self.assertEqual((row["stage_id"], row["stage"], row["probability"], row["won"]),
                         (won[0], "won", 100, 1))

    def test_unknown_deal_stage_falls_back_to_the_first_stage(self) -> None:
        create_pipeline_db(
            self.db,
            pipelines=[("p1", "customer", "Customers", 1, "b1")],
            stages=default_stages(),
            deals=[("d1", "customer", "gone", "gone", 5, 1, "b1")],
        )
        report = validate_integrity.run(self.db, dry_run=False)
        codes = report["pipelines"]["repairs"][0]["codes"]
        self.assertIn("unmapped_deal_stage", codes)
        row = fetch(self.db, "SELECT * FROM deals WHERE id='d1'")[0]
        self.assertEqual((row["stage_id"], row["stage"], row["probability"], row["won"]),
                         ("s-customer-lead", "lead", 10, 0))

    def test_unknown_deal_category_uses_the_global_stages(self) -> None:
        global_rows = [
            (f"g-{phase.key}", None, None, phase.key, phase.key, phase.label, index,
             phase.probability, int(phase.is_won), int(phase.is_lost), "[]", "b1")
            for index, phase in enumerate(pipeline_integrity.GLOBAL_STAGES, start=1)
        ]
        create_pipeline_db(
            self.db,
            pipelines=[("p1", "customer", "Customers", 1, "b1")],
            stages=global_rows,
            deals=[("d1", "unknown", "g-qualified", "qualified", 25, 0, "b1")],
        )
        report = validate_integrity.run(self.db, dry_run=True)
        self.assertEqual(report["totals"]["unrepairable"], 0)

    def test_target_without_pipeline_tables_skips_stage_checks(self) -> None:
        rows = [{"legacy_id": "1", "kind": "customer", "contact_type": "customer",
                 "name": "Example Customer", "org_name": "Example Customer"}]
        imp.run(rows, {"type": "test", "rows": 1}, self.db, dry_run=False)
        report = validate_integrity.run(self.db, dry_run=True)
        self.assertFalse(report["pipelines"]["present"])
        self.assertEqual(report["pipelines"]["violations"], [])

    def test_duplicate_default_pipeline_is_manual(self) -> None:
        create_pipeline_db(
            self.db,
            pipelines=[
                ("p1", "customer", "Customers", 1, "b1"),
                ("p2", "customer", "Customers 2", 1, "b1"),
            ],
            stages=default_stages(),
            deals=[],
        )
        report = validate_integrity.run(self.db, dry_run=True)
        codes = [issue["code"] for issue in report["pipelines"]["unrepairable"]]
        self.assertIn("duplicate_default_pipeline", codes)


class CliTest(unittest.TestCase):
    def test_dry_run_is_the_default_and_modes_are_exclusive(self) -> None:
        args = validate_integrity.parse_args(["--target", "x.db"])
        self.assertFalse(args.apply)
        self.assertFalse(args.dry_run)
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            validate_integrity.parse_args(["--dry-run", "--apply"])

    def test_clean_target_exits_zero(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            db = Path(folder) / "clean.db"
            rows = [{"legacy_id": "1", "kind": "partner", "contact_type": "partner",
                     "name": "Example Partner", "org_name": "Example Partner"}]
            imp.run(rows, {"type": "test", "rows": 1}, db, dry_run=False)
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(validate_integrity.main(["--target", str(db), "--json"]), 0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
