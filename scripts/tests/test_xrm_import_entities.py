#!/usr/bin/env python3
"""Pure-Python tests for the legacy XRM entity importer (#3316).

Run with::

    python3 -m unittest scripts.tests.test_xrm_import_entities -v

or directly::

    python3 scripts/tests/test_xrm_import_entities.py

Every test uses a temporary SQLite target and the committed synthetic fixture.
No network, no PostgreSQL and no production data are involved.
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import json
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

from xrm import import_entities as imp  # noqa: E402
from xrm.categories import (  # noqa: E402
    CANONICAL_CATEGORIES,
    identity_key,
    map_category,
    normalize_name,
)

FIXTURE = SCRIPTS / "xrm" / "fixtures" / "sample_contacts.jsonl"


def legacy(**overrides: object) -> dict:
    row = {
        "legacy_id": "aaaaaaaa-0000-4000-8000-000000000001",
        "kind": "partner",
        "contact_type": "partner",
        "name": "Example Partner One",
        "org_name": "Example Partner One",
        "first_name": "",
        "last_name": "",
        "role": "",
        "email": "info.partner-one@example.com",
        "phone": "+1-555-0100",
        "website": "https://partner-one.example.com",
        "domain": "partner-one.example.com",
        "source": "legacy-xrm",
        "status": "active",
        "tags": ["seed", "tier1"],
        "owner": "owner-one",
        "do_not_contact": False,
    }
    row.update(overrides)
    return row


def import_rows(rows: list[dict], db: Path, dry_run: bool = False) -> dict:
    return imp.run(rows, {"type": "test", "rows": len(rows)}, db, dry_run=dry_run)


def fetch(db: Path, query: str, params: tuple = ()) -> list[sqlite3.Row]:
    conn = sqlite3.connect(db)
    conn.row_factory = sqlite3.Row
    try:
        return conn.execute(query, params).fetchall()
    finally:
        conn.close()


class CategoryMappingTests(unittest.TestCase):
    def test_canonical_taxonomy_is_complete(self) -> None:
        self.assertEqual(
            CANONICAL_CATEGORIES,
            (
                "investor_fund", "investor_angel", "accelerator", "partner",
                "customer", "media", "program", "platform", "lead", "vendor",
                "other",
            ),
        )

    def test_legacy_kind_and_contact_type_mapping(self) -> None:
        cases = [
            ("investor", "fund", "investor_fund"),
            ("investor", "Fund", "investor_fund"),
            ("investor", "venture capital", "investor_fund"),
            ("investor", "angel", "investor_angel"),
            ("investor", "business angel", "investor_angel"),
            ("accelerator", "", "accelerator"),
            ("incubator", "", "accelerator"),
            ("partner", "reseller", "partner"),
            ("client", "customer", "customer"),
            ("media", "press", "media"),
            ("program", "cohort", "program"),
            ("platform", "marketplace", "platform"),
            ("lead", "", "lead"),
            ("lead", "customer", "lead"),
            ("vendor", "supplier", "vendor"),
            ("other", "", "other"),
            ("", "", "other"),
            ("unknown-label", "unknown-label", "other"),
        ]
        for kind, contact_type, expected in cases:
            with self.subTest(kind=kind, contact_type=contact_type):
                self.assertEqual(map_category(kind, contact_type), expected)

    def test_normalized_name_and_identity_ignore_case_and_punctuation(self) -> None:
        self.assertEqual(normalize_name("  Example   Fund, One "), "example fund one")
        self.assertEqual(
            identity_key("Example Fund One", "investor_fund"),
            "example fund one|investor_fund",
        )


class ImporterTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "xrm_target.db"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_split_org_person_preserves_fields(self) -> None:
        row = legacy(
            first_name="User",
            last_name="One",
            role="Partner",
            email="user.one@example.com",
            do_not_contact=True,
            kind="investor",
            contact_type="fund",
        )
        report = import_rows([row], self.db)

        self.assertEqual(report["counts"]["accounts"]["insert"], 1)
        self.assertEqual(report["counts"]["contacts"]["insert"], 1)
        self.assertEqual(report["counts"]["leads"]["insert"], 0)

        account = fetch(self.db, "SELECT * FROM accounts")[0]
        contact = fetch(self.db, "SELECT * FROM contacts")[0]
        self.assertEqual(account["name"], "Example Partner One")
        self.assertEqual(account["category"], "investor_fund")
        self.assertEqual(account["legacy_kind"], "investor")
        self.assertEqual(account["legacy_contact_type"], "fund")
        self.assertEqual(account["source"], "legacy-xrm")
        self.assertEqual(account["status"], "active")
        self.assertEqual(json.loads(account["tags"]), ["seed", "tier1"])
        self.assertEqual(account["owner"], "owner-one")
        self.assertEqual(account["domain"], "partner-one.example.com")
        self.assertEqual(account["do_not_contact"], 1)
        self.assertEqual(account["email"], "")

        self.assertEqual(contact["full_name"], "User One")
        self.assertEqual(contact["first_name"], "User")
        self.assertEqual(contact["last_name"], "One")
        self.assertEqual(contact["role"], "Partner")
        self.assertEqual(contact["email"], "user.one@example.com")
        self.assertEqual(contact["account_id"], account["id"])
        self.assertEqual(contact["category"], "investor_fund")
        self.assertEqual(contact["legacy_kind"], "investor")
        self.assertEqual(contact["legacy_contact_type"], "fund")
        self.assertEqual(contact["domain"], "partner-one.example.com")
        self.assertEqual(contact["do_not_contact"], 1)

    def test_legacy_id_is_primary_key(self) -> None:
        import_rows([legacy()], self.db)
        changed = legacy(status="inactive", owner="owner-two")
        report = import_rows([changed], self.db)

        self.assertEqual(report["counts"]["accounts"]["insert"], 0)
        self.assertEqual(report["counts"]["accounts"]["update"], 1)
        self.assertEqual(report["counts"]["accounts"]["duplicate"], 0)
        rows = fetch(self.db, "SELECT status, owner FROM accounts")
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["status"], "inactive")
        self.assertEqual(rows[0]["owner"], "owner-two")

        repeat = import_rows([changed], self.db)
        self.assertEqual(repeat["counts"]["accounts"]["skip"], 1)
        self.assertEqual(repeat["counts"]["accounts"]["insert"], 0)

    def test_name_category_fallback_adopts_or_rejects_legacy_id(self) -> None:
        seeded = {
            "id": imp.target_id("accounts", "", "Example Partner One", "partner"),
            "legacy_id": None,
            "category": "partner",
            "legacy_kind": "partner",
            "legacy_contact_type": "partner",
            "name": "Example Partner One",
            "normalized_name": normalize_name("Example Partner One"),
            "email": "",
            "phone": "",
            "website": "",
            "domain": "",
            "source": "seed",
            "status": "seed",
            "tags": "[]",
            "owner": "",
            "do_not_contact": 0,
        }
        store = imp.Store(self.db, dry_run=False)
        self.assertEqual(store.upsert("accounts", seeded)[0], "insert")
        store.close()

        adopted = import_rows([legacy(legacy_id="legacy-x")], self.db)
        self.assertEqual(adopted["counts"]["accounts"]["insert"], 0)
        self.assertEqual(adopted["counts"]["accounts"]["update"], 1)
        self.assertEqual(len(fetch(self.db, "SELECT id FROM accounts")), 1)
        self.assertEqual(fetch(self.db, "SELECT legacy_id FROM accounts")[0]["legacy_id"], "legacy-x")

        conflict = import_rows([legacy(legacy_id="legacy-y", status="active")], self.db)
        self.assertEqual(conflict["counts"]["accounts"]["insert"], 0)
        self.assertEqual(conflict["counts"]["accounts"]["duplicate"], 1)
        self.assertEqual(conflict["totals"]["duplicate"], 1)
        self.assertEqual(fetch(self.db, "SELECT legacy_id FROM accounts")[0]["legacy_id"], "legacy-x")
        self.assertEqual(conflict["warnings"][0]["code"], "identity_conflict")

    def test_second_run_creates_zero_duplicates(self) -> None:
        rows = [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines() if line.strip()]
        first = import_rows(rows, self.db)
        second = import_rows(rows, self.db)

        self.assertEqual(first["totals"]["insert"], 145)
        self.assertEqual(second["totals"]["insert"], 0)
        self.assertEqual(second["totals"]["duplicate"], 0)
        self.assertEqual(second["totals"]["skip"], 145)
        self.assertEqual(first["entities"], second["entities"])
        self.assertEqual(
            second["entities"],
            {"accounts": 80, "contacts": 40, "leads": 25},
        )

    def test_dry_run_writes_nothing(self) -> None:
        rows = [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines() if line.strip()]
        report = import_rows(rows, self.db, dry_run=True)
        self.assertTrue(report["dry_run"])
        self.assertEqual(report["totals"]["insert"], 145)
        self.assertFalse(self.db.exists())

        import_rows(rows, self.db)
        before = hashlib.sha256(self.db.read_bytes()).hexdigest()
        extra = legacy(
            legacy_id="bbbbbbbb-0000-4000-8000-000000000099",
            kind="lead",
            contact_type="lead",
            name="Example Lead Dry Run",
            org_name="",
            email="dry.run@example.com",
        )
        dry = import_rows(rows + [extra], self.db, dry_run=True)
        after = hashlib.sha256(self.db.read_bytes()).hexdigest()

        self.assertEqual(dry["counts"]["leads"]["insert"], 1)
        self.assertEqual(before, after)
        self.assertEqual(len(fetch(self.db, "SELECT id FROM leads")), 25)

    def test_email_is_an_alias_never_an_identity_key(self) -> None:
        shared = "shared@example.com"
        rows = [
            legacy(
                legacy_id="cccccccc-0000-4000-8000-000000000001",
                kind="media",
                contact_type="press",
                name="Example Media One",
                org_name="Example Media One",
                email=shared,
            ),
            legacy(
                legacy_id="cccccccc-0000-4000-8000-000000000002",
                kind="media",
                contact_type="press",
                name="Example Media Two",
                org_name="Example Media Two",
                email=shared,
            ),
        ]
        report = import_rows(rows, self.db)

        self.assertEqual(report["counts"]["accounts"]["insert"], 2)
        self.assertEqual(report["counts"]["accounts"]["duplicate"], 0)
        accounts = fetch(self.db, "SELECT id, email FROM accounts")
        self.assertEqual(len(accounts), 2)
        self.assertEqual({account["email"] for account in accounts}, {shared})
        self.assertEqual(
            [warning["code"] for warning in report["warnings"]],
            ["email_alias_collision"],
        )
        tables = {row["name"] for row in fetch(self.db, "SELECT name FROM sqlite_master WHERE type='table'")}
        self.assertEqual(tables, {"accounts", "contacts", "leads"})
        self.assertFalse(any("email" in table for table in tables))

    def test_fixture_reports_exact_counts(self) -> None:
        rows = [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines() if line.strip()]
        report = import_rows(rows, self.db)

        self.assertEqual(report["source"]["rows"], 105)
        self.assertEqual(report["counts"]["accounts"]["insert"], 80)
        self.assertEqual(report["counts"]["contacts"]["insert"], 40)
        self.assertEqual(report["counts"]["leads"]["insert"], 25)
        self.assertEqual(
            report["counts"]["accounts"]["insert"] + report["counts"]["contacts"]["insert"],
            120,
        )
        self.assertEqual(report["totals"]["insert"], 145)

    def test_do_not_contact_is_preserved_for_leads(self) -> None:
        lead = legacy(
            legacy_id="dddddddd-0000-4000-8000-000000000001",
            kind="lead",
            contact_type="lead",
            name="Example Lead DNC",
            org_name="",
            email="dnc@example.com",
            domain="example.com",
            do_not_contact=True,
        )
        import_rows([lead], self.db)
        stored = fetch(self.db, "SELECT do_not_contact, status, legacy_kind, domain FROM leads")[0]
        self.assertEqual(stored["do_not_contact"], 1)
        self.assertEqual(stored["status"], "active")
        self.assertEqual(stored["legacy_kind"], "lead")
        self.assertEqual(stored["domain"], "example.com")

    def test_cli_exposes_explicit_dry_run_flag(self) -> None:
        args = imp.parse_args(["--source", "fixture.jsonl", "--dry-run"])
        self.assertTrue(args.dry_run)
        self.assertFalse(args.apply)
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            imp.parse_args(["--dry-run", "--apply"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
