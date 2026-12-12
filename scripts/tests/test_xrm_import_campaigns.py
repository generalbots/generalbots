#!/usr/bin/env python3
"""Pure-Python tests for the legacy XRM campaign importer (#3319).

Run with::

    python3 -m unittest scripts.tests.test_xrm_import_campaigns -v

Every test uses a temporary SQLite target and the committed synthetic fixture.
No network, no PostgreSQL, no mail server and no production data are involved.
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

from xrm import import_campaigns as imp  # noqa: E402

FIXTURE = SCRIPTS / "xrm" / "fixtures" / "sample_campaigns.jsonl"


def read_records() -> list[dict]:
    return [json.loads(line) for line in FIXTURE.read_text(encoding="utf-8").splitlines() if line.strip()]


def fetch(db: Path, query: str, params: tuple = ()) -> list[sqlite3.Row]:
    conn = sqlite3.connect(db)
    conn.row_factory = sqlite3.Row
    try:
        return conn.execute(query, params).fetchall()
    finally:
        conn.close()


class CampaignImporterTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "xrm_target.db"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_fixture_reports_exact_counts(self) -> None:
        report = imp.run(read_records(), self.db, dry_run=False)

        self.assertEqual(report["source"], {"rows": 16, "campaigns": 10, "suppressions": 6})
        self.assertEqual(report["counts"]["campaigns"]["insert"], 10)
        self.assertEqual(report["counts"]["campaign_templates"]["insert"], 21)
        self.assertEqual(report["counts"]["campaign_targets"]["insert"], 30)
        self.assertEqual(report["counts"]["campaign_messages"]["insert"], 20)
        self.assertEqual(report["counts"]["campaign_suppressions"]["insert"], 6)
        self.assertEqual(report["totals"]["insert"], 87)
        self.assertEqual(
            report["entities"],
            {"campaigns": 10, "campaign_templates": 21, "campaign_targets": 30,
             "campaign_messages": 20, "campaign_suppressions": 6},
        )
        self.assertEqual(report["sends"], 0)
        self.assertTrue(report["approval_required"])

    def test_second_run_is_idempotent(self) -> None:
        records = read_records()
        first = imp.run(records, self.db, dry_run=False)
        second = imp.run(records, self.db, dry_run=False)

        self.assertEqual(first["totals"]["insert"], 87)
        self.assertEqual(second["totals"]["insert"], 0)
        self.assertEqual(second["totals"]["duplicate"], 0)
        self.assertEqual(second["totals"]["skip"], 87)
        self.assertEqual(first["entities"], second["entities"])
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM campaigns")), 10)

    def test_dry_run_writes_nothing(self) -> None:
        records = read_records()
        report = imp.run(records, self.db, dry_run=True)

        self.assertTrue(report["dry_run"])
        self.assertFalse(report["target"]["written"])
        self.assertEqual(report["totals"]["insert"], 87)
        self.assertFalse(self.db.exists())

        imp.run(records, self.db, dry_run=False)
        before = hashlib.sha256(self.db.read_bytes()).hexdigest()
        extra = dict(records[0])
        extra["legacy_id"] = "50000000-0000-4000-8000-000000000099"
        extra["name"] = "Example Dry Run Campaign"
        dry = imp.run(records + [extra], self.db, dry_run=True)
        after = hashlib.sha256(self.db.read_bytes()).hexdigest()

        self.assertEqual(dry["counts"]["campaigns"]["insert"], 1)
        self.assertEqual(before, after)
        self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM campaigns")), 10)

    def test_apply_then_second_run_creates_no_duplicates(self) -> None:
        imp.run(read_records(), self.db, dry_run=False)
        imp.run(read_records(), self.db, dry_run=False)
        rows = fetch(self.db, """
            SELECT c.legacy_id, count(t.contact_legacy_id) AS targets,
                   count(m.legacy_id) AS messages
            FROM campaigns c
            LEFT JOIN campaign_targets t ON t.campaign_legacy_id = c.legacy_id
            LEFT JOIN campaign_messages m ON m.campaign_legacy_id = c.legacy_id
            GROUP BY c.legacy_id
        """)
        self.assertEqual(len(rows), 10)
        for row in rows:
            # The join multiplies targets by messages; only uniqueness matters.
            self.assertEqual(len(fetch(self.db, "SELECT legacy_id FROM campaigns WHERE legacy_id = ?",
                                      (row["legacy_id"],))), 1)
        self.assertEqual(len(fetch(self.db, "SELECT * FROM campaign_targets")), 30)
        self.assertEqual(len(fetch(self.db, "SELECT * FROM campaign_messages")), 20)

    def test_no_resend_status_and_sent_at_are_preserved(self) -> None:
        records = read_records()
        imp.run(records, self.db, dry_run=False)
        original = fetch(
            self.db,
            "SELECT status, sent_at FROM campaign_messages WHERE legacy_id = ?",
            ("40000000-0000-4000-8000-000000000001",),
        )[0]
        original_target = fetch(self.db, """
            SELECT status, last_sent_at FROM campaign_targets
            WHERE campaign_legacy_id = ? AND contact_legacy_id = ?
        """, ("50000000-0000-4000-8000-000000000001",
              "30000000-0000-4000-8000-000000000001"))[0]
        self.assertEqual(original["status"], "sent")
        self.assertTrue(original["sent_at"])
        self.assertEqual(original_target["status"], "sent")

        changed = json.loads(json.dumps(records))
        campaign = changed[0]
        campaign["status"] = "draft"
        campaign["targets"][0]["status"] = "pending"
        campaign["targets"][0]["last_sent_at"] = ""
        campaign["messages"][0]["status"] = "draft"
        campaign["messages"][0]["sent_at"] = ""
        campaign["messages"][0]["body"] = "Edited body must not resend."
        report = imp.run(changed, self.db, dry_run=False)

        stored_campaign = fetch(self.db, "SELECT status FROM campaigns WHERE legacy_id = ?",
                                (campaign["legacy_id"],))[0]
        stored_target = fetch(self.db, """
            SELECT status, last_sent_at FROM campaign_targets
            WHERE campaign_legacy_id = ? AND contact_legacy_id = ?
        """, (campaign["legacy_id"], campaign["targets"][0]["contact_legacy_id"]))[0]
        stored_message = fetch(self.db, """
            SELECT status, sent_at, body FROM campaign_messages WHERE legacy_id = ?
        """, ("40000000-0000-4000-8000-000000000001",))[0]

        self.assertEqual(stored_campaign["status"], "sent")
        self.assertEqual(stored_target["status"], "sent")
        self.assertEqual(stored_target["last_sent_at"], original_target["last_sent_at"])
        self.assertEqual(stored_message["status"], "sent")
        self.assertEqual(stored_message["sent_at"], original["sent_at"])
        self.assertEqual(stored_message["body"], "Edited body must not resend.")
        self.assertEqual(report["counts"]["campaign_messages"]["update"], 1)
        self.assertEqual(report["sends"], 0)

    def test_suppression_is_imported_and_excluded_from_preview(self) -> None:
        report = imp.run(read_records(), self.db, dry_run=False)
        suppressions = fetch(self.db, "SELECT email FROM campaign_suppressions ORDER BY email")
        self.assertEqual(len(suppressions), 6)
        self.assertEqual(
            {row["email"] for row in suppressions},
            {"user.03@example.com", "user.09@example.com", "user.15@example.com",
             "user.21@example.com", "user.27@example.com", "lead.11@example.com"},
        )
        preview = report["recipient_preview"]
        self.assertEqual(preview["50000000-0000-4000-8000-000000000001"]["targets"], 3)
        self.assertEqual(preview["50000000-0000-4000-8000-000000000001"]["eligible"], 1)
        self.assertEqual(preview["50000000-0000-4000-8000-000000000001"]["suppressed"], 1)
        self.assertEqual(preview["50000000-0000-4000-8000-000000000001"]["already_sent"], 1)
        self.assertEqual(preview["50000000-0000-4000-8000-000000000002"]["do_not_contact"], 1)
        self.assertEqual(sum(item["targets"] for item in preview.values()), 30)
        self.assertEqual(sum(item["eligible"] for item in preview.values()), 10)

    def test_template_language_is_part_of_the_key(self) -> None:
        imp.run(read_records(), self.db, dry_run=False)
        rows = fetch(self.db, """
            SELECT language, subject FROM campaign_templates
            WHERE campaign_legacy_id = ? AND touch_no = 1 ORDER BY language
        """, ("50000000-0000-4000-8000-000000000001",))
        self.assertEqual([row["language"] for row in rows], ["en", "pt-br"])
        self.assertEqual(len(fetch(self.db, "SELECT * FROM campaign_templates WHERE campaign_legacy_id = ?",
                                  ("50000000-0000-4000-8000-000000000001",))), 3)
        self.assertEqual(imp.adapt_template({"language": "PT-BR"}, "c")["language"], "pt-br")
        self.assertEqual(imp.adapt_template({"lang": "en_US"}, "c")["language"], "en-us")

    def test_no_secret_or_forbidden_table_names(self) -> None:
        imp.run(read_records(), self.db, dry_run=False)
        tables = {
            row["name"] for row in fetch(self.db, "SELECT name FROM sqlite_master WHERE type='table'")
        }
        self.assertEqual(tables, set(imp.TABLE_ORDER))
        self.assertFalse(any(table.startswith("marketing_") for table in tables))
        self.assertNotIn("mailing_members", tables)

        fixture = FIXTURE.read_text(encoding="utf-8")
        for address in {line["email"] for line in read_records() if line["kind"] == "suppression"}:
            self.assertTrue(address.endswith("@example.com"), address)
        for raw in read_records():
            for target in raw.get("targets", []):
                self.assertTrue(target["email"].endswith("@example.com"))
        for marker in ("password", "api_key", "apikey", "smtp", "bearer"):
            self.assertNotIn(marker, fixture.casefold())
        source = Path(imp.__file__).read_text(encoding="utf-8").casefold()
        self.assertNotIn("smtplib", source)
        self.assertNotIn("marketing_", source)

    def test_cli_exposes_dry_run_apply_and_json(self) -> None:
        args = imp.parse_args(["--source", "fixture.jsonl", "--dry-run"])
        self.assertTrue(args.dry_run)
        self.assertFalse(args.apply)
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            imp.parse_args(["--dry-run", "--apply"])

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = imp.main(["--source", str(FIXTURE), "--target", str(self.db), "--json"])
        self.assertEqual(code, 0)
        report = json.loads(out.getvalue())
        self.assertTrue(report["dry_run"])
        self.assertEqual(report["totals"]["insert"], 87)
        self.assertFalse(self.db.exists())

        with contextlib.redirect_stdout(io.StringIO()):
            code = imp.main(["--source", str(FIXTURE), "--target", str(self.db), "--apply"])
        self.assertEqual(code, 0)
        self.assertTrue(self.db.exists())
        self.assertEqual(len(fetch(self.db, "SELECT * FROM campaigns")), 10)


if __name__ == "__main__":
    unittest.main(verbosity=2)
