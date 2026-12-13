#!/usr/bin/env python3
"""Offline tests for the legacy XRM form-state importer (#3330).

Run with::

    python3 -m unittest scripts.tests.test_xrm_import_forms -v

Every test uses a temporary SQLite target and synthetic example.com data.
No network, PostgreSQL or production records are involved.
"""

from __future__ import annotations

import copy
import json
import sqlite3
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

from xrm import import_forms as imp  # noqa: E402

FIXTURE = SCRIPTS / "xrm" / "fixtures" / "sample_forms.jsonl"


def fixture_records() -> list[dict]:
    return imp.load_records(FIXTURE)


def submitted_record() -> dict:
    return {
        "kind": "form_run",
        "legacy_id": "legacy-run-0003",
        "url": "https://apply.example.com/programme",
        "status": "submitted",
        "submitted": True,
        "evidence": {"submitted_in": "browser"},
        "created_at": "2026-12-08T08:00:00Z",
    }


class FormStateImportTest(unittest.TestCase):
    def test_dry_run_writes_nothing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "xrm_forms.db"
            report = imp.run(fixture_records(), target, dry_run=True)
            self.assertTrue(report["dry_run"])
            self.assertFalse(target.exists())
            self.assertEqual(report["counts"]["xrm_form_fill_runs"]["insert"], 2)
            self.assertEqual(report["counts"]["xrm_prompts"]["insert"], 2)

    def test_apply_persists_runs_and_prompts(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "xrm_forms.db"
            report = imp.run(fixture_records(), target, dry_run=False)
            self.assertEqual(report["totals"]["insert"], 4)
            conn = sqlite3.connect(target)
            conn.row_factory = sqlite3.Row
            try:
                runs = {row["legacy_id"]: dict(row) for row in
                        conn.execute("SELECT * FROM xrm_form_fill_runs")}
                prompts = {(row["slug"], row["version"]): dict(row) for row in
                           conn.execute("SELECT * FROM xrm_prompts")}
            finally:
                conn.close()
            self.assertEqual(runs["legacy-run-0001"]["status"], "handoff")
            self.assertEqual(runs["legacy-run-0001"]["submitted"], 0)
            self.assertEqual(json.loads(runs["legacy-run-0001"]["field_map"])["submit_selector"], "#send")
            self.assertEqual(json.loads(runs["legacy-run-0002"]["missing_facts"]),
                             ["missing required fact: tax_id"])
            self.assertEqual(prompts[("form", 1)]["body"],
                             "Map the form labels to the canonical profile keys.")
            self.assertEqual(prompts[("system", 2)]["is_active"], 1)

    def test_second_run_is_idempotent(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "xrm_forms.db"
            records = fixture_records()
            imp.run(records, target, dry_run=False)
            report = imp.run(records, target, dry_run=False)
            self.assertEqual(report["totals"]["insert"], 0)
            self.assertEqual(report["totals"]["duplicate"], 0)
            self.assertEqual(report["totals"]["skip"], 4)

    def test_submission_history_is_never_reopened(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "xrm_forms.db"
            record = submitted_record()
            imp.run([record], target, dry_run=False)
            reopened = copy.deepcopy(record)
            reopened["status"] = "draft"
            reopened["submitted"] = False
            imp.run([reopened], target, dry_run=False)
            conn = sqlite3.connect(target)
            try:
                row = conn.execute(
                    "SELECT status, submitted FROM xrm_form_fill_runs WHERE legacy_id = ?",
                    ("legacy-run-0003",),
                ).fetchone()
            finally:
                conn.close()
            self.assertEqual(row, ("submitted", 1))

    def test_contradictory_submitted_status_keeps_the_run_reviewable(self) -> None:
        run, _ = imp.adapt_run({
            "legacy_id": "legacy-run-0004",
            "url": "https://apply.example.com/x",
            "status": "submitted",
            "submitted": False,
        })
        self.assertIsNotNone(run)
        self.assertEqual(run["status"], "handoff")
        self.assertEqual(run["submitted"], 0)

    def test_unknown_status_falls_back_to_blocked(self) -> None:
        run, _ = imp.adapt_run({
            "legacy_id": "legacy-run-0005",
            "url": "https://apply.example.com/y",
            "status": "mystery",
        })
        self.assertIsNotNone(run)
        self.assertEqual(run["status"], "blocked")

    def test_missing_url_is_skipped_with_a_warning(self) -> None:
        records = [{"kind": "form_run", "legacy_id": "legacy-run-0006"}]
        runs, prompts, warnings = imp.split_records(records)
        self.assertEqual(runs, [])
        self.assertEqual(prompts, [])
        self.assertTrue(any("legacy_id/url" in warning for warning in warnings))


if __name__ == "__main__":
    unittest.main()
