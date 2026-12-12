#!/usr/bin/env python3
"""Pure-Python tests for the legacy XRM people/jobs importer (#3322).

Run with::

    python3 -m unittest scripts.tests.test_xrm_import_people -v

Every test uses a temporary SQLite target and the committed synthetic fixture.
No network, no PostgreSQL, no production data and no private-value logging.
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

from xrm import import_people as imp  # noqa: E402

FIXTURE = SCRIPTS / "xrm" / "fixtures" / "sample_people.jsonl"


def fixture_rows() -> list[dict]:
    return [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines() if line.strip()]


def person(**overrides: object) -> dict:
    row = {
        "legacy_id": "50000000-0000-4000-8000-000000000001",
        "full_name": "User One",
        "display_name": "User One",
        "mobile": "+1-555-0401",
        "email": "user.one@example.com",
        "status": "active",
        "location": "Example City",
        "employer": "Example Corp",
        "role": "Engineer",
        "seniority": "mid",
        "linkedin": "https://www.linkedin.com/in/example-user-one",
        "source": "legacy-xrm",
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


class ImporterTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "xrm_people.db"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_second_run_is_idempotent(self) -> None:
        rows = fixture_rows()
        first = import_rows(rows, self.db)
        second = import_rows(rows, self.db)

        self.assertGreater(first["totals"]["insert"], 0)
        self.assertEqual(second["totals"]["insert"], 0)
        self.assertEqual(second["totals"]["update"], 0)
        self.assertEqual(second["totals"]["duplicate"], 0)
        self.assertEqual(second["totals"]["skip"], first["totals"]["insert"])
        self.assertEqual(first["entities"], second["entities"])
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM people")), first["entities"]["people"])
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM jobs")), first["entities"]["jobs"])

    def test_second_run_creates_zero_duplicates(self) -> None:
        rows = fixture_rows()
        import_rows(rows, self.db)
        second = import_rows(rows, self.db)
        self.assertEqual(second["counts"]["people"]["duplicate"], 0)
        self.assertEqual(second["counts"]["people_private"]["duplicate"], 0)
        self.assertEqual(second["counts"]["jobs"]["duplicate"], 0)

    def test_dry_run_writes_nothing(self) -> None:
        rows = fixture_rows()
        report = import_rows(rows, self.db, dry_run=True)
        self.assertTrue(report["dry_run"])
        self.assertGreater(report["totals"]["insert"], 0)
        self.assertFalse(self.db.exists())

        import_rows(rows, self.db)
        before = hashlib.sha256(self.db.read_bytes()).hexdigest()
        extra = person(
            legacy_id="50000000-0000-4000-8000-000000000099",
            full_name="User Dry Run",
            employer="Example Dry Run",
            email="dry.run@example.com",
        )
        dry = import_rows(rows + [extra], self.db, dry_run=True)
        after = hashlib.sha256(self.db.read_bytes()).hexdigest()

        self.assertEqual(dry["counts"]["people"]["insert"], 1)
        self.assertEqual(before, after)
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM people")), report["entities"]["people"])

    def test_private_fields_persist_only_in_restricted_table(self) -> None:
        rows = [
            person(
                cpf="TEST-CPF-1001",
                bank="Example Bank",
                agency="0001",
                account="TEST-ACCOUNT-1001",
                account_type="checking",
                pix="user.one@example.com",
                birth_date="1990-01-01",
                address="1 Example Street",
            )
        ]
        report = import_rows(rows, self.db)
        self.assertEqual(report["counts"]["people_private"]["insert"], 1)

        stored = fetch(self.db, "SELECT * FROM people_private")[0]
        self.assertEqual(stored["person_legacy_id"], rows[0]["legacy_id"])
        self.assertEqual(stored["cpf"], "TEST-CPF-1001")
        self.assertEqual(stored["bank"], "Example Bank")
        self.assertEqual(stored["agency"], "0001")
        self.assertEqual(stored["account"], "TEST-ACCOUNT-1001")
        self.assertEqual(stored["account_type"], "checking")
        self.assertEqual(stored["pix"], "user.one@example.com")
        self.assertEqual(stored["birth_date"], "1990-01-01")
        self.assertEqual(stored["address"], "1 Example Street")

        public_columns = {row["name"] for row in fetch(self.db, "PRAGMA table_info(people)")}
        self.assertEqual(public_columns, set(imp.PEOPLE_COLUMNS))
        self.assertFalse(public_columns & set(imp.PRIVATE_FIELDS))

        fixture = import_rows(fixture_rows(), Path(self.tmp.name) / "fixture.db")
        self.assertEqual(fixture["counts"]["people_private"]["insert"], 3)

    def test_jobs_import_with_json_skills(self) -> None:
        report = import_rows(fixture_rows(), self.db)
        self.assertEqual(report["counts"]["jobs"]["insert"], 4)

        jobs = fetch(self.db, "SELECT * FROM jobs ORDER BY legacy_id")
        first = jobs[0]
        self.assertEqual(first["legacy_id"], "40000000-0000-4000-8000-000000000001")
        self.assertEqual(first["title"], "Platform Engineer")
        self.assertEqual(first["description"], "Build the example platform.")
        self.assertEqual(json.loads(first["skills"]), ["python", "sql"])
        self.assertEqual(first["wage"], "5000.00")
        self.assertEqual(first["company"], "Example Corp")
        self.assertEqual(first["status"], "open")
        self.assertEqual(jobs[-1]["status"], "draft")

        again = import_rows(fixture_rows(), self.db)
        self.assertEqual(again["counts"]["jobs"]["insert"], 0)
        self.assertEqual(again["counts"]["jobs"]["update"], 0)

    def test_report_and_cli_never_print_private_values(self) -> None:
        secret = person(
            legacy_id="50000000-0000-4000-8000-000000000077",
            cpf="SECRET-CPF-9001",
            account="SECRET-ACCOUNT-9001",
            pix="SECRET-PIX-9001",
        )
        report = import_rows([secret], self.db, dry_run=True)
        rendered = json.dumps(report, ensure_ascii=True)
        for value in ("SECRET-CPF-9001", "SECRET-ACCOUNT-9001", "SECRET-PIX-9001"):
            self.assertNotIn(value, rendered)

        source = Path(self.tmp.name) / "secret_source.jsonl"
        source.write_text(json.dumps(secret) + "\n", encoding="utf-8")
        target = Path(self.tmp.name) / "secret_target.db"
        output = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            code = imp.main(["--source", str(source), "--target", str(target), "--apply"])
        self.assertEqual(code, 0)
        self.assertTrue(target.exists())
        for value in ("SECRET-CPF-9001", "SECRET-ACCOUNT-9001", "SECRET-PIX-9001"):
            self.assertNotIn(value, output.getvalue())

    def test_fallback_name_employer_identity_and_legacy_id_adoption(self) -> None:
        fallback = person(legacy_id="", full_name="User Four", employer="Example Labs")
        report = import_rows([fallback], self.db)
        self.assertEqual(report["counts"]["people"]["insert"], 1)
        stored = fetch(self.db, "SELECT legacy_id FROM people")[0]
        self.assertTrue(stored["legacy_id"].startswith(imp.DERIVED_PERSON))

        repeat = import_rows([fallback], self.db)
        self.assertEqual(repeat["counts"]["people"]["insert"], 0)
        self.assertEqual(repeat["counts"]["people"]["duplicate"], 0)
        self.assertEqual(repeat["counts"]["people"]["skip"], 1)

        adopted = person(
            legacy_id="50000000-0000-4000-8000-000000000044",
            full_name="User Four",
            employer="Example Labs",
        )
        report = import_rows([adopted], self.db)
        self.assertEqual(report["counts"]["people"]["update"], 1)
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM people")), 1)
        self.assertEqual(
            fetch(self.db, "SELECT legacy_id FROM people")[0]["legacy_id"],
            adopted["legacy_id"],
        )

        conflict = person(
            legacy_id="50000000-0000-4000-8000-000000000055",
            full_name="User Four",
            employer="Example Labs",
        )
        report = import_rows([conflict], self.db)
        self.assertEqual(report["counts"]["people"]["duplicate"], 1)
        self.assertEqual(report["warnings"][0]["code"], "identity_conflict")

    def test_cli_flags_and_json_dry_run(self) -> None:
        args = imp.parse_args(["--source", "fixture.jsonl", "--dry-run"])
        self.assertTrue(args.dry_run)
        self.assertFalse(args.apply)
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            imp.parse_args(["--dry-run", "--apply"])

        target = Path(self.tmp.name) / "json_dry_run.db"
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            code = imp.main(["--source", str(FIXTURE), "--target", str(target), "--json"])
        self.assertEqual(code, 0)
        report = json.loads(output.getvalue())
        self.assertTrue(report["dry_run"])
        self.assertFalse(target.exists())
        self.assertFalse(report["target"]["written"])

    def test_fixture_contains_only_synthetic_data(self) -> None:
        for row in fixture_rows():
            self.assertTrue(row["email"].endswith("@example.com"))
            self.assertIn("example", row["employer"].casefold())
            for job in row.get("jobs", []):
                self.assertIn("example", job["company"].casefold())


if __name__ == "__main__":
    unittest.main(verbosity=2)
