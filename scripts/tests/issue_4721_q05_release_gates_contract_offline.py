#!/usr/bin/env python3
"""Cargo-free offline contract check for #4721 (Q05) office_release_gates.json.

Validates the embedded release-gate matrix and its typed refusal wiring without
cargo: schema, 20 format x operation rows, only docs/save wired, honest
contract-only evidence (no fabricated live_proof/tested_build), disabled native
write formats with typed codes, and fail-closed rollback/legacy policy. It also
guards against drift against the shipped Rust refusal constants, the frontend
response adapter and the operator documentation.

Run: python3 scripts/tests/issue_4721_q05_release_gates_contract_offline.py
"""

from __future__ import annotations

import copy
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from office_release_gates_contract_lib import (
    BOTBOOK_PATH,
    DECISION_SOURCE_PATH,
    DISABLED_CODE,
    FRONTEND_ONLY_CODES,
    GATE_SOURCE_PATH,
    MPP_CODE,
    OUTCOME_JS_PATH,
    POLICY_PATH,
    ROLLOUT_SOURCE_PATH,
    TYPED_REFUSAL_CODES,
    parse_no_duplicate_keys,
    validate_policy,
)


class ReleaseGateContractTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.policy = parse_no_duplicate_keys(POLICY_PATH)

    def test_real_policy_is_valid_and_honest(self):
        self.assertEqual(validate_policy(self.policy), [])
        self.assertEqual(len(self.policy["capabilities"]), 20)
        wired = [
            f"{row['format']}/{row['operation']}"
            for row in self.policy["capabilities"]
            if row["rust"]["wired"]
        ]
        self.assertEqual(wired, ["docs/save"])
        self.assertEqual(self.policy["evidence"]["status"], "contract-only")
        self.assertEqual(self.policy["evidence"]["live_proof"], "not-run")
        self.assertIsNone(self.policy["evidence"]["tested_build"])

    def assert_tamper_rejected(self, mutate, fragment):
        policy = copy.deepcopy(self.policy)
        mutate(policy)
        errors = validate_policy(policy)
        self.assertTrue(errors, f"tampered policy unexpectedly valid for {fragment}")
        self.assertTrue(
            any(fragment in error for error in errors),
            f"expected {fragment!r} in errors: {errors}",
        )

    def test_fabricated_evidence_is_rejected(self):
        self.assert_tamper_rejected(
            lambda p: p["evidence"].__setitem__("live_proof", "verified"), "live_proof"
        )
        self.assert_tamper_rejected(
            lambda p: p["evidence"].__setitem__("tested_build", "deadbeef"), "tested_build"
        )
        self.assert_tamper_rejected(
            lambda p: p["evidence"].__setitem__("status", "live-verified"), "status"
        )
        self.assert_tamper_rejected(
            lambda p: p["evidence"].__setitem__("live_proof_artifact", "run-1"), "evidence"
        )
        self.assert_tamper_rejected(
            lambda p: p.__setitem__("fail_closed", False), "fail_closed"
        )

    def test_matrix_wiring_and_typed_refusals_cannot_drift(self):
        self.assert_tamper_rejected(
            lambda p: p["capabilities"].__setitem__(slice(None), p["capabilities"][:-1]),
            "20",
        )

        def duplicate_row(p):
            p["capabilities"][1] = copy.deepcopy(p["capabilities"][0])

        self.assert_tamper_rejected(duplicate_row, "duplicate")

        def unwire_docs_save(p):
            row = next(
                r for r in p["capabilities"] if r["format"] == "docs" and r["operation"] == "save"
            )
            row["rust"]["wired"] = False
            row["rust"]["route_status"] = "contract_only_unwired"

        self.assert_tamper_rejected(unwire_docs_save, "only docs/save")

        def wire_sheets_save(p):
            row = next(
                r for r in p["capabilities"] if r["format"] == "sheets" and r["operation"] == "save"
            )
            row["rust"]["wired"] = True
            row["rust"]["route_status"] = "wired"

        self.assert_tamper_rejected(wire_sheets_save, "only docs/save")
        self.assert_tamper_rejected(
            lambda p: p["native_write"]["xlsx"].__setitem__("native_write", False),
            "native_write",
        )
        self.assert_tamper_rejected(
            lambda p: p["native_write"]["mpp"].__setitem__("enabled", True)
            or p["native_write"]["mpp"].__setitem__("native_write", True),
            "mpp",
        )
        self.assert_tamper_rejected(
            lambda p: p["native_write"]["mpp"].__setitem__("code", "disabled"),
            "typed refusal",
        )
        self.assert_tamper_rejected(
            lambda p: p["native_write"]["xls"].__setitem__("code", None),
            "typed refusal",
        )
        self.assert_tamper_rejected(
            lambda p: p["capabilities"][0]["legacy"].__setitem__("more_capable", False),
            "more_capable",
        )

    def test_shipped_rust_adapter_and_documentation_keep_typed_refusals(self):
        gate = GATE_SOURCE_PATH.read_text(encoding="utf-8")
        decision = DECISION_SOURCE_PATH.read_text(encoding="utf-8")
        rollout = ROLLOUT_SOURCE_PATH.read_text(encoding="utf-8")
        rust_source = "\n".join([gate, decision, rollout])
        for needle in [
            'MPP_NATIVE_WRITE_CODE: &str = "mpp_native_write_disabled";',
            'NATIVE_WRITE_DISABLED_CODE: &str = "office_release_native_write_disabled";',
            'UNKNOWN_OUTPUT_CODE: &str = "office_release_unknown_output";',
            'OUTPUT_FORMAT_MISMATCH_CODE: &str = "office_release_output_format_mismatch";',
            'include_str!("office_release_gates.json")',
            "native_write_table_is_honest",
            "fail_closed_policy",
            "fallback_allowed: false",
        ]:
            self.assertIn(needle, rust_source, f"shipped release-gate source missing {needle!r}")

        self.assertEqual(self.policy["native_write"]["mpp"]["code"], MPP_CODE)
        for code in TYPED_REFUSAL_CODES:
            if code not in FRONTEND_ONLY_CODES:
                self.assertIn(code, rust_source, f"typed refusal code {code} not in Rust sources")

        outcome_js = OUTCOME_JS_PATH.read_text(encoding="utf-8")
        self.assertIn("function isReleaseRefusal(", outcome_js)
        for code in TYPED_REFUSAL_CODES:
            self.assertIn(code, outcome_js, f"frontend adapter missing {code}")
        self.assertIn(DISABLED_CODE, outcome_js)

        botbook = BOTBOOK_PATH.read_text(encoding="utf-8")
        for needle in [
            "contract-only",
            'live_proof: "not-run"',
            "tested_build: null",
            "Only `docs/save` is marked `wired: true`",
            "office_release_native_write_disabled",
            "mpp_native_write_disabled",
            "office_release_unknown_output",
            "office_release_output_format_mismatch",
        ]:
            self.assertIn(needle, botbook, f"office-release docs missing {needle!r}")


if __name__ == "__main__":
    unittest.main(verbosity=2)
