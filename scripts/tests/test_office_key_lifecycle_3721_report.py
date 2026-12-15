#!/usr/bin/env python3
"""Offline report/CLI/source tests for the #3721 key-lifecycle verifier."""

from __future__ import annotations

import contextlib
import copy
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import office_key_lifecycle_3721 as kl  # noqa: E402

CLEAN = {"revision": "abc1234", "dirty": False}


def seed_source(root: Path) -> None:
    for relative, markers in kl.SOURCE_MARKERS.items():
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("\n".join(markers) + "\n", encoding="utf-8")


def temp_repo() -> tempfile.TemporaryDirectory:
    folder = tempfile.TemporaryDirectory()
    seed_source(Path(folder.name))
    return folder


def control_record(evidence: dict) -> dict:
    return {
        "schema": "control-evidence-v1",
        "issue": 3721,
        "control": "protected Office artifact key lifecycle",
        "build": copy.deepcopy(CLEAN),
        "owner": "security-lead",
        "status": "pass",
        "method": "scripts/office_key_lifecycle_3721.py --run --write-evidence",
        "evidence_ref": "private:security/3721/key-lifecycle",
        "reviewed_at": "2026-12-15T00:00:00Z",
        "drill_digest": evidence["journal"]["head"],
    }


@unittest.skipUnless(kl.AESGCM, "the cryptography package is not installed")
class ReportTests(unittest.TestCase):
    def test_validate_only_is_never_green(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            report = kl.evaluate(
                root,
                run=False,
                build=CLEAN,
                evidence_path=root / "missing.json",
                control_path=root / "control.json",
            )
        self.assertEqual(report["result"], "NOT PROVEN")
        self.assertEqual(report["counts"]["pass"], 0)
        self.assertIn("evidence.machine-transcript", report["gap_list"])

    def test_missing_evidence_is_gap_after_a_passing_drill(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            report = kl.evaluate(
                root,
                run=True,
                build=CLEAN,
                evidence_path=root / "missing.json",
                control_path=root / "control.json",
            )
        self.assertEqual(report["result"], "NOT PROVEN")
        row = next(item for item in report["rows"] if item["id"] == "evidence.machine-transcript")
        self.assertEqual(row["status"], kl.GAP)
        self.assertIn("missing evidence record", row["detail"])
        self.assertGreaterEqual(report["counts"]["pass"], len(kl.REQUIRED_CHECKS))

    def test_written_evidence_passes_but_missing_control_is_gap(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            evidence_path = root / "evidence.json"
            report = kl.evaluate(
                root,
                run=True,
                build=CLEAN,
                evidence_path=evidence_path,
                control_path=root / "control.json",
                write_evidence=evidence_path,
            )
            self.assertTrue(evidence_path.is_file())
            data = json.loads(evidence_path.read_text(encoding="utf-8"))
        self.assertEqual(report["result"], "NOT PROVEN")
        row = next(item for item in report["rows"] if item["id"] == "evidence.machine-transcript")
        self.assertEqual(row["status"], kl.PASS, row["detail"])
        control_row = next(item for item in report["rows"] if item["id"] == "control.reviewed-record-3727")
        self.assertEqual(control_row["status"], kl.GAP)
        self.assertIn("does not manufacture", control_row["detail"])
        self.assertEqual(data["issue"], 3721)

    def test_valid_reviewed_control_makes_the_report_pass(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            evidence_path = root / "evidence.json"
            control_path = root / "control.json"
            kl.evaluate(
                root,
                run=True,
                build=CLEAN,
                evidence_path=evidence_path,
                control_path=control_path,
                write_evidence=evidence_path,
            )
            evidence = json.loads(evidence_path.read_text(encoding="utf-8"))
            control_path.write_text(json.dumps(control_record(evidence)), encoding="utf-8")
            report = kl.evaluate(
                root,
                run=True,
                build=CLEAN,
                evidence_path=evidence_path,
                control_path=control_path,
                strict_match=False,
            )
        self.assertEqual(report["result"], "PASS", report["fail_list"] + report["gap_list"])
        self.assertEqual(report["counts"]["fail"], 0)
        self.assertEqual(report["counts"]["gap"], 0)
        self.assertEqual(report["counts"]["support"], 2)

    def test_stale_record_is_gap_without_allow_stale(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            evidence_path = root / "evidence.json"
            kl.write_evidence_file(evidence_path, kl.run_drill(CLEAN).evidence)
            report = kl.evaluate(
                root,
                run=True,
                build=CLEAN,
                evidence_path=evidence_path,
                control_path=root / "control.json",
            )
        row = next(item for item in report["rows"] if item["id"] == "evidence.machine-transcript")
        self.assertEqual(row["status"], kl.GAP)
        self.assertIn("another drill run", row["detail"])

    def test_write_evidence_refuses_overwrite_without_force(self) -> None:
        with temp_repo() as folder:
            path = Path(folder) / "evidence.json"
            kil = kl.run_drill(CLEAN)
            kl.write_evidence_file(path, kil.evidence)
            with self.assertRaises(kl.EvidenceError):
                kl.write_evidence_file(path, kil.evidence)
            kl.write_evidence_file(path, kil.evidence, force=True)

    def test_cli_without_run_exits_nonzero_with_unrun_rows(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            output = io.StringIO()
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(io.StringIO()):
                code = kl.main(
                    [
                        "--root", str(root),
                        "--evidence", str(root / "missing.json"),
                        "--control", str(root / "control.json"),
                        "--revision", CLEAN["revision"],
                        "--dirty", "false",
                    ]
                )
        self.assertEqual(code, 1)
        self.assertIn("UNRUN", output.getvalue())
        self.assertIn("RESULT: NOT PROVEN", output.getvalue())

    def test_cli_write_evidence_requires_run(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            with contextlib.redirect_stderr(io.StringIO()):
                code = kl.main(["--root", str(root), "--write-evidence", str(root / "evidence.json")])
        self.assertEqual(code, 2)

    def test_cli_json_report_is_written(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            evidence = root / "evidence.json"
            report_path = root / "report.json"
            output = io.StringIO()
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(io.StringIO()):
                code = kl.main(
                    [
                        "--root", str(root),
                        "--run",
                        "--json",
                        "--revision", CLEAN["revision"],
                        "--dirty", "false",
                        "--evidence", str(evidence),
                        "--control", str(root / "control.json"),
                        "--write-evidence", str(evidence),
                        "--report", str(report_path),
                    ]
                )
            self.assertEqual(code, 1)
            parsed = json.loads(output.getvalue())
            on_disk = json.loads(report_path.read_text(encoding="utf-8"))
            evidence_exists = evidence.is_file()
        self.assertEqual(parsed["issue"], 3721)
        self.assertEqual(parsed["result"], "NOT PROVEN")
        self.assertEqual(on_disk["result"], "NOT PROVEN")
        self.assertTrue(evidence_exists)


class SourceTests(unittest.TestCase):
    def test_real_checkout_has_the_rust_contract(self) -> None:
        status, detail = kl.source_contract(kl.ROOT)
        self.assertEqual(status, kl.SUPPORT, detail)

    def test_missing_source_marker_fails(self) -> None:
        with temp_repo() as folder:
            root = Path(folder)
            marker_file = root / next(iter(kl.SOURCE_MARKERS))
            marker_file.write_text("no markers here\n", encoding="utf-8")
            status, detail = kl.source_contract(root)
        self.assertEqual(status, kl.FAIL)
        self.assertIn("missing marker", detail)

    def test_detect_build_reads_the_checkout(self) -> None:
        build = kl.detect_build(kl.ROOT)
        self.assertIsInstance(build["revision"], str)
        self.assertTrue(build["revision"])
        self.assertIn(build["dirty"], (True, False, None))


if __name__ == "__main__":
    unittest.main()
