#!/usr/bin/env python3
"""Offline tests for the recovered-content check (#3737).

Run with::

    python3 -m unittest scripts.tests.test_check_recovered_content -v

The tests mutate the same synthetic checkpoint the script's ``--self-test``
uses. No server, database, Drive object or Mail transport is touched.
"""

from __future__ import annotations

import copy
import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import check_recovered_content as checker  # noqa: E402


def mutated(mutator) -> dict:
    record = copy.deepcopy(checker.sample_manifest())
    mutator(record)
    return checker.evaluate(record)


class CleanCheckpointTests(unittest.TestCase):
    def test_clean_checkpoint_passes_every_kind_and_both_attachments(self) -> None:
        result = checker.evaluate(checker.sample_manifest())
        self.assertTrue(result["passed"], result["findings"])
        self.assertEqual(result["counts"]["items"], 5)
        self.assertEqual(result["counts"]["attachments"], 2)
        self.assertEqual(
            result["counts"]["kinds"],
            ["docs", "mail", "project", "sheet", "slides"],
        )
        self.assertTrue(all(item["passed"] for item in result["items"]))

    def test_report_is_pass_and_never_prints_none(self) -> None:
        report = checker.render_report(checker.evaluate(checker.sample_manifest()))
        self.assertIn("**PASS**", report)
        self.assertNotIn("None", report)
        self.assertIn("Every required classification", report)

    def test_failure_report_keeps_every_finding_visible(self) -> None:
        result = mutated(
            lambda record: record["items"][0]["restored"].pop("classification")
        )
        report = checker.render_report(result)
        self.assertIn("**FAIL**", report)
        self.assertIn("classification is missing", report)
        self.assertIn("no default is inferred", report)


class MissingMetadataTests(unittest.TestCase):
    def assert_finding(self, mutator, needle: str) -> None:
        result = mutated(mutator)
        self.assertFalse(result["passed"])
        self.assertTrue(
            any(needle in finding for finding in result["findings"]),
            result["findings"],
        )

    def test_missing_restored_classification_fails_honestly(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["restored"].pop("classification"),
            "classification is missing",
        )

    def test_missing_checkpoint_classification_also_fails(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["checkpoint"].pop("classification"),
            "checkpoint `",
        )

    def test_missing_checkpoint_field_fails_on_every_surface(self) -> None:
        def remove_from_all(record: dict) -> None:
            for surface in ("checkpoint", "restored", "export"):
                record["items"][0][surface]["source"].pop("model_id")

        self.assert_finding(remove_from_all, "source.model_id is missing")

    def test_missing_attachment_hash_fails_even_when_both_copies_omit_it(self) -> None:
        def remove_hash(record: dict) -> None:
            for surface in ("checkpoint", "restored", "export"):
                record["items"][4][surface]["metadata"]["attachments"][0].pop(
                    "download_sha256"
                )

        self.assert_finding(remove_hash, "download_sha256 is missing")

    def test_missing_docs_table_manifest_fails(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["restored"]["metadata"].pop("tables"),
            "metadata.tables is missing",
        )

    def test_missing_export_fidelity_fails(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["export"].pop("fidelity"),
            "fidelity is missing",
        )

    def test_missing_kind_fails_a_complete_checkpoint(self) -> None:
        self.assert_finding(
            lambda record: record.__setitem__(
                "items", [item for item in record["items"] if item["kind"] != "project"]
            ),
            "required kind `project` is missing",
        )

    def test_empty_checkpoint_fails(self) -> None:
        self.assert_finding(
            lambda record: record.__setitem__("items", []),
            "items must be a non-empty list",
        )

    def test_unknown_schema_fails(self) -> None:
        self.assert_finding(
            lambda record: record.__setitem__("schema", "other"),
            "schema is",
        )


class IntegrityAndSemanticTests(unittest.TestCase):
    def assert_finding(self, mutator, needle: str) -> None:
        result = mutated(mutator)
        self.assertFalse(result["passed"])
        self.assertTrue(
            any(needle in finding for finding in result["findings"]),
            result["findings"],
        )

    def test_restored_checksum_change_fails(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["restored"]["integrity"].__setitem__(
                "sha256", checker._digest("tampered")
            ),
            "integrity.sha256 differs",
        )

    def test_older_restored_revision_is_explicitly_stale(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["restored"].__setitem__("revision", 6),
            "stale content",
        )

    def test_explorer_file_identity_must_survive(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["restored"]["location"].__setitem__(
                "file_id", "other-file"
            ),
            "location.file_id differs",
        )

    def test_docs_rendered_status_must_agree_with_original_status(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["restored"]["metadata"].__setitem__(
                "rendered_status", "degraded"
            ),
            "disagrees with original-file status",
        )

    def test_docs_paragraph_change_fails(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["restored"]["metadata"][
                "paragraphs"
            ].__setitem__(0, checker._digest("other")),
            "metadata.paragraphs[0] differs",
        )

    def test_sheet_two_tabs_formula_value_and_import_identity_are_required(self) -> None:
        cases = (
            (
                lambda record: record["items"][1]["restored"]["metadata"].__setitem__(
                    "tabs", ["Summary"]
                ),
                "metadata.tabs has 1",
            ),
            (
                lambda record: record["items"][1]["restored"]["metadata"].__setitem__(
                    "cross_sheet_formula", "=0"
                ),
                "metadata.cross_sheet_formula differs",
            ),
            (
                lambda record: record["items"][1]["restored"]["metadata"].__setitem__(
                    "calculated_value", 0
                ),
                "metadata.calculated_value differs",
            ),
            (
                lambda record: record["items"][1]["restored"]["metadata"][
                    "import_identity"
                ].__setitem__("source_sha256", checker._digest("other")),
                "metadata.import_identity.source_sha256 differs",
            ),
        )
        for mutator, needle in cases:
            with self.subTest(needle=needle):
                self.assert_finding(mutator, needle)

    def test_slides_title_notes_media_and_package_association_survive(self) -> None:
        cases = (
            (
                lambda record: record["items"][2]["restored"]["metadata"].__setitem__(
                    "title", "Other"
                ),
                "metadata.title differs",
            ),
            (
                lambda record: record["items"][2]["restored"]["metadata"][
                    "notes"
                ].__setitem__(0, checker._digest("other")),
                "metadata.notes[0] differs",
            ),
            (
                lambda record: record["items"][2]["restored"]["metadata"][
                    "media"
                ].pop(),
                "metadata.media has 0",
            ),
            (
                lambda record: record["items"][2]["restored"]["metadata"][
                    "package_association"
                ].__setitem__("package_sha256", checker._digest("other")),
                "metadata.package_association.package_sha256 differs",
            ),
        )
        for mutator, needle in cases:
            with self.subTest(needle=needle):
                self.assert_finding(mutator, needle)

    def test_project_keeps_task_ids_hierarchy_progress_dependencies_and_assignments(self) -> None:
        cases = (
            (
                lambda record: record["items"][3]["restored"]["metadata"]["tasks"][1].__setitem__(
                    "task_id", "other"
                ),
                "metadata.tasks[1].task_id differs",
            ),
            (
                lambda record: record["items"][3]["restored"]["metadata"]["tasks"][1].__setitem__(
                    "parent_id", None
                ),
                "metadata.tasks[1].parent_id differs",
            ),
            (
                lambda record: record["items"][3]["restored"]["metadata"]["tasks"][1].__setitem__(
                    "percent_complete", 0
                ),
                "metadata.tasks[1].percent_complete differs",
            ),
            (
                lambda record: record["items"][3]["restored"]["metadata"]["tasks"][1][
                    "dependencies"
                ].pop(),
                "metadata.tasks[1].dependencies has 0",
            ),
            (
                lambda record: record["items"][3]["restored"]["metadata"]["tasks"][1][
                    "assignments"
                ].pop(),
                "metadata.tasks[1].assignments has 0",
            ),
        )
        for mutator, needle in cases:
            with self.subTest(needle=needle):
                self.assert_finding(mutator, needle)

    def test_mail_checks_each_attachment_hash_independently(self) -> None:
        for index in (0, 1):
            with self.subTest(index=index):
                self.assert_finding(
                    lambda record, index=index: record["items"][4]["restored"][
                        "metadata"
                    ]["attachments"][index].__setitem__(
                        "sha256", checker._digest(f"other-{index}")
                    ),
                    f"metadata.attachments[{index}].sha256 differs",
                )

    def test_mail_records_both_original_and_download_hashes(self) -> None:
        attachments = checker.sample_manifest()["items"][4]["checkpoint"][
            "metadata"
        ]["attachments"]
        self.assertEqual(len(attachments), 2)
        for attachment in attachments:
            self.assertTrue(checker._sha(attachment["sha256"]))
            self.assertTrue(checker._sha(attachment["download_sha256"]))

    def test_mail_must_not_send_during_restore(self) -> None:
        self.assert_finding(
            lambda record: record["items"][4]["restored"]["metadata"].__setitem__(
                "sent", True
            ),
            "was sent during restore",
        )

    def test_export_must_be_labeled_preserved(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["export"].__setitem__(
                "fidelity", "degraded"
            ),
            "not `preserved`",
        )


class LeakAndDowngradeTests(unittest.TestCase):
    def assert_finding(self, mutator, needle: str) -> None:
        result = mutated(mutator)
        self.assertFalse(result["passed"])
        self.assertTrue(
            any(needle in finding for finding in result["findings"]),
            result["findings"],
        )

    def test_restored_classification_downgrade_is_a_leak(self) -> None:
        self.assert_finding(
            lambda record: record["items"][0]["restored"].__setitem__(
                "classification", "public"
            ),
            "classification downgraded",
        )

    def test_export_classification_downgrade_is_a_leak(self) -> None:
        self.assert_finding(
            lambda record: record["items"][2]["export"].__setitem__(
                "classification", "internal"
            ),
            "classification downgraded",
        )

    def test_classification_upgrade_is_still_not_exact_preservation(self) -> None:
        self.assert_finding(
            lambda record: record["items"][1]["restored"].__setitem__(
                "classification", "restricted"
            ),
            "exact preservation is required",
        )

    def test_attachment_classification_downgrade_is_a_leak(self) -> None:
        self.assert_finding(
            lambda record: record["items"][4]["restored"]["metadata"][
                "attachments"
            ][0].__setitem__("classification", "public"),
            "attachment `attachment-1` classification downgraded",
        )

    def test_unexpected_attachment_is_a_possible_scope_leak(self) -> None:
        def add_attachment(record: dict) -> None:
            record["items"][4]["restored"]["metadata"]["attachments"].append(
                {
                    "id": "attachment-3",
                    "filename": "extra",
                    "mime": "text/plain",
                    "size": 1,
                    "sha256": checker._digest("extra"),
                    "download_sha256": checker._digest("extra"),
                    "classification": "restricted",
                }
            )

        self.assert_finding(add_attachment, "unexpected attachment")

    def test_restore_from_another_checkpoint_is_rejected(self) -> None:
        self.assert_finding(
            lambda record: record["restore"].__setitem__(
                "source_checkpoint_id", "other-checkpoint"
            ),
            "stale or mixed checkpoint",
        )

    def test_delivery_enabled_is_rejected(self) -> None:
        self.assert_finding(
            lambda record: record["restore"].__setitem__("delivery_disabled", False),
            "delivery_disabled must be true",
        )

    def test_duplicate_item_id_is_rejected(self) -> None:
        self.assert_finding(
            lambda record: record["items"][1].__setitem__(
                "id", record["items"][0]["id"]
            ),
            "is duplicated",
        )


class CommandLineTests(unittest.TestCase):
    def test_self_test_mode_passes(self) -> None:
        stdout, stderr = io.StringIO(), io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            code = checker.main(["--self-test"])
        self.assertEqual(code, 0, stderr.getvalue())
        self.assertIn("self-test: PASS", stdout.getvalue())

    def test_cli_passes_and_writes_both_reports(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = root / "record.json"
            report = root / "report.md"
            result = root / "result.json"
            manifest.write_text(
                json.dumps(checker.sample_manifest()), encoding="utf-8"
            )
            stdout = io.StringIO()
            with redirect_stdout(stdout):
                code = checker.main(
                    [
                        "--manifest",
                        str(manifest),
                        "--report",
                        str(report),
                        "--json",
                        str(result),
                    ]
                )
            self.assertEqual(code, 0, stdout.getvalue())
            self.assertIn("recovered content: PASS", stdout.getvalue())
            self.assertIn("**PASS**", report.read_text(encoding="utf-8"))
            payload = json.loads(result.read_text(encoding="utf-8"))
            self.assertTrue(payload["passed"])
            self.assertEqual(payload["counts"]["items"], 5)

    def test_cli_fails_closed_on_a_changed_hash(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = root / "record.json"
            record = copy.deepcopy(checker.sample_manifest())
            record["items"][0]["restored"]["integrity"]["sha256"] = checker._digest(
                "tampered"
            )
            manifest.write_text(json.dumps(record), encoding="utf-8")
            stdout, stderr = io.StringIO(), io.StringIO()
            with redirect_stdout(stdout), redirect_stderr(stderr):
                code = checker.main(["--manifest", str(manifest)])
            self.assertEqual(code, 1)
            self.assertIn("recovered content: FAIL", stdout.getvalue())
            self.assertIn("integrity.sha256 differs", stderr.getvalue())

    def test_cli_rejects_unreadable_or_invalid_input(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            missing = root / "missing.json"
            broken = root / "broken.json"
            broken.write_text("{not json", encoding="utf-8")
            for path in (missing, broken):
                with self.subTest(path=path.name):
                    stderr = io.StringIO()
                    with redirect_stderr(stderr):
                        code = checker.main(["--manifest", str(path)])
                    self.assertEqual(code, 2)
                    self.assertIn("error:", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
