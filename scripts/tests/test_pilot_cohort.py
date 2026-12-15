#!/usr/bin/env python3
"""Offline tests for the pilot cohort config and dry-run rollback (#3775).

Run with::

    python3 -m unittest scripts.tests.test_pilot_cohort -v

The tests use the same fixed clock as ``--self-test`` so an expired or stale
decision is rejected deterministically without a server, database or network.
"""

from __future__ import annotations

import contextlib
import copy
import io
import json
import sys
import unittest
from datetime import timedelta
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
ROOT = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

from pilot_cohort import (  # noqa: E402
    DEFAULT_CONFIG,
    MAX_COHORT_ACCOUNTS,
    REHEARSAL_NOW,
    PilotConfigError,
    Signals,
    admit,
    enabled_features,
    feature_decision,
    load_config,
    main,
    moment,
    rehearsal_config,
    rollback_plan,
    runtime_policy,
    self_test,
    validate,
)


class PilotConfigTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.base = load_config(DEFAULT_CONFIG)
        cls.approved = rehearsal_config(cls.base)

    def test_shipped_record_is_valid_and_fail_closed(self) -> None:
        self.assertEqual(validate(self.base, REHEARSAL_NOW), [])
        self.assertEqual(self.base["status"], "proposed")
        self.assertFalse(self.base["cohort.admissions_open"])
        self.assertEqual(self.base["cohort.admitted"], 0)
        self.assertEqual(enabled_features(self.base), [])
        self.assertLessEqual(len(self.base["cohort.accounts"]), MAX_COHORT_ACCOUNTS)
        self.assertTrue(self.base["rollback.rehearsal_evidence"].startswith("private:"))

    def test_hard_cap_cannot_be_raised_by_config(self) -> None:
        config = copy.deepcopy(self.approved)
        config["cohort.max_accounts"] = MAX_COHORT_ACCOUNTS + 1
        self.assertTrue(any("hard cap" in problem for problem in validate(config, REHEARSAL_NOW)))

    def test_overfull_cohort_is_rejected_even_under_the_cap(self) -> None:
        config = copy.deepcopy(self.approved)
        config["cohort.accounts"] = [
            f"pilot-account-{index:02d}" for index in range(MAX_COHORT_ACCOUNTS + 1)
        ]
        problems = validate(config, REHEARSAL_NOW)
        self.assertTrue(any("above cohort.max_accounts" in problem for problem in problems))

    def test_duplicate_account_is_rejected(self) -> None:
        config = copy.deepcopy(self.approved)
        config["cohort.accounts"] = ["pilot-account-01", "pilot-account-01"]
        config["cohort.admitted"] = 2
        problems = validate(config, REHEARSAL_NOW)
        self.assertTrue(any("duplicated" in problem for problem in problems))

    def test_unknown_feature_gate_is_rejected(self) -> None:
        config = copy.deepcopy(self.approved)
        config["feature.unlisted.enabled"] = False
        problems = validate(config, REHEARSAL_NOW)
        self.assertTrue(any("unknown feature gate" in problem for problem in problems))

    def test_enabled_feature_requires_pass_proof_on_the_same_build(self) -> None:
        missing = copy.deepcopy(self.approved)
        missing["proof.office.state"] = "missing"
        self.assertTrue(
            any("without a PASS proof" in problem for problem in validate(missing, REHEARSAL_NOW))
        )
        mismatch = copy.deepcopy(self.approved)
        mismatch["proof.office.build"] = "0" * 40
        self.assertTrue(
            any(
                "must match build.sha for a PASS" in problem or "does not match build.sha" in problem
                for problem in validate(mismatch, REHEARSAL_NOW)
            )
        )

    def test_feature_lane_must_match_the_matrix(self) -> None:
        config = copy.deepcopy(self.approved)
        config["feature.docs.lane"] = "mobile"
        problems = validate(config, REHEARSAL_NOW)
        self.assertTrue(any("feature.docs.lane must be `office`" in problem for problem in problems))

    def test_expired_decision_fails_closed(self) -> None:
        problems = validate(self.approved, REHEARSAL_NOW + timedelta(days=400))
        self.assertTrue(any("expired" in problem for problem in problems))

    def test_rollback_rehearsal_must_be_recent_and_passed(self) -> None:
        stale = copy.deepcopy(self.approved)
        stale["rollback.rehearsed_at"] = "2026-01-01T00:00:00Z"
        self.assertTrue(
            any("stale" in problem for problem in validate(stale, REHEARSAL_NOW))
        )
        failed = copy.deepcopy(self.approved)
        failed["rollback.rehearsal_state"] = "fail"
        self.assertTrue(
            any("rehearsal_state must be pass" in problem for problem in validate(failed, REHEARSAL_NOW))
        )

    def test_rollback_target_must_be_a_different_known_build(self) -> None:
        config = copy.deepcopy(self.approved)
        config["rollback.last_known_good_sha"] = config["build.sha"]
        self.assertTrue(
            any("must differ" in problem for problem in validate(config, REHEARSAL_NOW))
        )

    def test_separate_concurrency_ceiling_is_required(self) -> None:
        config = copy.deepcopy(self.approved)
        del config["cohort.max_concurrent_editors"]
        self.assertTrue(
            any("max_concurrent_editors" in problem for problem in validate(config, REHEARSAL_NOW))
        )


class AdmissionAndGateTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.base = load_config(DEFAULT_CONFIG)
        cls.approved = rehearsal_config(cls.base)

    def signals(self, **overrides: object) -> Signals:
        values = {
            "build_sha": self.approved["build.sha"],
            "fresh": True,
            "within_limits": True,
            "admitted": 5,
            "concurrent_sessions": 7,
            "concurrent_editors": 2,
            "ai_turns": 1,
        }
        values.update(overrides)
        return Signals(**values)  # type: ignore[arg-type]

    def test_fresh_in_ceiling_admission_is_allowed(self) -> None:
        decision = admit(self.approved, self.signals(), REHEARSAL_NOW)
        self.assertTrue(decision.allowed, decision.reason)

    def test_proposed_record_denies_admission_and_every_gate(self) -> None:
        self.assertFalse(admit(self.base, self.signals(), REHEARSAL_NOW).allowed)
        self.assertFalse(feature_decision(self.base, "docs", self.signals(), REHEARSAL_NOW).allowed)

    def test_stale_or_integrity_signals_fail_closed(self) -> None:
        self.assertEqual(
            admit(self.approved, self.signals(fresh=False), REHEARSAL_NOW).reason,
            "signals-stale",
        )
        self.assertEqual(
            admit(
                self.approved,
                self.signals(unresolved_integrity_incident=True),
                REHEARSAL_NOW,
            ).reason,
            "integrity-incident",
        )

    def test_mismatched_build_fails_closed(self) -> None:
        decision = admit(self.approved, self.signals(build_sha="0" * 40), REHEARSAL_NOW)
        self.assertFalse(decision.allowed)
        self.assertEqual(decision.reason, "build-mismatch")
        gate = feature_decision(
            self.approved, "docs", self.signals(build_sha="0" * 40), REHEARSAL_NOW
        )
        self.assertFalse(gate.allowed)
        self.assertEqual(gate.reason, "build-mismatch")

    def test_cohort_and_concurrency_ceilings_stop_admission(self) -> None:
        self.assertEqual(
            admit(
                self.approved,
                self.signals(admitted=MAX_COHORT_ACCOUNTS),
                REHEARSAL_NOW,
            ).reason,
            "cohort-full",
        )
        self.assertEqual(
            admit(
                self.approved,
                self.signals(concurrent_sessions=self.approved["cohort.max_concurrent_sessions"]),
                REHEARSAL_NOW,
            ).reason,
            "session-ceiling",
        )
        self.assertEqual(
            admit(
                self.approved,
                self.signals(concurrent_editors=self.approved["cohort.max_concurrent_editors"]),
                REHEARSAL_NOW,
            ).reason,
            "editor-ceiling",
        )

    def test_enabled_feature_gate_allows_only_with_proof(self) -> None:
        self.assertTrue(feature_decision(self.approved, "docs", self.signals(), REHEARSAL_NOW).allowed)
        self.assertFalse(feature_decision(self.approved, "slides", self.signals(), REHEARSAL_NOW).allowed)
        self.assertEqual(feature_decision(self.approved, "unknown", None, REHEARSAL_NOW).reason, "unknown-feature")


class RuntimePolicyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.approved = rehearsal_config(load_config(DEFAULT_CONFIG))
        cls.now = REHEARSAL_NOW

    def state(self, **overrides: object) -> dict:
        config = self.approved
        accounts = {
            config["cohort.accounts"][index]: f"00000000-0000-4000-8000-{index:012d}"
            for index in range(config["cohort.admitted"])
        }
        values = {
            "sha": config["build.sha"],
            "image_digest": config["build.image_digest"],
            "config_revision": config["build.config_revision"],
            "observed_at": (self.now - timedelta(seconds=5)).isoformat(),
            "within_limits": True,
            "unresolved_integrity_incident": False,
            "concurrent_sessions": 1,
            "concurrent_editors": 1,
            "ai_turns": 0,
            "max_inflight_handlers_per_replica": 4,
            "max_inflight_handlers_deployment": 8,
            "accounts": accounts,
            "routes": [
                {"feature": "docs", "method": "GET", "path": "/api/docs/:id"},
                {"feature": "slides", "method": "GET", "path": "/api/slides/:id"},
                {"feature": "sheets", "method": "POST", "path": "/api/sheet/:id/save"},
            ],
        }
        values.update(overrides)
        return values

    def assert_refused(self, **overrides: object) -> None:
        with self.assertRaises(PilotConfigError):
            runtime_policy(self.approved, self.state(**overrides), self.now)

    def test_policy_is_short_lived_and_only_lists_enabled_features(self) -> None:
        policy = runtime_policy(self.approved, self.state(), self.now)
        self.assertEqual(policy["version"], 1)
        self.assertEqual(policy["build"], self.approved["build.sha"])
        self.assertEqual(policy["max_accounts"], 20)
        self.assertEqual(
            [(route["method"], route["path"]) for route in policy["routes"]],
            [("GET", "/api/docs/:id"), ("POST", "/api/sheet/:id/save")],
        )
        issued = moment(policy["issued_at"])
        expires = moment(policy["expires_at"])
        self.assertIsNotNone(issued)
        self.assertIsNotNone(expires)
        self.assertTrue(0 < (expires - issued).total_seconds() <= 60)

    def test_stale_or_unhealthy_sample_is_refused(self) -> None:
        self.assert_refused(observed_at=(self.now - timedelta(minutes=5)).isoformat())
        self.assert_refused(observed_at=(self.now + timedelta(seconds=1)).isoformat())
        self.assert_refused(within_limits=False)
        self.assert_refused(unresolved_integrity_incident=True)
        self.assert_refused(concurrent_sessions=self.approved["cohort.max_concurrent_sessions"])
        self.assert_refused(concurrent_editors=self.approved["cohort.max_concurrent_editors"])
        self.assert_refused(ai_turns=self.approved["cohort.max_ai_turns"])

    def test_deployment_must_match_the_decision(self) -> None:
        self.assert_refused(sha="0" * 40)
        self.assert_refused(image_digest="sha256:" + "0" * 64)
        self.assert_refused(config_revision="other-revision")

    def test_roster_must_be_exact_and_distinct(self) -> None:
        accounts = dict(self.state()["accounts"])
        accounts.pop(next(iter(accounts)))
        self.assert_refused(accounts=accounts)
        unknown = dict(self.state()["accounts"])
        unknown["pilot-account-99"] = "00000000-0000-4000-8000-000000000099"
        self.assert_refused(accounts=unknown)
        duplicated = dict(self.state()["accounts"])
        duplicated["pilot-account-05"] = duplicated["pilot-account-01"]
        self.assert_refused(accounts=duplicated)
        nil = dict(self.state()["accounts"])
        nil["pilot-account-05"] = "00000000-0000-0000-0000-000000000000"
        self.assert_refused(accounts=nil)
        self.assert_refused(accounts={})

    def test_handler_caps_are_bounded(self) -> None:
        self.assert_refused(max_inflight_handlers_deployment=0)
        self.assert_refused(max_inflight_handlers_deployment=129)
        self.assert_refused(max_inflight_handlers_per_replica=9)

    def test_route_matrix_is_exact_and_reviewed(self) -> None:
        self.assert_refused(routes=[{"feature": "unknown", "method": "GET", "path": "/api/x"}])
        self.assert_refused(routes=[{"feature": "docs", "method": "TRACE", "path": "/api/x"}])
        self.assert_refused(routes=[{"feature": "docs", "method": "GET", "path": "/api/*"}])
        self.assert_refused(
            routes=[
                {"feature": "docs", "method": "GET", "path": "/api/docs/:id"},
                {"feature": "docs", "method": "GET", "path": "/api/docs/:id"},
            ]
        )

    def test_enabled_feature_must_have_been_requested(self) -> None:
        config = copy.deepcopy(self.approved)
        config["feature.docs.requested"] = False
        self.assertTrue(
            any("without being requested" in problem for problem in validate(config, self.now))
        )

    def test_approval_must_still_be_current(self) -> None:
        later = self.now + timedelta(hours=13)
        state = self.state(observed_at=(later - timedelta(seconds=5)).isoformat())
        with self.assertRaises(PilotConfigError):
            runtime_policy(self.approved, state, later)

    def test_cli_runtime_policy_rejects_a_clock_override(self) -> None:
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            code = main(
                [
                    "--now",
                    "2026-12-14T23:00:00Z",
                    "runtime-policy",
                    "--state",
                    str(ROOT / "ops" / "pilot-state.example.json"),
                ]
            )
        self.assertEqual(code, 2)
        self.assertIn("--now is not supported", stderr.getvalue())


class RollbackTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.approved = rehearsal_config(load_config(DEFAULT_CONFIG))
        cls.state = {
            "admissions_open": True,
            "features": {"docs": True, "sheets": True},
            "active_sessions": [
                {"id": "session-1", "accepted_sequence": 41},
                {"id": "session-2", "accepted_sequence": 42},
            ],
            "accepted_writes": [
                {"id": "write-1", "sequence": 40, "durable": True, "document": "doc-a"},
                {"id": "write-2", "sequence": 42, "durable": False, "document": "doc-b"},
            ],
            "build_sha": cls.approved["build.sha"],
        }

    def test_dry_run_stops_admissions_drains_and_preserves_work(self) -> None:
        plan = rollback_plan(self.approved, self.state, REHEARSAL_NOW)
        self.assertTrue(plan["dry_run"])
        self.assertFalse(plan["ready"])
        self.assertEqual(plan["cutoff_sequence"], 42)
        self.assertEqual(plan["preserved_writes"], ["write-1", "write-2"])
        self.assertEqual(plan["reconcile_gaps"], ["write-2"])
        actions = [step["action"] for step in plan["steps"]]
        self.assertIn("close-admissions", actions)
        self.assertIn("drain-session", actions)
        self.assertIn("pause-feature", actions)
        self.assertIn("rollback-build", actions)
        self.assertNotIn("delete", " ".join(actions))
        self.assertNotIn("overwrite", " ".join(actions))
        self.assertIn("verify-write", actions)
        self.assertIn("reconcile-gap", actions)

    def test_rollback_targets_the_last_known_good_build(self) -> None:
        plan = rollback_plan(self.approved, self.state, REHEARSAL_NOW)
        step = next(item for item in plan["steps"] if item["action"] == "rollback-build")
        self.assertEqual(step["target_build"], self.approved["rollback.last_known_good_sha"])
        self.assertTrue(step["changed"])

    def test_rollback_is_idempotent_once_the_state_is_settled(self) -> None:
        closed = {
            "admissions_open": False,
            "features": {},
            "active_sessions": [],
            "accepted_writes": self.state["accepted_writes"],
            "build_sha": self.approved["rollback.last_known_good_sha"],
        }
        plan = rollback_plan(self.approved, closed, REHEARSAL_NOW)
        changed = {
            step["action"]
            for step in plan["steps"]
            if step["changed"] and step["action"] in {"close-admissions", "pause-feature", "rollback-build"}
        }
        self.assertEqual(changed, set())
        self.assertEqual(plan["preserved_writes"], ["write-1", "write-2"])

    def test_rollback_rejects_malformed_state_without_touching_it(self) -> None:
        with self.assertRaises(Exception):
            rollback_plan(self.approved, {"active_sessions": "not-a-list"}, REHEARSAL_NOW)

    def test_cli_refuses_to_rollback_without_dry_run(self) -> None:
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            code = main(["--now", "2026-12-14T23:00:00Z", "rollback"])
        self.assertEqual(code, 2)
        self.assertIn("dry-run only", stderr.getvalue())

    def test_cli_validation_passes_on_the_shipped_record(self) -> None:
        self.assertEqual(main(["--now", "2026-12-14T23:00:00Z", "validate"]), 0)

    def test_documented_rehearsal_command_emits_a_dry_run_plan(self) -> None:
        stdout = io.StringIO()
        with contextlib.redirect_stdout(stdout):
            code = main(
                [
                    "--now",
                    "2026-12-14T23:00:00Z",
                    "rollback",
                    "--dry-run",
                    "--json",
                    "--state",
                    str(ROOT / "ops" / "pilot-state.example.json"),
                ]
            )
        self.assertEqual(code, 0)
        plan = json.loads(stdout.getvalue())
        self.assertTrue(plan["dry_run"])
        self.assertTrue(plan["ready"])
        self.assertEqual(plan["cutoff_sequence"], 42)
        self.assertEqual(plan["preserved_writes"], ["rehearsal-write-1", "rehearsal-write-2"])
        self.assertEqual(plan["reconcile_gaps"], [])

    def test_self_test_passes(self) -> None:
        self.assertEqual(self_test(), 0)


if __name__ == "__main__":
    unittest.main()
