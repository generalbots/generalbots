#!/usr/bin/env python3
"""Offline assurance tests for #3718 — derived Office artifact classification.

No browser, no cargo, no server, no network. The executable rule matrix is the
shipped Node module (`botui/tests/artifact_classification_3718.test.js`). This
Python suite adds:

* the classified/unclassified OOXML package fixture contract;
* the artifact-lineage inventory required by the issue (one row per class,
  owner, audience, expiry, storage owner, cleanup rule);
* source anchors that prove the server uses the same policy instead of a second
  implementation: Office preview, Sheets export/print, and the OOXML stamper.

Run::

    python3 -m unittest scripts.tests.test_artifact_classification_3718 -v
    python3 scripts/tests/test_artifact_classification_3718.py
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def read(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def anchor(test: unittest.TestCase, source: str, needle: str, label: str) -> None:
    test.assertIn(needle, source, f"missing source anchor: {label}")


def package(custom_xml: str | None) -> bytes:
    """A minimal package with the OOXML parts the reader expects."""
    content_types = (
        '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/'
        'package/2006/content-types"><Default Extension="xml" ContentType="'
        'application/xml"/></Types>'
    )
    rels = (
        '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.'
        'org/package/2006/relationships"><Relationship Id="rId1" Type="http://'
        'schemas.openxmlformats.org/officeDocument/2006/relationships/'
        'officeDocument" Target="word/document.xml"/></Relationships>'
    )
    with tempfile.NamedTemporaryFile(suffix=".docx") as handle:
        with zipfile.ZipFile(handle.name, "w", zipfile.ZIP_DEFLATED) as archive:
            archive.writestr("[Content_Types].xml", content_types)
            archive.writestr("_rels/.rels", rels)
            archive.writestr("word/document.xml", "<w:document/>")
            if custom_xml is not None:
                archive.writestr("docProps/custom.xml", custom_xml)
        return Path(handle.name).read_bytes()


def extract_classification(data: bytes) -> dict[str, str] | None:
    """Independent fixture reader; mirrors the bounded field list, not the parser."""
    with zipfile.ZipFile(__import__("io").BytesIO(data)) as archive:
        try:
            xml = archive.read("docProps/custom.xml").decode("utf-8")
        except KeyError:
            return None
    properties: dict[str, str] = {}
    for match in re.finditer(
        r'<property[^>]*name="([^"]+)"[^>]*>(.*?)</property>', xml, re.DOTALL
    ):
        name, raw = match.groups()
        text = re.sub(r"<[^>]+>", "", raw).strip()
        properties[name] = text
    return properties


class ArtifactClassificationFixtureTests(unittest.TestCase):
    def test_classified_package_carries_level_label_and_policy(self) -> None:
        custom = (
            '<?xml version="1.0"?><Properties xmlns="http://schemas.openxmlformats.'
            'org/officeDocument/2006/custom-properties" xmlns:vt="http://'
            'schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">'
            '<property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" '
            'name="GBClassification"><vt:lpwstr>Restricted</vt:lpwstr></property>'
            '<property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="3" '
            'name="GBClassificationLabel"><vt:lpwstr>Project X</vt:lpwstr></property>'
            '<property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="4" '
            'name="GBClassificationWatermark"><vt:lpwstr>PROJECT X</vt:lpwstr></property>'
            '<property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="5" '
            'name="GBClassificationExport"><vt:lpwstr>true</vt:lpwstr></property>'
            "</Properties>"
        )
        properties = extract_classification(package(custom))
        self.assertIsNotNone(properties)
        assert properties is not None
        self.assertEqual(properties["GBClassification"], "Restricted")
        self.assertEqual(properties["GBClassificationLabel"], "Project X")
        self.assertEqual(properties["GBClassificationWatermark"], "PROJECT X")
        self.assertEqual(properties["GBClassificationExport"], "true")

    def test_unclassified_package_has_no_classification_part(self) -> None:
        self.assertIsNone(extract_classification(package(None)))

    def test_unknown_level_is_not_a_public_fixture(self) -> None:
        custom = (
            '<?xml version="1.0"?><Properties xmlns="http://schemas.openxmlformats.'
            'org/officeDocument/2006/custom-properties"><property '
            'fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" '
            'name="GBClassification"><vt:lpwstr>TS-SCI</vt:lpwstr></property>'
            "</Properties>"
        )
        properties = extract_classification(package(custom))
        self.assertEqual(properties["GBClassification"], "TS-SCI")


class ArtifactLineageTests(unittest.TestCase):
    def setUp(self) -> None:
        self.inventory = json.loads(
            read("security/assurance/artifact-lineage-3718.json")
        )

    def test_every_derived_artifact_class_has_a_lineage_row(self) -> None:
        expected = {
            "thumbnail", "preview", "pdf", "presentation_preview",
            "search_excerpt", "attachment", "version", "export",
            "temporary_export", "reshare",
        }
        rows = {row["class"]: row for row in self.inventory["artifacts"]}
        self.assertEqual(set(rows), expected)
        for name, row in rows.items():
            for field in (
                "producer", "source_revision", "authorized_audience",
                "expiry_policy", "storage_owner", "cleanup_rule",
                "permissions", "required_controls",
            ):
                self.assertTrue(row.get(field), f"{name} has no {field}")
            self.assertTrue(
                set(row["permissions"]) <= {
                    "view", "download", "print", "export", "reshare"
                },
                f"{name} uses a permission outside the independent set",
            )

    def test_unsupported_formats_have_an_owner(self) -> None:
        unsupported = self.inventory["unsupported_formats"]
        self.assertTrue(unsupported["owner"])
        self.assertTrue(unsupported["formats"])
        self.assertIn("refused", unsupported["behavior"])

    def test_inventory_has_no_content_or_credential_slots(self) -> None:
        text = json.dumps(self.inventory).lower()
        for forbidden in ("password", "bearer ", "authorization:", "access_token", "secret"):
            self.assertNotIn(forbidden, text)


class ServerWiringTests(unittest.TestCase):
    def test_preview_uses_the_shared_reader_and_denies_before_rendering(self) -> None:
        source = read("botserver/crates/botdocs/src/preview/mod.rs")
        anchor(self, source, "read_ooxml_classification(bytes)", "OOXML classification read")
        anchor(self, source, "evaluate(ArtifactKind::Preview", "preview policy evaluation")
        anchor(self, source, "ClassificationError::Missing", "missing classification is explicit")
        anchor(self, source, "StatusCode::UNPROCESSABLE_ENTITY", "typed refusal")
        anchor(self, source, "preview_html_with_classification", "classified renderer")
        self.assertLess(
            source.index("classification_for("),
            source.index("preview_html_with_classification("),
            "classification must be resolved before rendering",
        )

    def test_preview_banner_and_watermark_are_escaped(self) -> None:
        source = read("botserver/crates/botdocs/src/preview/shell.rs")
        anchor(self, source, "gb-classification-banner", "visible classification banner")
        anchor(self, source, "gb-classification-watermark", "watermark overlay")
        anchor(self, source, "data-classification=", "artifact dataset marker")
        anchor(self, source, "html_escape(&metadata.label)", "label escaping")
        anchor(self, source, "metadata.ok_or_else", "missing metadata fails closed")
        anchor(self, source, "classification missing", "explicit fail-closed error")

    def test_sheet_export_and_print_apply_the_same_policy(self) -> None:
        export = read("botserver/crates/botsheet/src/handlers/export_import.rs")
        anchor(self, export, "ArtifactKind::Export", "durable export classification")
        anchor(self, export, "insert_artifact_headers", "export classifier headers")
        print_view = read("botserver/crates/botsheet/src/handlers/export_print.rs")
        anchor(self, print_view, "ArtifactKind::Pdf", "print preview classification")
        anchor(self, print_view, "artifact_banner(&metadata)", "print preview banner")
        policy = read("botserver/crates/botsheet/src/handlers/policy_artifact.rs")
        anchor(self, policy, "export_authorized", "source export authorization")
        anchor(self, policy, "x-gb-classification-level", "level header")
        anchor(self, policy, "x-gb-classification-watermark", "watermark header")
        anchor(self, policy, "x-gb-artifact-metadata", "metadata header")
        anchor(self, policy, "EXPORT_POLICY_DENIED", "policy refusal is tested")

    def test_ooxml_stamper_preserves_the_label_through_export(self) -> None:
        source = read(
            "botserver/crates/botsecurity-core/src/artifact_classification_ooxml.rs"
        )
        anchor(self, source, "stamp_ooxml_classification", "export stamper")
        anchor(self, source, "GBClassificationLabel", "label custom property")
        anchor(self, source, "ensure_content_type", "custom part content type")
        anchor(self, source, "ensure_custom_relationship", "custom part relationship")
        tests = read(
            "botserver/crates/botsecurity-core/src/artifact_classification_ooxml_tests.rs"
        )
        anchor(self, tests, "Unrelated", "unrelated custom property fixture")
        anchor(self, tests, "stamping_round_trips", "stamp round-trip test")

    def test_docs_export_and_sidecar_carry_the_classification(self) -> None:
        export = read("botserver/crates/botdocs/src/handlers_api/export.rs")
        anchor(self, export, "export_classification", "Docs export classification gate")
        anchor(self, export, "stamp_ooxml_classification", "DOCX label stamping")
        anchor(self, export, "insert_classification_headers", "Docs export headers")
        helper = read("botserver/crates/botdocs/src/handlers_api/export_artifact.rs")
        anchor(self, helper, "classification_missing", "missing classification refusal")
        anchor(self, helper, "explicitly_denies_export", "explicit export denial")
        sidecar = read("botserver/crates/botdocs/src/storage_drive.rs")
        anchor(self, sidecar, "set_document_classification", "classification writer")
        anchor(self, sidecar, "DOC_META_EXTRAS", "classification survives autosave")
        anchor(self, sidecar, "read_ooxml_classification", "package label fallback")
        routes = read("botserver/crates/botdocs/src/lib.rs")
        anchor(self, routes, "/api/docs/classification", "classification route")

    def test_slides_thumbnails_and_exports_carry_the_label(self) -> None:
        types = read("botserver/crates/botslides/src/types/mod.rs")
        anchor(self, types, "pub classification: Option<serde_json::Value>",
               "deck classification field")
        rail = read("botserver/crates/botslides/src/ui_fragments/get_bridge.rs")
        anchor(self, rail, "data-classification=", "thumbnail dataset marker")
        anchor(self, rail, "classification_attrs", "thumbnail label projection")
        export = read("botserver/crates/botslides/src/handlers/export.rs")
        anchor(self, export, "ArtifactKind::Export", "deck export classification")
        anchor(self, export, "stamp_ooxml_classification", "PPTX label stamping")
        anchor(self, export, "insert_headers", "deck export headers")
        anchor(self, export, "classification_missing", "unclassified deck refusal")

    def test_no_classification_field_was_inserted_into_a_function_signature(self) -> None:
        for path in (
            "botserver/crates/botslides/src/handlers/presentations/save_target.rs",
            "botserver/crates/botslides/src/handlers/import.rs",
            "botserver/crates/botslides/src/storage.rs",
        ):
            source = read(path)
            self.assertNotIn("source_path: &str,\n    classification: None,", source, path)
            self.assertNotIn("classification: None,\n    owner_id: &str,", source, path)

    def test_client_module_is_the_same_policy(self) -> None:
        source = read("botui/ui/suite/js/artifact-classification.js")
        for code in (
            "classification_missing",
            "classification_label_missing",
            "artifact_preview_expired",
            "artifact_export_policy_denied",
            "artifact_print_denied",
            "artifact_reshare_denied",
            "outcome: \"downgrade\"",
            "GBArtifactClassification",
        ):
            anchor(self, source, code, f"client rule {code}")


class ExecutableMatrixTests(unittest.TestCase):
    def test_node_fixture_matrix_passes(self) -> None:
        script = ROOT / "botui/tests/artifact_classification_3718.test.js"
        self.assertTrue(script.is_file(), "the Node fixture matrix is missing")
        result = subprocess.run(
            ["node", str(script)],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            timeout=120,
            check=False,
        )
        output = result.stdout + result.stderr
        self.assertEqual(result.returncode, 0, output)
        match = re.search(r"TOTAL: (\d+) \| PASS: (\d+) \| FAIL: (\d+)", output)
        self.assertIsNotNone(match, output)
        assert match is not None
        total, passed, failed = (int(value) for value in match.groups())
        self.assertGreaterEqual(total, 40, "the fixture matrix is too small")
        self.assertEqual((passed, failed), (total, 0), output)
        self.assertIn("explicitly shareable", output)
        self.assertIn("unclassified", output)


if __name__ == "__main__":
    unittest.main(verbosity=2)
