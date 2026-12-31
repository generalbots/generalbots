#!/usr/bin/env python3
"""Cargo-free offline preservation check for complex XLSX-CLOSE-01 (#4245/#4792).

Validates the pinned complex XLSX fixture, its no-edit and deterministic edited
controls, the offline result report, matrix reconciliation and #4169 log without
cargo or LibreOffice. Proves package structure/precision preservation (shared
formulas, two PivotTables on one cache, chart sheet, combo chart, validation,
conditional formatting, print titles/panes) and that the only edit is the
declared Transactions!B7 +1 delta plus dependent cached values.

Run: python3 scripts/tests/issue_4792_xlsx_close_preservation_offline.py
"""

from __future__ import annotations

import copy
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from xlsx_close_preservation_support import (
    CASE_ID,
    EDITED_OUTPUT_PATH,
    EDITED_PATH,
    EDITED_SHA,
    EXPECTED_EDIT_REPLACEMENTS,
    ISSUE_LOG_PATH,
    MANIFEST_PATH,
    MATRIX_PATH,
    NO_EDIT_PATH,
    RESULT_PATH,
    SOURCE_PATH,
    SOURCE_SHA,
    UNMODIFIED_PATH,
    read_json,
    rewrite_zip,
    sha256_bytes,
    validate_edited_control,
    validate_package,
    validate_report_honesty,
    zip_parts,
)


class XlsxClosePreservationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.manifest = read_json(MANIFEST_PATH)
        cls.matrix = read_json(MATRIX_PATH)
        cls.report = read_json(RESULT_PATH)
        cls.issue_log = read_json(ISSUE_LOG_PATH)
        cls.case = next(item for item in cls.manifest["cases"] if item["id"] == CASE_ID)
        cls.matrix_case = next(item for item in cls.matrix["cases"] if item["id"] == CASE_ID)
        cls.source = SOURCE_PATH.read_bytes()
        cls.no_edit = NO_EDIT_PATH.read_bytes()
        cls.edited = EDITED_PATH.read_bytes()
        cls.source_parts = zip_parts(cls.source)[1]
        cls.edited_parts = zip_parts(cls.edited)[1]

    def test_pinned_fixture_and_control_hashes_match_every_artifact(self):
        self.assertEqual(sha256_bytes(self.source), SOURCE_SHA)
        self.assertEqual(len(self.source), 36199)
        self.assertEqual(sha256_bytes(self.no_edit), SOURCE_SHA)
        self.assertEqual(self.no_edit, self.source)
        self.assertEqual(UNMODIFIED_PATH.read_bytes(), self.source)
        self.assertEqual(sha256_bytes(self.edited), EDITED_SHA)
        self.assertEqual(len(self.edited), 36199)
        self.assertEqual(EDITED_OUTPUT_PATH.read_bytes(), self.edited)

    def test_source_and_edited_package_structure_and_complex_features(self):
        validate_package(self.source)
        validate_package(self.edited, expected_b7="121")

    def test_no_edit_control_is_byte_identical(self):
        self.assertEqual(self.no_edit, self.source)
        self.assertEqual(UNMODIFIED_PATH.read_bytes(), self.source)
        self.assertEqual(self.report["unmodified"]["semantic_compare"]["expected_delta_count"], 0)
        self.assertEqual(self.report["unmodified"]["semantic_compare"]["minimal_diff"]["observed"], [])

    def test_edited_control_changes_only_declared_delta_and_dependents(self):
        validate_edited_control(self.source_parts, self.edited_parts)
        changed = sorted(name for name in self.source_parts if self.source_parts[name] != self.edited_parts[name])
        self.assertEqual(changed, sorted(EXPECTED_EDIT_REPLACEMENTS))

    def test_edited_control_tampering_is_rejected(self):
        tampered = rewrite_zip(
            self.edited,
            lambda parts: parts.__setitem__(
                "xl/worksheets/sheet1.xml",
                parts["xl/worksheets/sheet1.xml"].replace(b'<c r="B8"><v>130</v></c>', b'<c r="B8"><v>131</v></c>'),
            ),
        )
        with self.assertRaises(AssertionError):
            validate_edited_control(self.source_parts, zip_parts(tampered)[1])

        tampered = rewrite_zip(
            self.edited,
            lambda parts: parts.__setitem__(
                "xl/charts/chart1.xml",
                parts["xl/charts/chart1.xml"].replace(b"<c:v>360</c:v>", b"<c:v>361</c:v>", 1),
            ),
        )
        with self.assertRaises(AssertionError):
            validate_edited_control(self.source_parts, zip_parts(tampered)[1])

        tampered = rewrite_zip(
            self.edited,
            lambda parts: parts.__setitem__(
                "xl/worksheets/sheet1.xml",
                parts["xl/worksheets/sheet1.xml"].replace(b"ROUND(B2*4,0)", b"ROUND(B2+4,0)", 1),
            ),
        )
        with self.assertRaises(AssertionError):
            validate_edited_control(self.source_parts, zip_parts(tampered)[1])

        tampered = rewrite_zip(self.edited, lambda parts: parts.pop("xl/pivotTables/pivotTable2.xml", None))
        with self.assertRaises(AssertionError):
            validate_edited_control(self.source_parts, zip_parts(tampered)[1])

    def test_package_structure_tampering_is_rejected(self):
        tampered = rewrite_zip(self.source, lambda parts: parts.pop("xl/charts/chart1.xml", None))
        with self.assertRaises(AssertionError):
            validate_package(tampered)

        def add_external(parts):
            rels = parts["xl/charts/_rels/chart1.xml.rels"].decode("utf-8")
            rels = rels.replace(
                "</Relationships>",
                '<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/x" TargetMode="External"/></Relationships>',
            )
            parts["xl/charts/_rels/chart1.xml.rels"] = rels.encode("utf-8")

        tampered = rewrite_zip(self.source, add_external)
        with self.assertRaises(AssertionError):
            validate_package(tampered)

    def test_results_report_and_matrix_are_honest(self):
        validate_report_honesty(self.report, self.manifest, self.matrix, self.issue_log, self.case, self.matrix_case)

        report = copy.deepcopy(self.report)
        report["edited"]["native_reopen"]["status"] = "verified"
        with self.assertRaises(AssertionError):
            validate_report_honesty(report, self.manifest, self.matrix, self.issue_log, self.case, self.matrix_case)

        report = copy.deepcopy(self.report)
        report["unmodified"]["stage_status"]["open_verified"] = "verified"
        with self.assertRaises(AssertionError):
            validate_report_honesty(report, self.manifest, self.matrix, self.issue_log, self.case, self.matrix_case)

        report = copy.deepcopy(self.report)
        report["offline_checks"]["product_open_edit_save"] = "pass"
        with self.assertRaises(AssertionError):
            validate_report_honesty(report, self.manifest, self.matrix, self.issue_log, self.case, self.matrix_case)

        matrix = copy.deepcopy(self.matrix)
        failure = next(item for item in matrix["known_failures"] if item["id"] == "LIFECYCLE-XLSX-OPEN-REFUSED-NESTED-ARCHIVE")
        failure["reconciliation"]["product_reverified"] = True
        with self.assertRaises(AssertionError):
            validate_report_honesty(self.report, self.manifest, matrix, self.issue_log, self.case, self.matrix_case)

        matrix = copy.deepcopy(self.matrix)
        matrix_case = next(item for item in matrix["cases"] if item["id"] == CASE_ID)
        matrix_case["stages"]["native_desktop_reopen"] = "PASS"
        with self.assertRaises(AssertionError):
            validate_report_honesty(self.report, self.manifest, matrix, self.issue_log, self.case, matrix_case)


if __name__ == "__main__":
    unittest.main(verbosity=2)
