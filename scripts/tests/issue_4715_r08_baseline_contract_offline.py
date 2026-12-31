#!/usr/bin/env python3
"""Offline regression for the R08 baseline approval contract (#4715).

Exercises the deterministic validator against the real inert fixtures and
mutated/missing manifests, reference PNGs and false/partial native-browser
approval claims. No cargo, browser, network or production API is used.

Run: python3 scripts/tests/issue_4715_r08_baseline_contract_offline.py
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = (
    ROOT
    / "botserver/crates/botooxml/scripts/validate_r08_baseline_manifest.py"
)
MANIFEST = (
    ROOT
    / "botserver/crates/botooxml/tests/fixtures/4715/approved_inert_references.txt"
)
TMP_BASE = Path.home() / ".cache" / "vibe" / "tmp"


def load_validator():
    scripts_dir = str(SCRIPT.parent)
    if scripts_dir not in sys.path:
        sys.path.insert(0, scripts_dir)
    spec = importlib.util.spec_from_file_location(
        "validate_r08_baseline_manifest", SCRIPT
    )
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load validator {SCRIPT}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


VALIDATOR = load_validator()


def write_real_reference_tree(root: Path, mutate_path: str | None = None) -> None:
    for _, _, rel, _ in VALIDATOR.EXPECTED_REFERENCES:
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / rel, target)
    for rel in (
        "botsampledocs/project/PROJECT-XML-01.xml",
        "botserver/crates/botooxml/tests/fixtures/4715/project_gantt_render_oracle.json",
        "botserver/crates/botooxml/tests/fixtures/4715/project_gantt_damaged.png",
    ):
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / rel, target)
    if mutate_path is not None:
        target = root / mutate_path
        data = target.read_bytes()
        target.write_bytes(data[:-1] + bytes([data[-1] ^ 0x01]))


def write_manifest(directory: Path, transform=None) -> Path:
    text = MANIFEST.read_text(encoding="utf-8")
    if transform is not None:
        text = transform(text)
    path = directory / "approved_inert_references.txt"
    path.write_text(text, encoding="utf-8")
    return path


def claim_verified(text: str) -> str:
    updated = text.replace(
        "app=project status=approved-inert-render-baseline",
        "app=project status=approved-render-baseline",
        1,
    )
    updated = updated.replace(
        "native_browser=unverified-no-approved-capture",
        "native_browser=verified",
        1,
    )
    if updated == text:
        raise AssertionError("manifest did not contain expected status lines")
    return updated


def write_png(path: Path, payload: bytes) -> str:
    data = b"\x89PNG\r\n\x1a\n" + payload
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return hashlib.sha256(data).hexdigest()


def capture_entry(root: Path, app: str, kind: str) -> dict:
    label = f"{app}-{kind}"
    reference = f"captures/{label}-reference.png"
    candidate = f"captures/{label}-candidate.png"
    reference_hash = write_png(root / reference, f"{label}-ref".encode())
    candidate_hash = write_png(root / candidate, f"{label}-candidate".encode())
    return {
        "app": app,
        "case": f"{app.upper()}-CASE-01",
        "kind": kind,
        "renderer": "synthetic native/browser test renderer",
        "build": "build-1.0.0-test",
        "fonts": [
            {
                "family": "Test Sans",
                "file": "TestSans-Regular.ttf",
                "sha256": hashlib.sha256(b"TestSans-Regular.ttf").hexdigest(),
            }
        ],
        "locale": "en-US",
        "timezone": "UTC",
        "scale": 1.0,
        "viewport": {"width_css_px": 1280.0, "height_css_px": 720.0},
        "tolerance": {
            "geometry_delta_css_px": 0.5,
            "allowed_antialias_delta": 2,
            "max_changed_region_fraction": 0.01,
        },
        "changed_regions": [
            {
                "bbox": [0, 0, 1, 1],
                "changed_pixels": 1,
                "above_tolerance": 1,
                "fraction": 0.0001,
                "max_delta": 12,
            }
        ],
        "reference_png": {"path": reference, "sha256": reference_hash},
        "candidate_png": {"path": candidate, "sha256": candidate_hash},
    }


def capture_manifest(entries: list[dict]) -> dict:
    return {
        "schema_version": 1,
        "status": "approved",
        "approval": {
            "issue": 4715,
            "approved_by": "synthetic-test-reviewer",
            "approved_at": "2026-12-30",
        },
        "captures": entries,
    }


class R08BaselineContractTests(unittest.TestCase):
    def setUp(self) -> None:
        TMP_BASE.mkdir(parents=True, exist_ok=True)
        self._tmp = tempfile.TemporaryDirectory(prefix="gb4715_", dir=str(TMP_BASE))
        self.tmp = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def expect_fail(self, manifest: Path, root: Path, fragment: str) -> None:
        with self.assertRaises(VALIDATOR.ValidationError) as ctx:
            VALIDATOR.validate(manifest, root)
        self.assertIn(fragment, str(ctx.exception))

    def test_real_fixture_is_valid_and_honestly_unverified(self) -> None:
        result = VALIDATOR.validate(MANIFEST, ROOT)
        self.assertEqual(result["references_verified"], 7)
        self.assertEqual(result["project_status"], "approved-inert-render-baseline")
        self.assertEqual(result["native_browser"], "unverified-no-approved-capture")
        self.assertIsNone(result["capture_manifest"])
        self.assertEqual(len(result["reference_paths"]), 7)
        self.assertIn(
            "botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png",
            result["reference_paths"],
        )

    def test_project_oracle_metadata_is_inert_and_consistent(self) -> None:
        metadata = json.loads(
            (
                ROOT
                / "botserver/crates/botooxml/tests/fixtures/4715/project_gantt_render_oracle.json"
            ).read_text(encoding="utf-8")
        )
        self.assertEqual(metadata["status"], "inert-project-gantt-fixture-oracle")
        self.assertFalse(metadata["native_office_evidence"])
        self.assertFalse(metadata["native_microsoft_project_evidence"])
        self.assertFalse(metadata["product_preview_evidence"])
        self.assertEqual(metadata["reference_png"]["path"], VALIDATOR.PROJECT_REFERENCE_RELATIVE)
        self.assertTrue(
            metadata["damaged_comparison"]["changed_regions"],
            "damaged comparison records a changed region",
        )
        self.assertEqual(metadata["positive_comparison"]["changed_pixels"], 0)
        self.assertGreater(metadata["damaged_comparison"]["changed_pixels"], 0)
        self.assertGreater(metadata["damaged_comparison"]["above_tolerance"], 0)
        self.assertGreater(
            metadata["damaged_comparison"]["max_delta"],
            metadata["tolerance"]["allowed_antialias_delta"],
        )

    def test_project_reference_and_oracle_tampering_are_rejected(self) -> None:
        write_real_reference_tree(self.tmp)
        manifest = write_manifest(self.tmp)
        self.assertEqual(VALIDATOR.validate(manifest, self.tmp)["references_verified"], 7)

        oracle_path = (
            self.tmp
            / "botserver/crates/botooxml/tests/fixtures/4715/project_gantt_render_oracle.json"
        )
        original_oracle = oracle_path.read_text(encoding="utf-8")
        mutated_oracle = json.loads(original_oracle)
        mutated_oracle["native_microsoft_project_evidence"] = True
        oracle_path.write_text(json.dumps(mutated_oracle, indent=2) + "\n", encoding="utf-8")
        with self.assertRaises(VALIDATOR.ValidationError) as ctx:
            VALIDATOR.validate(manifest, self.tmp)
        self.assertIn("native_microsoft_project_evidence=false", str(ctx.exception))
        oracle_path.write_text(original_oracle, encoding="utf-8")

        empty_regions = json.loads(original_oracle)
        empty_regions["damaged_comparison"]["changed_regions"] = []
        oracle_path.write_text(json.dumps(empty_regions, indent=2) + "\n", encoding="utf-8")
        with self.assertRaises(VALIDATOR.ValidationError) as ctx:
            VALIDATOR.validate(manifest, self.tmp)
        self.assertIn("must record a changed region", str(ctx.exception))
        oracle_path.write_text(original_oracle, encoding="utf-8")

        damaged_png = (
            self.tmp
            / "botserver/crates/botooxml/tests/fixtures/4715/project_gantt_damaged.png"
        )
        data = damaged_png.read_bytes()
        damaged_png.write_bytes(data[:-1] + bytes([data[-1] ^ 0x01]))
        with self.assertRaises(VALIDATOR.ValidationError) as ctx:
            VALIDATOR.validate(manifest, self.tmp)
        self.assertIn("digest mismatch", str(ctx.exception))
        damaged_png.write_bytes(data)

        stale = write_manifest(
            self.tmp,
            lambda text: text.replace(
                "app=project status=approved-inert-render-baseline",
                "app=project status=none-approved-render-baseline",
                1,
            ),
        )
        with self.assertRaises(VALIDATOR.ValidationError) as ctx:
            VALIDATOR.validate(stale, self.tmp)
        self.assertIn("none-approved-render-baseline is stale", str(ctx.exception))

    def test_cli_reports_ok_and_fails_on_mutated_manifest(self) -> None:
        ok = subprocess.run(
            [sys.executable, str(SCRIPT)],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(ok.returncode, 0, ok.stderr)
        self.assertIn("r08-baseline: OK", ok.stdout)
        self.assertIn("references: 7/7", ok.stdout)
        self.assertIn("approved-inert-render-baseline", ok.stdout)
        self.assertIn("unverified-no-approved-capture", ok.stdout)

        mutated = write_manifest(
            self.tmp,
            lambda text: text.replace(
                "0712ad21efbf40223dd76dac7fc24e697056c5046c8ce33dddb19983fd8732dc",
                "1712ad21efbf40223dd76dac7fc24e697056c5046c8ce33dddb19983fd8732dc",
                1,
            ),
        )
        failed = subprocess.run(
            [sys.executable, str(SCRIPT), "--manifest", str(mutated), "--root", str(ROOT)],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(failed.returncode, 1)
        self.assertIn("r08-baseline: FAIL:", failed.stderr)

    def test_mutated_and_missing_manifest_digest_are_rejected(self) -> None:
        mutated = write_manifest(
            self.tmp,
            lambda text: text.replace(
                "0712ad21efbf40223dd76dac7fc24e697056c5046c8ce33dddb19983fd8732dc",
                "1712ad21efbf40223dd76dac7fc24e697056c5046c8ce33dddb19983fd8732dc",
                1,
            ),
        )
        self.expect_fail(mutated, ROOT, "does not match the pinned R08 manifest")
        missing = write_manifest(
            self.tmp,
            lambda text: text.replace(
                " sha256=0712ad21efbf40223dd76dac7fc24e697056c5046c8ce33dddb19983fd8732dc",
                "",
                1,
            ),
        )
        self.expect_fail(
            missing,
            ROOT,
            "reference must contain exactly app, case, path and sha256",
        )

    def test_missing_and_mutated_reference_png_are_rejected(self) -> None:
        self.expect_fail(MANIFEST, self.tmp / "empty", "is missing")
        reference_root = self.tmp / "root"
        first_path = VALIDATOR.EXPECTED_REFERENCES[0][2]
        write_real_reference_tree(reference_root, mutate_path=first_path)
        self.expect_fail(MANIFEST, reference_root, "reference digest mismatch")

    def test_false_verified_claim_without_capture_is_rejected(self) -> None:
        manifest = write_manifest(
            self.tmp, lambda text: claim_verified(text)
        )
        write_real_reference_tree(self.tmp)
        self.expect_fail(
            manifest,
            self.tmp,
            "native_browser=verified requires an approved capture manifest",
        )

    def test_verified_with_incomplete_capture_metadata_is_rejected(self) -> None:
        manifest = write_manifest(self.tmp, lambda text: claim_verified(text))
        write_real_reference_tree(self.tmp)
        entries = [capture_entry(self.tmp, "docs", "native")]
        del entries[0]["timezone"]
        (self.tmp / "native_browser_captures.json").write_text(
            json.dumps(capture_manifest(entries), indent=2) + "\n",
            encoding="utf-8",
        )
        self.expect_fail(manifest, self.tmp, "missing required metadata fields: timezone")

    def test_unverified_claim_conflicting_with_approved_capture_is_rejected(self) -> None:
        write_real_reference_tree(self.tmp)
        entries = [
            capture_entry(self.tmp, app, kind)
            for app in VALIDATOR.CAPTURE_APPS
            for kind in VALIDATOR.CAPTURE_KINDS
        ]
        (self.tmp / "native_browser_captures.json").write_text(
            json.dumps(capture_manifest(entries), indent=2) + "\n",
            encoding="utf-8",
        )
        # Use a copied manifest in the same directory so its capture file applies.
        copied_manifest = self.tmp / "approved_inert_references.txt"
        copied_manifest.write_text(MANIFEST.read_text(encoding="utf-8"), encoding="utf-8")
        self.expect_fail(
            copied_manifest,
            self.tmp,
            "claims unverified state but an approved capture manifest exists",
        )

    def test_complete_synthetic_approval_passes_and_requires_all_coverage(self) -> None:
        write_real_reference_tree(self.tmp)
        manifest = write_manifest(self.tmp, lambda text: claim_verified(text))
        entries = [
            capture_entry(self.tmp, app, kind)
            for app in VALIDATOR.CAPTURE_APPS
            for kind in VALIDATOR.CAPTURE_KINDS
        ]
        capture_path = self.tmp / "native_browser_captures.json"
        capture_path.write_text(
            json.dumps(capture_manifest(entries), indent=2) + "\n",
            encoding="utf-8",
        )
        result = VALIDATOR.validate(manifest, self.tmp)
        self.assertEqual(result["native_browser"], "verified")
        self.assertEqual(result["project_status"], "approved-render-baseline")
        self.assertEqual(result["capture_manifest"], {"captures": 8, "app_kind_pairs": 8})

        capture_path.write_text(
            json.dumps(capture_manifest(entries[:-1]), indent=2) + "\n",
            encoding="utf-8",
        )
        self.expect_fail(
            manifest,
            self.tmp,
            "missing required app/kind coverage: project/browser",
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)
