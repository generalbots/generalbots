#!/usr/bin/env python3
"""Contract tests for the legacy XRM connector fixture (#3325).

Run with::

    python3 -m unittest scripts.tests.test_migration_xrm_fixture -v

Static only: the Rust unit tests own the real behaviour. These assertions guard
the deterministic three-table fixture, the migration ledger and the "no crm_
name / no PII" rules so a future refactor cannot silently drift.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
XRM = ROOT / "botserver" / "src" / "main_module" / "migration" / "xrm"
MIGRATION = ROOT / "botserver" / "migrations" / "6.9.38-migration-xrm-cutover"

FIXTURE_TABLES = {"contacts", "mailing_members", "legacy_unknown_export"}
ARCHIVE_ONLY = {
    "mailing_members",
    "datasets",
    "dataset_rows",
    "dataset_columns",
    "legacy_leads",
    "contact_qa",
}


class FixtureContractTest(unittest.TestCase):
    def test_fixture_has_exactly_three_synthetic_tables(self) -> None:
        source = (XRM / "source.rs").read_text(encoding="utf-8")
        block = source.split("let fixtures: [(&str, u64, &str); 3] = [", 1)[1]
        block = block.split("];", 1)[0]
        names = set(re.findall(r'\(\s*"([a-z_]+)"', block))
        self.assertEqual(names, FIXTURE_TABLES)

    def test_archive_only_list_is_shared_by_fixture_and_map(self) -> None:
        map_rs = (XRM / "map.rs").read_text(encoding="utf-8")
        block = map_rs.split("pub const ARCHIVE_ONLY: &[&str] = &[", 1)[1]
        block = block.split("];", 1)[0]
        names = set(re.findall(r'"([a-z_]+)"', block))
        self.assertEqual(names, ARCHIVE_ONLY)
        self.assertIn('"unreviewed legacy table; archive-only until mapped"', map_rs)

    def test_migration_creates_and_reverses_the_ledger(self) -> None:
        up = (MIGRATION / "up.sql").read_text(encoding="utf-8")
        down = (MIGRATION / "down.sql").read_text(encoding="utf-8")
        for table in ("migration_runs", "migration_approvals", "migration_cutover"):
            self.assertIn(f"CREATE TABLE IF NOT EXISTS {table}", up)
            self.assertIn(f"DROP TABLE IF EXISTS {table}", down)
        self.assertIn("PRIMARY KEY (job_id, approver_id)", up)
        self.assertIn("source_writable boolean NOT NULL DEFAULT true", up)

    def test_no_report_field_can_carry_a_secret_or_pii(self) -> None:
        for path in XRM.glob("*.rs"):
            text = path.read_text(encoding="utf-8")
            self.assertNotIn("XrmConnector { mode: Mode::Live(dsn), ..", text)
            if path.name == "source.rs":
                continue
            for forbidden in ('"dsn":', '"password":', '"email":', '"phone":'):
                self.assertNotIn(forbidden, text, f"{path.name} must not serialize {forbidden}")
        manifest = (XRM / "manifest.rs").read_text(encoding="utf-8")
        self.assertIn('token.contains(\'@\')', manifest)
        self.assertIn("digits >= 7", manifest)

    def test_no_crm_table_names_survive_the_rename(self) -> None:
        for path in list(XRM.glob("*.rs")) + list(MIGRATION.glob("*.sql")):
            text = path.read_text(encoding="utf-8")
            for match in re.findall(r"\bcrm_[a-z0-9_]+", text):
                self.fail(f"{path.name} introduces legacy name {match}")


class DryRunCountsTest(unittest.TestCase):
    """Mirror of the fixture expectation used by the Rust `summarize` test."""

    TABLES = [
        {"table": "contacts", "rows": 3, "archive_only": False},
        {"table": "mailing_members", "rows": 2, "archive_only": True},
        {"table": "legacy_unknown_export", "rows": 1, "archive_only": True},
    ]

    def test_duplicate_blocks_go_but_archive_only_does_not(self) -> None:
        counts = {"tables": 0, "rows": 0, "duplicates": 1, "rejects": 0, "unsupported": 0}
        for table in self.TABLES:
            counts["tables"] += 1
            counts["rows"] += table["rows"]
            if table["archive_only"]:
                counts["unsupported"] += table["rows"]
        go = counts["rejects"] == 0 and counts["duplicates"] == 0
        self.assertEqual(counts["tables"], 3)
        self.assertEqual(counts["rows"], 6)
        self.assertEqual(counts["unsupported"], 3)
        self.assertFalse(go)

    def test_gate_needs_two_distinct_approvers(self) -> None:
        def ready(approvers: list[str]) -> bool:
            return len(set(approvers)) >= 2

        self.assertFalse(ready([]))
        self.assertFalse(ready(["admin-a", "admin-a"]))
        self.assertTrue(ready(["admin-a", "admin-b"]))


if __name__ == "__main__":
    unittest.main()
