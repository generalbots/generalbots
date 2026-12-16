#!/usr/bin/env python3
"""Offline tests for the build-pinned pilot sign-off evidence (#3773).

Run with::

    python3 -m unittest scripts.tests.test_pilot_signoff_evidence -v

The fixtures are synthetic. No real build, organization, document, trace or
credential is used, and the tests never write outside a temporary directory.
"""

from __future__ import annotations

import copy
import json
import subprocess
import sys
import tempfile
import unittest
from datetime import date
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
ROOT = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

import pilot_signoff_evidence as pilot  # noqa: E402

TODAY = date(2026, 12, 14)
DIGEST = "sha256:" + "1" * 64
OTHER = "sha256:" + "2" * 64
SCRIPT = SCRIPTS / "pilot_signoff_evidence.py"
EXAMPLE = ROOT / "security/assurance/pilot-signoff.example.json"


def candidate(**overrides) -> dict:
    value = {
        "build_id": "synthetic-pilot-2027-01-rc1",
        "build_digest": DIGEST,
        "edition": "standard",
        "config_revision": "synthetic-config-7",
        "feature_inventory": ["docs", "sheets", "slides", "project", "mail"],
        "cohort": {"id": "synthetic-pilot", "max_accounts": 20, "external": True},
        "review_owner": "Security lead",
        "reviewed_at": "2026-12-14",
        "expires": "2027-01-31",
    }
    value.update(overrides)
    return value


def lane(lane_id: str, **overrides) -> dict:
    value = {
        "lane": lane_id,
        "status": "pass",
        "build_digest": DIGEST,
        "config_revision": "synthetic-config-7",
        "private_evidence_ref": f"restricted://assurance/pilot/{lane_id}",
        "approved_by": "Security lead",
        "reviewed_at": "2026-12-14",
        "expires": "2027-01-31",
    }
    value.update(overrides)
    return value


def bundle() -> dict:
    return {
        "schema": pilot.SCHEMA,
        "classification": "restricted",
        "candidate": candidate(),
        "lanes": [lane(lane_id) for lane_id in pilot.LANE_IDS],
        "residual_risks": [],
    }


class EvidenceEvaluationTests(unittest.TestCase):
    def test_matching_build_is_go_and_has_no_blocked_lane(self) -> None:
        result = pilot.evaluate(bundle(), TODAY)
        self.assertEqual(result.decision, "go")
        self.assertEqual([item.status for item in result.lanes], ["pass"] * 5)
        self.assertEqual(result.untested, ())

    def test_camel_case_evidence_from_the_issue_example_is_supported(self) -> None:
        data = {
            "schema": pilot.SCHEMA,
            "classification": "restricted",
            "candidate": {
                "buildId": "synthetic-pilot-2027-01-rc1",
                "buildDigest": DIGEST,
                "edition": "standard",
                "configRevision": "synthetic-config-7",
                "featureInventory": ["docs", "sheets"],
                "cohort": {"id": "synthetic-pilot", "max_accounts": 20},
                "reviewOwner": "Security lead",
                "reviewedAt": "2026-12-14",
                "expires": "2027-01-31",
            },
            "lanes": [
                {
                    "lane": lane_id,
                    "status": "pass",
                    "buildDigest": DIGEST,
                    "configRevision": "synthetic-config-7",
                    "privateEvidenceRef": f"restricted://assurance/pilot/{lane_id}",
                    "approvedBy": "Security lead",
                    "reviewedAt": "2026-12-14",
                    "expires": "2027-01-31",
                }
                for lane_id in pilot.LANE_IDS
            ],
        }
        self.assertEqual(pilot.evaluate(data, TODAY).decision, "go")
        self.assertEqual(pilot.public_safety_problems(pilot.public_report(data, today=TODAY)), [])

    def test_other_build_digest_blocks_the_lane(self) -> None:
        data = bundle()
        data["lanes"][0] = lane("identity_boundaries", build_digest=OTHER)
        result = pilot.evaluate(data, TODAY)
        self.assertEqual(result.decision, "no_go")
        self.assertEqual(result.lanes[0].status, "blocked")
        self.assertIn("different build digest", " ".join(result.lanes[0].reasons))

    def test_other_config_revision_blocks_the_lane(self) -> None:
        data = bundle()
        data["lanes"][1] = lane("durable_data", config_revision="synthetic-config-6")
        result = pilot.evaluate(data, TODAY)
        self.assertEqual(result.lanes[1].status, "blocked")
        self.assertEqual(result.decision, "no_go")

    def test_missing_lane_is_missing_not_an_implicit_pass(self) -> None:
        data = bundle()
        data["lanes"] = data["lanes"][1:]
        result = pilot.evaluate(data, TODAY)
        missing = next(item for item in result.lanes if item.lane == "identity_boundaries")
        self.assertEqual(missing.measured, "missing")
        self.assertEqual(missing.status, "missing")
        self.assertIn("identity_boundaries", result.untested)
        self.assertEqual(result.decision, "no_go")

    def test_failed_lane_keeps_fail_status(self) -> None:
        data = bundle()
        data["lanes"][2] = lane("collaboration_mobile", status="FAIL")
        result = pilot.evaluate(data, TODAY)
        self.assertEqual(result.lanes[2].measured, "fail")
        self.assertEqual(result.lanes[2].status, "fail")
        self.assertEqual(result.decision, "no_go")

    def test_expired_lane_evidence_blocks_only_that_lane(self) -> None:
        data = bundle()
        data["lanes"][3] = lane("import_ai", expires="2026-12-14")
        result = pilot.evaluate(data, TODAY)
        self.assertEqual(result.lanes[3].status, "blocked")
        self.assertEqual(result.lanes[2].status, "pass")
        self.assertEqual(result.decision, "no_go")

    def test_expired_decision_is_explicit_and_blocks_every_pass_lane(self) -> None:
        data = bundle()
        data["candidate"]["expires"] = "2026-12-14"
        result = pilot.evaluate(data, TODAY)
        self.assertEqual(result.decision, "expired")
        self.assertTrue(all(item.status != "pass" for item in result.lanes))

    def test_future_review_date_and_missing_approver_block(self) -> None:
        data = bundle()
        data["lanes"][4] = lane(
            "operations", reviewed_at="2026-12-15", approved_by=""
        )
        result = pilot.evaluate(data, TODAY)
        self.assertEqual(result.lanes[4].status, "blocked")
        reasons = " ".join(result.lanes[4].reasons)
        self.assertIn("future", reasons)
        self.assertIn("approver", reasons)

    def test_high_impact_residual_risk_needs_current_approval(self) -> None:
        data = bundle()
        data["residual_risks"] = [{
            "severity": "high",
            "scope": "synthetic document export",
            "approved_by": "Security lead",
            "expires": "2026-12-14",
            "private_evidence_ref": "restricted://assurance/pilot/risk",
        }]
        result = pilot.evaluate(data, TODAY)
        self.assertEqual(result.decision, "no_go")
        self.assertTrue(all(item.status == "blocked" for item in result.lanes))

    def test_invalid_bundle_returns_no_go_instead_of_raising(self) -> None:
        result = pilot.evaluate({"schema": "wrong"}, TODAY)
        self.assertEqual(result.decision, "no_go")
        self.assertTrue(result.errors)


class EvidenceCollectionTests(unittest.TestCase):
    def test_collection_hashes_and_pins_each_record(self) -> None:
        collected = pilot.collect_evidence(
            candidate(), [lane(lane_id) for lane_id in pilot.LANE_IDS]
        )
        self.assertEqual(collected["schema"], pilot.SCHEMA)
        self.assertEqual(collected["classification"], "restricted")
        self.assertEqual(len(collected["lanes"]), 5)
        for item in collected["lanes"]:
            self.assertEqual(item["build_digest"], DIGEST)
            self.assertRegex(item["evidence_sha256"], r"^sha256:[0-9a-f]{64}$")
            self.assertTrue(item["private_evidence_ref"].startswith("restricted://"))
        self.assertEqual(pilot.evaluate(collected, TODAY).decision, "go")

    def test_collection_refuses_another_build(self) -> None:
        with self.assertRaises(ValueError):
            pilot.collect_evidence(
                candidate(), [lane("identity_boundaries", build_digest=OTHER)]
            )

    def test_collection_refuses_another_config(self) -> None:
        with self.assertRaises(ValueError):
            pilot.collect_evidence(
                candidate(),
                [lane("identity_boundaries", config_revision="synthetic-config-6")],
            )

    def test_collection_refuses_duplicate_and_unknown_lanes(self) -> None:
        with self.assertRaises(ValueError):
            pilot.collect_evidence(
                candidate(),
                [lane("identity_boundaries"), lane("identity_boundaries")],
            )
        with self.assertRaises(ValueError):
            pilot.collect_evidence(candidate(), [lane("not-a-lane")])


class PublicRedactionTests(unittest.TestCase):
    def test_public_record_has_only_allowlisted_fields(self) -> None:
        result = pilot.evaluate(bundle(), TODAY)
        public = pilot.public_report(bundle(), result, TODAY)
        self.assertEqual(
            set(public), {"schema", "classification", "as_of", "build_id", "decision", "lanes", "untested"}
        )
        self.assertEqual(set(public["decision"]), {"state", "owner", "expires"})
        for item in public["lanes"]:
            self.assertEqual(set(item), {"lane", "status", "evidence_ref"})
        self.assertEqual(pilot.public_safety_problems(public), [])

    def test_private_values_and_findings_never_reach_public(self) -> None:
        data = bundle()
        data["candidate"]["build_id"] = "pilot@example.com /home/private/build"
        data["candidate"]["review_owner"] = "owner@example.com"
        data["lanes"][0] = lane(
            "identity_boundaries",
            findings="secret-acme-doc, tenant_id=doc-42, 10.0.0.7",
            private_evidence_ref="restricted://assurance/private/acme",
        )
        result = pilot.evaluate(data, TODAY)
        public = pilot.public_report(data, result, TODAY)
        rendered = json.dumps(public)
        for secret in (
            "pilot@example.com",
            "owner@example.com",
            "/home/private",
            "private/build",
            "secret-acme-doc",
            "10.0.0.7",
        ):
            self.assertNotIn(secret, rendered)
        self.assertNotIn("restricted://assurance", rendered)
        self.assertEqual(pilot.public_safety_problems(public), [])

    def test_safety_check_rejects_extra_keys_and_raw_references(self) -> None:
        public = pilot.public_report(bundle(), today=TODAY)
        unsafe = copy.deepcopy(public)
        unsafe["private_trace"] = "hidden"
        self.assertTrue(any("unexpected public keys" in item for item in pilot.public_safety_problems(unsafe)))

        unsafe = copy.deepcopy(public)
        unsafe["lanes"][0]["evidence_ref"] = "restricted://assurance/acme"
        self.assertTrue(any("opaque" in item for item in pilot.public_safety_problems(unsafe)))

        unsafe = copy.deepcopy(public)
        unsafe["decision"]["owner"] = "owner@example.com"
        self.assertTrue(any("email" in item for item in pilot.public_safety_problems(unsafe)))


class CommandLineTests(unittest.TestCase):
    def run_cli(self, *args: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, str(SCRIPT), *args],
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=60,
        )

    def test_self_test_passes(self) -> None:
        completed = self.run_cli("--self-test")
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertIn("PASS", completed.stdout)

    def test_committed_example_verifies_and_writes_safe_public_state(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "public.json"
            completed = self.run_cli(
                "--private",
                str(EXAMPLE),
                "--today",
                "2026-12-14",
                "--public-out",
                str(output),
            )
            self.assertEqual(completed.returncode, 0, completed.stdout + completed.stderr)
            public = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(public["decision"]["state"], "go")
            self.assertEqual(pilot.public_safety_problems(public), [])

    def test_cli_returns_one_and_still_redacts_for_a_failed_lane(self) -> None:
        data = bundle()
        data["lanes"][0] = lane("identity_boundaries", status="fail")
        with tempfile.TemporaryDirectory() as tmp:
            private = Path(tmp) / "private.json"
            public = Path(tmp) / "public.json"
            private.write_text(json.dumps(data), encoding="utf-8")
            completed = self.run_cli(
                "--private",
                str(private),
                "--today",
                "2026-12-14",
                "--public-out",
                str(public),
            )
            self.assertEqual(completed.returncode, 1)
            rendered = public.read_text(encoding="utf-8")
            self.assertIn('"state": "no_go"', rendered)
            self.assertNotIn("restricted://assurance", rendered)

    def test_collect_cli_writes_a_hashed_restricted_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            candidate_path = Path(tmp) / "candidate.json"
            evidence_path = Path(tmp) / "evidence.json"
            output = Path(tmp) / "private.json"
            candidate_path.write_text(json.dumps(candidate()), encoding="utf-8")
            evidence_path.write_text(
                json.dumps(lane("identity_boundaries", private_evidence_ref="")),
                encoding="utf-8",
            )
            completed = self.run_cli(
                "--collect",
                "--candidate",
                str(candidate_path),
                "--evidence",
                str(evidence_path),
                "--private-out",
                str(output),
            )
            self.assertEqual(completed.returncode, 0, completed.stdout + completed.stderr)
            collected = json.loads(output.read_text(encoding="utf-8"))
            record = collected["lanes"][0]
            self.assertRegex(record["evidence_sha256"], r"^sha256:[0-9a-f]{64}$")
            self.assertTrue(record["private_evidence_ref"].startswith("restricted://pilot/"))

    def test_collect_cli_rejects_evidence_from_another_build(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            candidate_path = Path(tmp) / "candidate.json"
            evidence_path = Path(tmp) / "evidence.json"
            output = Path(tmp) / "private.json"
            candidate_path.write_text(json.dumps(candidate()), encoding="utf-8")
            evidence_path.write_text(
                json.dumps(lane("identity_boundaries", build_digest=OTHER)),
                encoding="utf-8",
            )
            completed = self.run_cli(
                "--collect",
                "--candidate",
                str(candidate_path),
                "--evidence",
                str(evidence_path),
                "--private-out",
                str(output),
            )
            self.assertEqual(completed.returncode, 2)
            self.assertIn("different build digest", completed.stderr)
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
