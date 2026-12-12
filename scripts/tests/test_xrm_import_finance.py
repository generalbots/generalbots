#!/usr/bin/env python3
"""Pure-Python tests for the legacy XRM finance importer (#3323).

Run with::

    python3 -m unittest scripts.tests.test_xrm_import_finance -v

Every test uses a temporary SQLite target and the committed synthetic fixture.
No network, no database server and no production data are involved.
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

from xrm import import_finance as fin  # noqa: E402

FIXTURE = SCRIPTS / "xrm" / "fixtures" / "sample_finance.jsonl"


def fixture_rows() -> list[dict]:
    return [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines() if line.strip()]


def fetch(db: Path, query: str, params: tuple = ()) -> list[sqlite3.Row]:
    conn = sqlite3.connect(db)
    conn.row_factory = sqlite3.Row
    try:
        return conn.execute(query, params).fetchall()
    finally:
        conn.close()


def import_rows(rows: list[dict], db: Path, dry_run: bool = False, filters: dict | None = None) -> dict:
    return fin.run(rows, {"type": "test", "rows": len(rows)}, db, dry_run=dry_run, filters=filters)


class ParsingTests(unittest.TestCase):
    def test_date_formats_normalise_to_iso(self) -> None:
        cases = [
            ("2026-01-05", "2026-01-05"),
            ("2026/01/05", "2026-01-05"),
            ("06/01/2026", "2026-01-06"),
            ("06-01-2026", "2026-01-06"),
            ("31.12.2025", "2025-12-31"),
            ("20260105", "2026-01-05"),
            ("2026-01-05T10:30:00Z", "2026-01-05"),
            ("2026-01-05 10:30:00", "2026-01-05"),
        ]
        for raw, expected in cases:
            with self.subTest(raw=raw):
                self.assertEqual(fin.parse_date(raw), expected)
        for bad in ("", "not-a-date", "31/02/2026", "2026-13-01"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                fin.parse_date(bad)

    def test_amount_formats(self) -> None:
        cases = [
            ("1,234.56", 1234.56),
            ("1.234,56", 1234.56),
            ("1 234,56", 1234.56),
            ("$1,000.00", 1000.0),
            ("(42.50)", -42.50),
            ("-25.00", -25.0),
            ("12,50", 12.50),
            ("1,234", 1234.0),
            (1234.567, 1234.57),
            (0, 0.0),
        ]
        for raw, expected in cases:
            with self.subTest(raw=raw):
                self.assertEqual(fin.parse_amount(raw), expected)
        for bad in ("", "abc", float("nan"), float("inf"), True):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                fin.parse_amount(bad)

    def test_email_lists_are_parsed_deduplicated_and_lowercased(self) -> None:
        self.assertEqual(
            fin.parse_email_list(["Billing@Example.com", "billing@example.com", "ap@example.com"]),
            ["billing@example.com", "ap@example.com"],
        )
        self.assertEqual(
            fin.parse_email_list('["One@Example.com", "two@example.com"]'),
            ["one@example.com", "two@example.com"],
        )
        self.assertEqual(
            fin.parse_email_list("one@example.com; two@example.com,one@example.com"),
            ["one@example.com", "two@example.com"],
        )
        self.assertEqual(fin.parse_email_list(None), [])
        self.assertEqual(fin.parse_email_list(""), [])


class ImporterTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "xrm_finance.db"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_tables_have_only_the_documented_columns(self) -> None:
        import_rows(fixture_rows(), self.db)
        for table, expected in (
            ("customers", fin.CUSTOMER_COLUMNS),
            ("finance_ledger", fin.LEDGER_COLUMNS),
        ):
            columns = fetch(self.db, f"PRAGMA table_info({table})")
            self.assertEqual([row["name"] for row in columns], list(expected))
            self.assertEqual([row["name"] for row in columns if row["pk"]], ["legacy_id"])

    def test_fixture_counts_and_currency_totals(self) -> None:
        report = import_rows(fixture_rows(), self.db)

        self.assertEqual(report["source"]["rows"], 14)
        self.assertEqual(report["counts"]["customers"]["insert"], 4)
        self.assertEqual(report["counts"]["finance_ledger"]["insert"], 10)
        self.assertEqual(report["totals"]["insert"], 14)
        self.assertEqual(report["totals"]["duplicate"], 0)

        ledger_totals = report["ledger_totals"]
        self.assertEqual(ledger_totals["rows"], 10)
        self.assertEqual(
            ledger_totals["by_currency"],
            {
                "EUR": {"count": 3, "amount": 1409.96},
                "USD": {"count": 7, "amount": 2918.05},
            },
        )
        self.assertEqual(
            ledger_totals["by_period"],
            {
                "2026-01": {
                    "EUR": {"count": 1, "amount": 99.90},
                    "USD": {"count": 3, "amount": 1442.06},
                },
                "2026-02": {
                    "EUR": {"count": 2, "amount": 1310.06},
                    "USD": {"count": 2, "amount": 1500.00},
                },
                "2026-03": {"USD": {"count": 2, "amount": -24.01}},
            },
        )

        amounts = {row["legacy_id"]: row["amount"] for row in fetch(self.db, "SELECT legacy_id, amount FROM finance_ledger")}
        self.assertEqual(amounts["40000000-0000-4000-8000-000000000001"], 1234.56)
        self.assertEqual(amounts["40000000-0000-4000-8000-000000000004"], -42.50)
        self.assertEqual(amounts["40000000-0000-4000-8000-000000000008"], 1234.56)
        dates = {row["legacy_id"]: row["entry_date"] for row in fetch(self.db, "SELECT legacy_id, entry_date FROM finance_ledger")}
        self.assertEqual(dates["40000000-0000-4000-8000-000000000002"], "2026-01-06")
        self.assertEqual(dates["40000000-0000-4000-8000-000000000001"], "2026-01-05")

    def test_second_run_inserts_zero_and_duplicates_zero(self) -> None:
        rows = fixture_rows()
        first = import_rows(rows, self.db)
        second = import_rows(rows, self.db)

        self.assertEqual(first["totals"]["insert"], 14)
        self.assertEqual(second["totals"]["insert"], 0)
        self.assertEqual(second["totals"]["duplicate"], 0)
        self.assertEqual(second["totals"]["skip"], 14)
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM customers")), 4)
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM finance_ledger")), 10)

    def test_dry_run_writes_nothing(self) -> None:
        rows = fixture_rows()
        report = import_rows(rows, self.db, dry_run=True)
        self.assertTrue(report["dry_run"])
        self.assertEqual(report["totals"]["insert"], 14)
        self.assertFalse(self.db.exists(), "dry run must not create the target")

        import_rows(rows, self.db)
        before = hashlib.sha256(self.db.read_bytes()).hexdigest()
        extra = {
            "record_type": "ledger",
            "legacy_id": "40000000-0000-4000-8000-000000000099",
            "account": "checking",
            "entry_date": "2026-04-01",
            "description": "Example dry-run entry",
            "amount": "10.00",
            "currency": "USD",
            "category": "misc",
            "person": "Example Corp",
        }
        dry = import_rows(rows + [extra], self.db, dry_run=True)
        after = hashlib.sha256(self.db.read_bytes()).hexdigest()

        self.assertEqual(dry["counts"]["finance_ledger"]["insert"], 1)
        self.assertEqual(before, after)
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM finance_ledger")), 10)

    def test_customer_email_arrays_are_json(self) -> None:
        import_rows(fixture_rows(), self.db)
        customers = {row["name"]: row for row in fetch(self.db, "SELECT * FROM customers")}

        self.assertEqual(
            json.loads(customers["Example Corp"]["invoice_emails"]),
            ["billing@example.com", "accounts@example.com"],
        )
        self.assertEqual(json.loads(customers["Example Corp"]["cc_emails"]), ["finance@example.com"])
        self.assertEqual(
            json.loads(customers["Example Labs"]["invoice_emails"]),
            ["invoices@example.com", "ap@example.com"],
        )
        self.assertEqual(json.loads(customers["Example Labs"]["cc_emails"]), [])
        self.assertEqual(json.loads(customers["Example Retail"]["invoice_emails"]), ["billing@example.com"])
        self.assertEqual(
            json.loads(customers["Example Retail"]["cc_emails"]),
            ["audits@example.com", "cc@example.com"],
        )
        self.assertEqual(json.loads(customers["Example Media"]["invoice_emails"]), ["billing@example.com"])
        self.assertEqual(customers["Example Media"]["status"], "prospect")
        self.assertEqual(customers["Example Retail"]["mobile"], "")

    def test_customer_name_fallback_and_identity_conflict(self) -> None:
        import_rows(fixture_rows(), self.db)
        nameless = {
            "record_type": "customer",
            "name": "Example Corp",
            "invoice_emails": ["billing@example.com", "accounts@example.com"],
            "cc_emails": ["finance@example.com"],
            "mobile": "+1-555-0101",
            "status": "active",
        }
        report = import_rows([nameless], self.db)
        self.assertEqual(report["counts"]["customers"]["insert"], 0)
        self.assertEqual(report["counts"]["customers"]["skip"], 1)
        self.assertEqual(report["counts"]["customers"]["duplicate"], 0)
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM customers")), 4)

        conflict = dict(nameless, legacy_id="39999999-0000-4000-8000-000000000001", status="archived")
        report = import_rows([conflict], self.db)
        self.assertEqual(report["counts"]["customers"]["duplicate"], 1)
        self.assertEqual(report["totals"]["duplicate"], 1)
        self.assertEqual(report["warnings"][0]["code"], "customer_identity_conflict")
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM customers")), 4)

    def test_customer_name_fallback_adopts_real_legacy_id(self) -> None:
        nameless = {
            "record_type": "customer",
            "name": "Example Adoptee",
            "invoice_emails": ["billing@example.com"],
            "cc_emails": [],
            "mobile": "+1-555-0199",
            "status": "active",
        }
        real_id = "39999999-0000-4000-8000-000000000002"
        first = import_rows([nameless], self.db)
        adopted = import_rows([dict(nameless, legacy_id=real_id)], self.db)
        repeat = import_rows([dict(nameless, legacy_id=real_id)], self.db)

        self.assertEqual(first["counts"]["customers"]["insert"], 1)
        self.assertEqual(adopted["counts"]["customers"]["update"], 1)
        self.assertEqual(repeat["counts"]["customers"]["skip"], 1)
        self.assertEqual(fetch(self.db, "SELECT legacy_id FROM customers")[0]["legacy_id"], real_id)

    def test_ledger_is_idempotent_by_legacy_id(self) -> None:
        row = next(
            item for item in fixture_rows()
            if item["record_type"] == "ledger" and item["legacy_id"].endswith("0001")
        )
        first = import_rows([row], self.db)
        changed = dict(row, amount="2,000.00")
        second = import_rows([changed], self.db)
        third = import_rows([changed], self.db)

        self.assertEqual((first["counts"]["finance_ledger"]["insert"], second["counts"]["finance_ledger"]["update"]), (1, 1))
        self.assertEqual(third["counts"]["finance_ledger"]["skip"], 1)
        self.assertEqual(third["counts"]["finance_ledger"]["insert"], 0)
        rows = fetch(self.db, "SELECT amount FROM finance_ledger")
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["amount"], 2000.0)

    def test_ledger_without_id_gets_stable_derived_id(self) -> None:
        row = {
            "record_type": "ledger",
            "account": "checking",
            "entry_date": "2026-05-01",
            "description": "Example derived entry",
            "amount": "10.00",
            "currency": "USD",
            "category": "misc",
            "person": "Example Corp",
        }
        first = import_rows([row], self.db)
        second = import_rows([row], self.db)
        self.assertEqual(first["counts"]["finance_ledger"]["insert"], 1)
        self.assertEqual(second["counts"]["finance_ledger"]["insert"], 0)
        self.assertEqual(second["counts"]["finance_ledger"]["skip"], 1)
        stored = fetch(self.db, "SELECT legacy_id FROM finance_ledger")[0]["legacy_id"]
        self.assertTrue(stored.startswith(fin.LEDGER_ID_PREFIX))
        self.assertEqual(first["warnings"][0]["code"], "derived_legacy_id")

    def test_filters_apply_to_ledger_totals(self) -> None:
        rows = fixture_rows()
        eur = import_rows(rows, self.db, dry_run=True, filters={"currency": "EUR"})
        self.assertEqual(eur["ledger_totals"]["rows"], 3)
        self.assertEqual(eur["ledger_totals"]["by_currency"], {"EUR": {"count": 3, "amount": 1409.96}})
        self.assertEqual(eur["skipped_by_filter"], 7)
        self.assertEqual(eur["counts"]["finance_ledger"]["insert"], 3)

        february = import_rows(
            rows,
            self.db,
            dry_run=True,
            filters={"from_date": "2026-02-01", "to_date": "2026-02-28"},
        )
        self.assertEqual(february["ledger_totals"]["rows"], 4)
        self.assertEqual(february["ledger_totals"]["by_currency"]["USD"], {"count": 2, "amount": 1500.00})
        self.assertEqual(february["ledger_totals"]["by_currency"]["EUR"], {"count": 2, "amount": 1310.06})

        savings = import_rows(rows, self.db, dry_run=True, filters={"account": "SAVINGS"})
        self.assertEqual(savings["ledger_totals"]["rows"], 3)
        fees = import_rows(rows, self.db, dry_run=True, filters={"category": "fees"})
        self.assertEqual(fees["ledger_totals"]["by_currency"]["USD"], {"count": 3, "amount": -66.51})
        vendor = import_rows(rows, self.db, dry_run=True, filters={"person": "Example Vendor"})
        self.assertEqual(vendor["ledger_totals"]["by_currency"], {"EUR": {"count": 2, "amount": 175.40}})

    def test_cli_parse_filters_and_modes(self) -> None:
        args = fin.parse_args(["--source", "fixture.jsonl", "--from-date", "2026-02-01", "--currency", "eur"])
        filters = fin.parse_filters(args)
        self.assertEqual(filters["from_date"], "2026-02-01")
        self.assertEqual(filters["currency"], "EUR")
        self.assertTrue(fin.parse_args(["--dry-run"]).dry_run)
        self.assertTrue(fin.parse_args(["--apply"]).apply)
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            fin.parse_args(["--dry-run", "--apply"])

    def test_cli_apply_and_json_report(self) -> None:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = fin.main(["--source", str(FIXTURE), "--target", str(self.db), "--apply", "--json"])
        self.assertEqual(code, 0)
        report = json.loads(out.getvalue())
        self.assertFalse(report["dry_run"])
        self.assertTrue(self.db.exists())
        self.assertEqual(report["totals"]["insert"], 14)

    def test_fixture_contains_no_secrets_or_real_data(self) -> None:
        text = FIXTURE.read_text(encoding="utf-8")
        lowered = text.casefold()
        for marker in (
            "password", "passwd", "secret", "token", "api_key", "apikey",
            "private key", "authorization:", "bearer ",
        ):
            with self.subTest(marker=marker):
                self.assertNotIn(marker, lowered)
        self.assertNotRegex(text, r"\b(?:\d{1,3}\.){3}\d{1,3}\b")
        self.assertNotRegex(text, r"https?://")
        emails = set(re.findall(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+", text))
        self.assertTrue(emails)
        self.assertTrue(all(email.casefold().endswith("@example.com") for email in emails))
        names = {row.get("name") for row in fixture_rows() if row.get("name")}
        self.assertTrue(all(name.startswith("Example ") for name in names))


if __name__ == "__main__":
    unittest.main(verbosity=2)
