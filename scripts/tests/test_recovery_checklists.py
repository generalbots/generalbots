#!/usr/bin/env python3
"""Offline tests for the recovery and incident checklists (#3586, #3587).

Run with::

    python3 -m unittest scripts.tests.test_recovery_checklists -v

The tests start the same in-process HTTP fixture the ``--self-test`` modes use,
so a route, payload field or status code that drifts from the Rust contract is
caught without a running botserver or network access.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
ROOT = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

from recovery_common import (  # noqa: E402
    FAILED,
    HEALTHY,
    ChecklistError,
    classify,
    http_get,
    load_objectives,
)
from recovery_exercise import self_test as recovery_exercise_self_test  # noqa: E402
from recovery_fixture import HealthFixture  # noqa: E402
from recovery_contract import validate_contract as validate_recovery_contract  # noqa: E402
from incident_contract import (  # noqa: E402
    PHASES,
    validate_contract as validate_incident_contract,
)
from incident_model import IncidentChecklist, detect  # noqa: E402


class RecoveryObjectiveTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.objectives = {objective.id: objective for objective in load_objectives()}

    def test_objectives_cover_every_dependency(self) -> None:
        self.assertGreaterEqual(len(self.objectives), 6)
        for name in ("database", "cache", "drive", "llm", "vault", "readiness"):
            self.assertIn(name, self.objectives)

    def test_contract_matches_the_rust_sources(self) -> None:
        self.assertEqual(validate_recovery_contract(list(self.objectives.values())), [])

    def test_fixture_serves_the_production_shape(self) -> None:
        with HealthFixture() as fixture:
            liveness = http_get(fixture.base_url, "/api/health")
            readiness = http_get(fixture.base_url, "/api/ready")
            ops = http_get(fixture.base_url, "/api/ops/services/health")
            self.assertEqual(liveness.status, 200)
            self.assertEqual(liveness.json["status"], "ok")
            self.assertEqual(readiness.status, 200)
            self.assertEqual(readiness.json["dependencies"]["postgres"]["status"], "ok")
            self.assertIn('data-service="database"', ops.body)

    def test_sealed_vault_fails_the_objective(self) -> None:
        with HealthFixture() as fixture:
            fixture.fail_vault()
            liveness = http_get(fixture.base_url, "/api/health")
            readiness = http_get(fixture.base_url, "/api/ready")
            self.assertEqual(liveness.status, 503)
            self.assertEqual(liveness.json["reason"], "vault: sealed")
            self.assertIn("vault", readiness.json["failing"])
            verdict = classify(self.objectives["vault"], readiness)
            self.assertEqual(verdict.state, FAILED)

    def test_healthy_readiness_passes(self) -> None:
        with HealthFixture() as fixture:
            verdict = classify(
                self.objectives["database"], http_get(fixture.base_url, "/api/ready")
            )
            self.assertEqual(verdict.state, HEALTHY)


class RecoveryExerciseTests(unittest.TestCase):
    def test_impossible_timelines_are_rejected(self) -> None:
        self.assertEqual(recovery_exercise_self_test(), 0)


class IncidentChecklistTests(unittest.TestCase):
    def test_contract_matches_the_compliance_crate(self) -> None:
        self.assertEqual(validate_incident_contract(), [])

    def test_sealed_vault_is_detected_as_critical(self) -> None:
        with HealthFixture() as fixture:
            fixture.fail_vault()
            detection = detect(fixture.base_url)
            self.assertFalse(detection.healthy)
            self.assertIn("vault: sealed", detection.signals)
            self.assertEqual(detection.severity, "critical")
            self.assertEqual(detection.response_minutes, 15)

    def test_authenticated_readiness_names_the_failing_dependency(self) -> None:
        with HealthFixture() as fixture:
            fixture.fail_vault()
            detection = detect(fixture.base_url, token="fixture-token")
            self.assertFalse(detection.healthy)
            self.assertIn("vault: probe failed", detection.signals)
            self.assertEqual(detection.severity, "critical")

    def test_phase_order_cannot_be_skipped(self) -> None:
        checklist = IncidentChecklist()
        checklist.record("detect", "vault: sealed", "monitor", automated=True)
        with self.assertRaises(ChecklistError):
            checklist.record("recover", "restored", "on-call")

    def test_closure_requires_lessons_learned(self) -> None:
        checklist = IncidentChecklist()
        for phase in PHASES:
            checklist.record(phase.id, "evidence", "on-call")
        with self.assertRaises(ChecklistError):
            checklist.close("")

    def test_a_healthy_service_is_not_an_incident(self) -> None:
        with HealthFixture() as fixture:
            detection = detect(fixture.base_url)
            self.assertTrue(detection.healthy)
            self.assertEqual(detection.severity, "informational")


if __name__ == "__main__":
    unittest.main()
