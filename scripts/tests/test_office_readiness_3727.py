#!/usr/bin/env python3
"""Offline tests for the #3727 release-readiness report.

Run with::

    python3 -m unittest scripts.tests.test_office_readiness_3727 -v

The tests construct synthetic manifests and evidence so the fail-closed rules
are exercised without running the real 25-command suite. No browser, cargo,
network or temporary file outside ``tempfile.TemporaryDirectory`` is used.
"""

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
ROOT = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

import office_readiness_3727 as readiness  # noqa: E402

BUILD = {"revision": "abc1234", "dirty": False}


def claim(required_class: str = "offline", requires: list[str] | None = None,
          support: list[str] | None = None) -> dict:
    return {
        "id": "synthetic-claim",
        "section": "chat",
        "owners": [3706],
        "title": "synthetic claim",
        "acceptance": "the synthetic evidence passes",
        "required_class": required_class,
        "requires": requires or ["ev-one"],
        "support": support or [],
    }


def command_evidence(expression: str, **overrides) -> dict:
    value = {
        "id": "ev-one",
        "kind": "command",
        "class": "offline",
        "command": [sys.executable, "-c", expression],
        "timeout_s": 10,
        "require_output": [],
        "forbid_output": [],
        "gap_output": [],
    }
    value.update(overrides)
    return value


def manifest(claim_value: dict, evidence: list[dict]) -> dict:
    return {
        "version": 1,
        "issue": 3727,
        "baseline_revision": "1921c5f1f",
        "claims": [claim_value],
        "evidence": evidence,
    }


def decision_record(**overrides) -> dict:
    value = {
        "schema": "decision-v1",
        "issue": 3727,
        "measured": True,
        "slo_ref": "ops/office-slo.yaml",
        "build": {"revision": BUILD["revision"], "dirty": False},
        "fixture": {
            "sha256": "a" * 64,
            "bytes": 50000000,
            "counts": {"sheets": 1, "rows": 5000, "cells": 250000},
            "cells": 250000,
            "formulas": 1000,
            "pages": 400,
            "slides": 100,
        },
        "scale": {"accounts": 10000, "sessions": 10000, "editors": 5, "active_editors": 5},
        "profile": {
            "node": "4vcpu-16gb",
            "client": "chromium-120/linux",
            "user_mix": "5 independent synthetic accounts",
        },
        "measurements": {
            "p95_ms": 90,
            "p99_ms": 120,
            "first_useful_edit_ms": 800,
            "memory_high_water_mb": 210,
            "duration_s": 600,
            "scroll_fps": 60,
            "keystroke_p95_ms": 16,
        },
        "edits": {"accepted": 120, "durable": 120, "discrepancies": 0},
        "refusal": {"behavior": "over-cap import refused with a typed 413"},
        "decision": "supported",
        "evidence_ref": "repo:ops/evidence/3727/test.json",
        "tested_at": "2026-12-15T00:00:00Z",
    }
    value.update(overrides)
    return value


def decision_spec(path: str = "record.json", **overrides) -> dict:
    value = {
        "id": "ev-one",
        "kind": "artifact",
        "class": "staging",
        "schema": "decision-v1",
        "path": path,
        "required_fields": [
            "issue",
            "slo_ref",
            "measured",
            "build.revision",
            "build.dirty",
            "fixture.sha256",
            "fixture.bytes",
            "fixture.counts",
            "profile.node",
            "profile.client",
            "profile.user_mix",
            "measurements.p95_ms",
            "measurements.p99_ms",
            "measurements.first_useful_edit_ms",
            "measurements.memory_high_water_mb",
            "measurements.duration_s",
            "edits.accepted",
            "edits.durable",
            "edits.discrepancies",
            "refusal.behavior",
            "decision",
            "evidence_ref",
        ],
        "require_true": ["measured"],
        "equals": [{"field": "issue", "value": 3727}],
        "thresholds": [{"field": "measurements.p95_ms", "max": 100}],
        "build_match": True,
        "required_decision": "supported",
    }
    value.update(overrides)
    return value


def control_spec(path: str = "control.json") -> dict:
    return {
        "id": "ev-one",
        "kind": "artifact",
        "class": "staging",
        "schema": "control-evidence-v1",
        "path": path,
        "required_fields": [
            "issue",
            "control",
            "build.revision",
            "owner",
            "status",
            "evidence_ref",
            "method",
            "reviewed_at",
        ],
        "require_true": [],
        "equals": [
            {"field": "issue", "value": 3718},
            {"field": "status", "value": "pass"},
        ],
        "thresholds": [],
        "build_match": True,
    }


class ManifestTests(unittest.TestCase):
    def test_real_manifest_is_valid(self) -> None:
        manifest_value = readiness.load_manifest(readiness.DEFAULT_MANIFEST)
        self.assertEqual(readiness.validate_manifest(manifest_value), [])

    def test_real_manifest_covers_every_checklist_row(self) -> None:
        manifest_value = readiness.load_manifest(readiness.DEFAULT_MANIFEST)
        self.assertEqual(
            {claim["id"] for claim in manifest_value["claims"]},
            set(readiness.REQUIRED_CLAIMS),
        )

    def test_real_manifest_without_run_is_never_green(self) -> None:
        manifest_value = readiness.load_manifest(readiness.DEFAULT_MANIFEST)
        report = readiness.evaluate(manifest_value, run=False, build=BUILD)
        self.assertEqual(report["counts"]["PASS"], 0)
        self.assertEqual(report["result"], "NOT RELEASE READY")
        self.assertTrue(report["gap_list"])
        self.assertFalse(any(claim["status"] == readiness.PASS for claim in report["claims"]))

    def test_real_manifest_records_baseline_drift(self) -> None:
        manifest_value = readiness.load_manifest(readiness.DEFAULT_MANIFEST)
        report = readiness.evaluate(manifest_value, run=False, build={"revision": "deadbee", "dirty": False})
        self.assertTrue(report["build"]["baseline_drift"])

    def test_main_rejects_missing_manifest(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            with contextlib.redirect_stderr(io.StringIO()):
                code = readiness.main(["--manifest", str(Path(folder) / "absent.yaml")])
        self.assertEqual(code, 2)

    def test_main_without_run_exits_nonzero(self) -> None:
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            code = readiness.main(["--manifest", str(readiness.DEFAULT_MANIFEST), "--json"])
        self.assertEqual(code, 1)

    def test_validation_rejects_a_cargo_command(self) -> None:
        manifest_value = copy.deepcopy(readiness.load_manifest(readiness.DEFAULT_MANIFEST))
        spec = next(item for item in manifest_value["evidence"] if item["kind"] == "command")
        spec["command"] = ["cargo", "test"]
        self.assertTrue(any("cargo" in problem for problem in readiness.validate_manifest(manifest_value)))

    def test_validation_rejects_a_browser_command(self) -> None:
        manifest_value = copy.deepcopy(readiness.load_manifest(readiness.DEFAULT_MANIFEST))
        spec = next(item for item in manifest_value["evidence"] if item["kind"] == "command")
        spec["command"] = ["node", "playwright.js"]
        self.assertTrue(any("playwright" in problem for problem in readiness.validate_manifest(manifest_value)))

    def test_validation_rejects_a_missing_checklist_row(self) -> None:
        manifest_value = copy.deepcopy(readiness.load_manifest(readiness.DEFAULT_MANIFEST))
        del manifest_value["claims"][0]
        self.assertTrue(any("missing checklist rows" in problem for problem in readiness.validate_manifest(manifest_value)))

    def test_validation_rejects_a_duplicate_claim(self) -> None:
        manifest_value = copy.deepcopy(readiness.load_manifest(readiness.DEFAULT_MANIFEST))
        manifest_value["claims"].append(copy.deepcopy(manifest_value["claims"][0]))
        self.assertTrue(any("duplicate claim id" in problem for problem in readiness.validate_manifest(manifest_value)))

    def test_validation_rejects_an_unknown_evidence_reference(self) -> None:
        manifest_value = copy.deepcopy(readiness.load_manifest(readiness.DEFAULT_MANIFEST))
        manifest_value["claims"][0]["requires"][0] = "ev-does-not-exist"
        self.assertTrue(any("unknown evidence reference" in problem for problem in readiness.validate_manifest(manifest_value)))

    def test_validation_rejects_unused_evidence(self) -> None:
        manifest_value = copy.deepcopy(readiness.load_manifest(readiness.DEFAULT_MANIFEST))
        manifest_value["evidence"].append({
            "id": "ev-unused",
            "kind": "file",
            "class": "static",
            "path": "ops/office-slo.yaml",
            "markers": ["version: 1"],
        })
        self.assertTrue(any("never referenced" in problem for problem in readiness.validate_manifest(manifest_value)))

    def test_manifest_commands_are_offline_only(self) -> None:
        manifest_value = readiness.load_manifest(readiness.DEFAULT_MANIFEST)
        for spec in manifest_value["evidence"]:
            if spec["kind"] != "command":
                continue
            joined = " ".join(spec["command"]).lower()
            self.assertNotIn("cargo", joined)
            self.assertNotIn("playwright", joined)
            self.assertNotIn("chromium", joined)
            self.assertNotIn("firefox", joined)


class EvaluationTests(unittest.TestCase):
    def test_command_passes_at_offline_class(self) -> None:
        report = readiness.evaluate(
            manifest(claim(), [command_evidence("print('ok')")]),
            run=True,
            build=BUILD,
        )
        self.assertEqual(report["claims"][0]["status"], readiness.PASS)

    def test_command_failure_is_fail(self) -> None:
        report = readiness.evaluate(
            manifest(claim(), [command_evidence("raise SystemExit(3)")]),
            run=True,
            build=BUILD,
        )
        self.assertEqual(report["claims"][0]["status"], readiness.FAIL)
        self.assertIn("rc=3", report["claims"][0]["detail"])

    def test_gap_marker_is_gap(self) -> None:
        report = readiness.evaluate(
            manifest(claim(), [command_evidence("print('runtime UNVERIFIED')", gap_output=["UNVERIFIED"])]),
            run=True,
            build=BUILD,
        )
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("self-declared unproven", report["claims"][0]["detail"])

    def test_no_run_command_is_unrun_and_gap(self) -> None:
        report = readiness.evaluate(
            manifest(claim(), [command_evidence("print('ok')")]),
            run=False,
            build=BUILD,
        )
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertEqual(report["claims"][0]["required"][0]["status"], readiness.UNRUN)

    def test_offline_evidence_cannot_satisfy_a_browser_claim(self) -> None:
        report = readiness.evaluate(
            manifest(claim(required_class="browser"), [command_evidence("print('ok')")]),
            run=True,
            build=BUILD,
        )
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("requires browser", report["claims"][0]["detail"])

    def test_one_failing_required_item_fails_the_claim(self) -> None:
        evidence = [
            command_evidence("print('ok')", id="ev-one"),
            command_evidence("raise SystemExit(2)", id="ev-two"),
        ]
        report = readiness.evaluate(
            manifest(claim(requires=["ev-one", "ev-two"]), evidence),
            run=True,
            build=BUILD,
        )
        self.assertEqual(report["claims"][0]["status"], readiness.FAIL)

    def test_one_unrun_required_item_keeps_the_claim_gap(self) -> None:
        evidence = [
            command_evidence("print('ok')", id="ev-one"),
            command_evidence("print('ok')", id="ev-two"),
        ]
        report = readiness.evaluate(
            manifest(claim(requires=["ev-one", "ev-two"]), evidence),
            run=False,
            build=BUILD,
        )
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)

    def test_external_evidence_is_never_green(self) -> None:
        spec = {
            "id": "ev-one",
            "kind": "external",
            "class": "staging",
            "ref": "private:office/3727/run",
        }
        report = readiness.evaluate(
            manifest(claim(required_class="staging"), [spec]),
            run=True,
            build=BUILD,
        )
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("cannot verify", report["claims"][0]["detail"])

    def test_present_rust_test_is_still_gap(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "fixture.rs").write_text("fn a_half_day_lag_keeps_exact_ticks() {}", encoding="utf-8")
            spec = {
                "id": "ev-one",
                "kind": "rust_test",
                "class": "runtime",
                "path": "fixture.rs",
                "markers": ["a_half_day_lag_keeps_exact_ticks"],
            }
            report = readiness.evaluate(
                manifest(claim(required_class="runtime"), [spec]),
                root=root,
                run=True,
                build=BUILD,
            )
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("not executed", report["claims"][0]["detail"])


class ArtifactTests(unittest.TestCase):
    def _evaluate(self, data: dict, spec: dict, claim_class: str = "staging") -> dict:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / spec["path"]).write_text(json.dumps(data), encoding="utf-8")
            return readiness.evaluate(
                manifest(claim(required_class=claim_class), [spec]),
                root=root,
                run=True,
                build=BUILD,
            )

    def test_missing_artifact_is_gap(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            report = readiness.evaluate(
                manifest(claim(required_class="staging"), [decision_spec()]),
                root=Path(folder),
                run=True,
                build=BUILD,
            )
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("missing evidence artifact", report["claims"][0]["detail"])

    def test_measured_false_is_gap(self) -> None:
        report = self._evaluate(decision_record(measured=False), decision_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("measured must be true", report["claims"][0]["detail"])

    def test_missing_required_field_is_gap(self) -> None:
        data = decision_record()
        del data["measurements"]["p95_ms"]
        report = self._evaluate(data, decision_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("measurements.p95_ms", report["claims"][0]["detail"])

    def test_wrong_schema_is_gap(self) -> None:
        report = self._evaluate(decision_record(schema="something-else"), decision_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("schema must be", report["claims"][0]["detail"])

    def test_threshold_breach_is_fail(self) -> None:
        report = self._evaluate(decision_record(measurements={
            **decision_record()["measurements"],
            "p95_ms": 999,
            "p99_ms": 1000,
        }), decision_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.FAIL)
        self.assertIn("maximum 100", report["claims"][0]["detail"])

    def test_build_mismatch_is_gap(self) -> None:
        report = self._evaluate(decision_record(build={"revision": "def5678", "dirty": False}), decision_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("!= evaluated build", report["claims"][0]["detail"])

    def test_dirty_record_is_gap(self) -> None:
        report = self._evaluate(decision_record(build={"revision": BUILD["revision"], "dirty": True}), decision_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("dirty tree", report["claims"][0]["detail"])

    def test_non_supported_decision_is_fail(self) -> None:
        report = self._evaluate(decision_record(decision="limited"), decision_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.FAIL)
        self.assertIn("not 'supported'", report["claims"][0]["detail"])

    def test_complete_decision_record_passes(self) -> None:
        report = self._evaluate(decision_record(), decision_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.PASS)

    def test_complete_control_record_passes(self) -> None:
        data = {
            "schema": "control-evidence-v1",
            "issue": 3718,
            "control": "derived artifact classification",
            "build": {"revision": BUILD["revision"], "dirty": False},
            "owner": "security-lead",
            "status": "pass",
            "method": "private review + test",
            "evidence_ref": "private:security/3727/derived-artifacts",
            "reviewed_at": "2026-12-15",
        }
        report = self._evaluate(data, control_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.PASS)

    def test_control_with_public_ref_is_gap(self) -> None:
        data = {
            "schema": "control-evidence-v1",
            "issue": 3718,
            "control": "derived artifact classification",
            "build": {"revision": BUILD["revision"], "dirty": False},
            "owner": "security-lead",
            "status": "pass",
            "method": "private review + test",
            "evidence_ref": "https://example.invalid/evidence",
            "reviewed_at": "2026-12-15",
        }
        report = self._evaluate(data, control_spec())
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("private:", report["claims"][0]["detail"])


class ReportTests(unittest.TestCase):
    def test_text_tail_is_explicit_and_not_green(self) -> None:
        manifest_value = readiness.load_manifest(readiness.DEFAULT_MANIFEST)
        report = readiness.evaluate(manifest_value, run=False, build=BUILD)
        text = readiness.render_text(report)
        self.assertIn("RESULT: NOT RELEASE READY", text)
        self.assertIn("GAPS:", text)
        self.assertIn("BASELINE DRIFT", text)

    def test_json_report_contains_gap_list(self) -> None:
        manifest_value = readiness.load_manifest(readiness.DEFAULT_MANIFEST)
        report = readiness.evaluate(manifest_value, run=False, build=BUILD)
        self.assertTrue(report["gap_list"])
        self.assertEqual(report["counts"]["claims"], len(readiness.REQUIRED_CLAIMS))

    def test_pass_requires_a_measured_record_not_a_source_file(self) -> None:
        file_spec = {
            "id": "ev-one",
            "kind": "file",
            "class": "static",
            "path": "source.rs",
            "markers": ["proven"],
        }
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "source.rs").write_text("// proven\n", encoding="utf-8")
            report = readiness.evaluate(
                manifest(claim(required_class="staging"), [file_spec]),
                root=root,
                run=True,
                build=BUILD,
            )
        self.assertEqual(report["claims"][0]["status"], readiness.GAP)
        self.assertIn("source-only", report["claims"][0]["detail"])


if __name__ == "__main__":
    unittest.main()
