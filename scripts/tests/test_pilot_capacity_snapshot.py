#!/usr/bin/env python3
"""Offline tests for the shared pilot capacity snapshot (#3772).

Run with::

    python3 -m unittest scripts.tests.test_pilot_capacity_snapshot -v

Every test uses a fixed clock and synthetic host samples. No host, database,
thread pool or network is touched except the short-lived fake producer used to
prove that in-request reads never start a competing sample.
"""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import pilot_capacity_snapshot as capacity  # noqa: E402

NOW = 1_800_000_000.0
CONFIG = capacity.CapacityConfig(
    snapshot_ttl_seconds=30.0,
    sample_interval_seconds=10.0,
)


def host_sample(**overrides: object) -> capacity.HostSample:
    values: dict[str, object] = {
        "cpu_pct": 20.0,
        "cpu_cores": 4,
        "ram_total_gb": 16.0,
        "ram_used_gb": 6.0,
        "ram_free_gb": 10.0,
        "disk_total_gb": 100.0,
        "disk_used_gb": 50.0,
        "disk_available_gb": 50.0,
    }
    values.update(overrides)
    return capacity.HostSample(**values)  # type: ignore[arg-type]


def store_with(sample: capacity.HostSample | None = None) -> capacity.CapacityStore:
    store = capacity.CapacityStore(CONFIG, clock=lambda: NOW)
    if sample is not None:
        store.publish(sample, sampled_at=NOW)
    return store


class SharedDecisionTests(unittest.TestCase):
    def test_missing_snapshot_pauses_and_operator_names_the_same_reason(self) -> None:
        service = capacity.PilotCapacity(store_with())
        decision = service.signup_decision("free", now=NOW)
        status = service.operator_status(now=NOW)

        self.assertFalse(decision.allowed)
        self.assertEqual(decision.status_code, 503)
        self.assertEqual(decision.reason, capacity.MEASUREMENT_UNAVAILABLE)
        self.assertIsNone(decision.sample_age_seconds)
        self.assertEqual(status["decision"], capacity.PAUSED)
        self.assertEqual(status["reason"], capacity.MEASUREMENT_UNAVAILABLE)
        self.assertIsNone(status["sample_age_seconds"])
        self.assertIsNone(status["server"])

    def test_fresh_snapshot_allows_and_both_consumers_agree_on_age(self) -> None:
        store = store_with(host_sample())
        service = capacity.PilotCapacity(store)
        decision = service.signup_decision("free", now=NOW + 2.0)
        status = service.operator_status(now=NOW + 2.0)

        self.assertTrue(decision.allowed, decision.reason)
        self.assertEqual(decision.sample_age_seconds, 2.0)
        self.assertEqual(status["decision"], capacity.ALLOWED)
        self.assertEqual(status["sample_age_seconds"], decision.sample_age_seconds)
        self.assertEqual(status["source"], "shared_snapshot")

    def test_fractional_sample_age_agrees_everywhere(self) -> None:
        store = store_with(host_sample())
        service = capacity.PilotCapacity(store)
        decision = service.signup_decision("free", now=NOW + 2.345)
        status = service.operator_status(now=NOW + 2.345)
        self.assertEqual(decision.sample_age_seconds, 2.35)
        self.assertEqual(status["sample_age_seconds"], 2.35)

    def test_snapshot_is_fresh_through_the_ttl_boundary(self) -> None:
        service = capacity.PilotCapacity(store_with(host_sample()))
        self.assertTrue(service.signup_decision("free", now=NOW + 30.0).allowed)
        self.assertFalse(service.signup_decision("free", now=NOW + 30.001).allowed)

    def test_stale_snapshot_pauses_but_keeps_the_last_sample_for_operators(self) -> None:
        service = capacity.PilotCapacity(store_with(host_sample()))
        decision = service.signup_decision("shared", now=NOW + 31.0)
        status = service.operator_status(now=NOW + 31.0)

        self.assertFalse(decision.allowed)
        self.assertEqual(decision.reason, capacity.MEASUREMENT_UNAVAILABLE)
        self.assertEqual(decision.sample_age_seconds, 31.0)
        self.assertEqual(status["decision"], capacity.PAUSED)
        self.assertEqual(status["sample_age_seconds"], 31.0)
        self.assertIsNotNone(status["server"])
        self.assertEqual(status["server"]["cpu_usage_pct"], 20.0)

    def test_private_cloud_is_not_gated_by_pilot_capacity(self) -> None:
        service = capacity.PilotCapacity(store_with())
        decision = service.signup_decision("private-cloud", now=NOW)
        self.assertTrue(decision.allowed)
        self.assertEqual(decision.reason, "plan_not_gated")


class PressureAndEstimateTests(unittest.TestCase):
    def test_each_threshold_has_a_distinct_low_cardinality_reason(self) -> None:
        cases = (
            ({"cpu_pct": 80.0}, capacity.CPU_PRESSURE),
            ({"ram_used_gb": 13.6}, capacity.RAM_PRESSURE),
            ({"disk_used_gb": 90.0}, capacity.DISK_PRESSURE),
        )
        for overrides, reason in cases:
            with self.subTest(reason=reason):
                store = store_with(host_sample(**overrides))
                decision = capacity.PilotCapacity(store).signup_decision(
                    "free", now=NOW
                )
                self.assertFalse(decision.allowed)
                self.assertEqual(decision.reason, reason)
                self.assertEqual(decision.body["reason"], reason)
                self.assertEqual(decision.capacity_health, capacity.CRITICAL)

    def test_simultaneous_pressure_keeps_only_known_reason_codes(self) -> None:
        store = store_with(
            host_sample(cpu_pct=95.0, ram_used_gb=15.0, disk_used_gb=99.0)
        )
        decision = capacity.PilotCapacity(store).signup_decision("free", now=NOW)
        self.assertEqual(
            decision.body["reasons"],
            [capacity.CPU_PRESSURE, capacity.RAM_PRESSURE, capacity.DISK_PRESSURE],
        )
        self.assertTrue(set(decision.body["reasons"]).issubset(set(capacity.REASONS)))

    def test_slots_are_a_provisioning_estimate_not_a_user_count(self) -> None:
        store = store_with(host_sample())
        load = capacity.ObservedLoad(
            active_free_accounts=4,
            active_shared_accounts=2,
            admitted_active_sessions=9,
            admitted_editors=3,
            admitted_ai_turns=5,
        )
        status = capacity.PilotCapacity(store).operator_status(now=NOW, load=load)
        saas = status["saas_capacity"]

        self.assertEqual(saas["unit"], "provisioning_estimate")
        self.assertFalse(saas["measured"])
        self.assertEqual(saas["raw_free_slots"], 56)
        self.assertEqual(saas["raw_shared_slots"], 14)
        self.assertEqual(saas["available_free_slots"], 52)
        self.assertEqual(saas["available_shared_slots"], 12)
        self.assertEqual(status["observed_load"]["admitted_active_sessions"], 9)
        self.assertIn("do not become concurrent-user capacity", status["observed_load"]["note"])

    def test_admitted_sessions_editors_and_ai_turns_do_not_change_slots(self) -> None:
        store = store_with(host_sample())
        service = capacity.PilotCapacity(store)
        base = capacity.ObservedLoad(active_free_accounts=4, active_shared_accounts=2)
        noisy = capacity.ObservedLoad(
            active_free_accounts=4,
            active_shared_accounts=2,
            admitted_active_sessions=100,
            admitted_editors=100,
            admitted_ai_turns=100,
        )
        first = service.operator_status(now=NOW, load=base)["saas_capacity"]
        second = service.operator_status(now=NOW, load=noisy)["saas_capacity"]
        self.assertEqual(first["available_free_slots"], second["available_free_slots"])
        self.assertEqual(first["available_shared_slots"], second["available_shared_slots"])

    def test_overload_pauses_new_work_and_a_fresh_assessment_resumes_it(self) -> None:
        store = store_with(host_sample(cpu_pct=95.0))
        service = capacity.PilotCapacity(store)
        denied = service.signup_decision("free", now=NOW)
        self.assertFalse(denied.allowed)
        self.assertEqual(denied.body["retry_after_seconds"], capacity.RETRY_AFTER_SECONDS)
        self.assertIn("unaffected", service.operator_status(now=NOW)["existing_work"])

        store.publish(host_sample(cpu_pct=10.0), sampled_at=NOW + 1.0)
        allowed = service.signup_decision("free", now=NOW + 2.0)
        self.assertTrue(allowed.allowed, allowed.reason)
        self.assertEqual(allowed.sample_age_seconds, 1.0)


class ProducerTests(unittest.TestCase):
    def test_in_request_reads_never_start_a_competing_sample(self) -> None:
        class DelayedSampler:
            def __init__(self) -> None:
                self.calls = 0
                self.entered = threading.Event()
                self.release = threading.Event()

            def __call__(self) -> capacity.HostSample:
                self.calls += 1
                self.entered.set()
                self.release.wait(2.0)
                return host_sample()

        sampler = DelayedSampler()
        store = capacity.CapacityStore(CONFIG, clock=lambda: NOW)
        service = capacity.PilotCapacity(store)
        producer = capacity.CapacityProducer(
            store, sampler, interval_seconds=60.0, clock=lambda: NOW
        )

        for _ in range(10):
            service.signup_decision("free", now=NOW)
            service.operator_status(now=NOW)
        self.assertEqual(sampler.calls, 0)

        self.assertTrue(producer.start())
        self.assertTrue(sampler.entered.wait(2.0))
        self.assertFalse(producer.start(), "a second start must not spawn a second sampler")

        for _ in range(10):
            service.signup_decision("free", now=NOW)
            service.operator_status(now=NOW)
        self.assertEqual(sampler.calls, 1)

        sampler.release.set()
        producer.stop()
        self.assertEqual(sampler.calls, 1)
        self.assertEqual(producer.samples, 1)
        self.assertTrue(service.signup_decision("free", now=NOW).allowed)

    def test_one_failed_sample_keeps_the_previous_snapshot_until_ttl(self) -> None:
        store = store_with(host_sample())
        store.record_failure("synthetic sampler failure")
        service = capacity.PilotCapacity(store)

        fresh = store.latest(NOW + 1.0)
        self.assertTrue(fresh.signups_allowed)
        self.assertEqual(fresh.last_sample_error, "synthetic sampler failure")
        self.assertTrue(service.signup_decision("free", now=NOW + 1.0).allowed)
        self.assertFalse(service.signup_decision("free", now=NOW + 31.0).allowed)

    def test_a_good_sample_clears_the_failure_and_resumes(self) -> None:
        store = store_with(host_sample())
        store.record_failure("synthetic sampler failure")
        producer = capacity.CapacityProducer(
            store, lambda: host_sample(cpu_pct=10.0), clock=lambda: NOW + 1.0
        )
        self.assertTrue(producer.sample_once())
        view = store.latest(NOW + 1.0)
        self.assertTrue(view.signups_allowed)
        self.assertIsNone(view.last_sample_error)

    def test_a_bad_sampler_does_not_kill_the_producer(self) -> None:
        calls = 0

        def sampler() -> capacity.HostSample:
            nonlocal calls
            calls += 1
            if calls == 1:
                raise capacity.CapacitySampleError("first sample failed")
            return host_sample()

        store = capacity.CapacityStore(CONFIG, clock=lambda: NOW)
        producer = capacity.CapacityProducer(store, sampler, clock=lambda: NOW)
        self.assertFalse(producer.sample_once())
        self.assertEqual(store.failed_samples, 1)
        self.assertTrue(producer.sample_once())
        self.assertEqual(producer.samples, 1)
        self.assertTrue(store.latest(NOW).signups_allowed)


class SerializationAndConfigTests(unittest.TestCase):
    def test_snapshot_round_trips_without_losing_the_decision(self) -> None:
        store = store_with(host_sample())
        original = store.latest(NOW).snapshot
        assert original is not None
        restored = capacity.CapacitySnapshot.from_dict(original.to_dict())
        self.assertEqual(restored.decision, original.decision)
        self.assertEqual(restored.reasons, original.reasons)
        self.assertEqual(restored.sample.cpu_pct, original.sample.cpu_pct)
        self.assertEqual(
            restored.provisioning.available_free_slots,
            original.provisioning.available_free_slots,
        )

    def test_partial_or_error_samples_are_rejected(self) -> None:
        with self.assertRaises(capacity.CapacitySampleError):
            capacity.HostSample.from_mapping({"cpu_pct": 10.0})
        with self.assertRaises(capacity.CapacitySampleError):
            capacity.HostSample.from_mapping({"sampler_error": "host probe failed"})
        with self.assertRaises(capacity.CapacitySampleError):
            capacity.HostSample.from_mapping(
                {
                    "cpu_pct": 10.0,
                    "ram_total_gb": 16.0,
                    "ram_used_gb": 20.0,
                    "ram_free_gb": 1.0,
                    "disk_total_gb": 100.0,
                    "disk_used_gb": 50.0,
                }
            )

    def test_invalid_thresholds_are_rejected_not_silently_disabled(self) -> None:
        with self.assertRaises(capacity.CapacityError):
            capacity.CapacityConfig(cpu_pause_threshold=101.0)
        with self.assertRaises(capacity.CapacityError):
            capacity.CapacityConfig(snapshot_ttl_seconds=5.0, sample_interval_seconds=10.0)

    def test_env_thresholds_fall_back_when_malformed(self) -> None:
        config = capacity.CapacityConfig.from_env(
            {
                "SAAS_CPU_PAUSE_THRESHOLD": "nope",
                "SAAS_RAM_PAUSE_THRESHOLD": "101",
                "SAAS_DISK_PAUSE_THRESHOLD": "77.5",
                "SAAS_CAPACITY_SNAPSHOT_TTL_SECONDS": "1",
            }
        )
        self.assertEqual(config.cpu_pause_threshold, capacity.CPU_PAUSE_THRESHOLD)
        self.assertEqual(config.ram_pause_threshold, capacity.RAM_PAUSE_THRESHOLD)
        self.assertEqual(config.disk_pause_threshold, 77.5)
        self.assertEqual(config.snapshot_ttl_seconds, capacity.SNAPSHOT_TTL_SECONDS)

    def test_env_ttl_shorter_than_the_interval_stays_usable(self) -> None:
        config = capacity.CapacityConfig.from_env(
            {
                "SAAS_CAPACITY_SAMPLE_INTERVAL_SECONDS": "120",
                "SAAS_CAPACITY_SNAPSHOT_TTL_SECONDS": "10",
            }
        )
        self.assertGreaterEqual(config.snapshot_ttl_seconds, config.sample_interval_seconds)
        self.assertEqual(config.problems(), [])

    def test_self_test_passes(self) -> None:
        self.assertEqual(capacity.self_test(), 0)


class CliTests(unittest.TestCase):
    def _run(self, argv: list[str]) -> tuple[int, str, str]:
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = capacity.main(argv)
        return code, stdout.getvalue(), stderr.getvalue()

    def test_sample_status_and_decide_use_the_same_artifact(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            host = root / "host.json"
            snapshot = root / "snapshot.json"
            host.write_text(
                json.dumps(
                    {
                        "cpu_pct": 20.0,
                        "cpu_cores": 4,
                        "ram_total_gb": 16.0,
                        "ram_used_gb": 6.0,
                        "ram_free_gb": 10.0,
                        "disk_total_gb": 100.0,
                        "disk_used_gb": 50.0,
                    }
                ),
                encoding="utf-8",
            )
            code, out, _ = self._run(
                ["sample", "--input", str(host), "--out", str(snapshot), "--now", str(NOW)]
            )
            self.assertEqual(code, 0, out)
            self.assertTrue(snapshot.is_file())

            code, out, _ = self._run(
                ["status", "--snapshot", str(snapshot), "--now", str(NOW + 2.0), "--json"]
            )
            self.assertEqual(code, 0, out)
            status = json.loads(out)
            self.assertEqual(status["decision"], capacity.ALLOWED)
            self.assertEqual(status["sample_age_seconds"], 2.0)

            code, out, _ = self._run(
                ["decide", "--snapshot", str(snapshot), "--now", str(NOW + 2.0), "--json"]
            )
            self.assertEqual(code, 0, out)
            decision = json.loads(out)
            self.assertTrue(decision["allowed"])
            self.assertEqual(decision["sample_age_seconds"], status["sample_age_seconds"])

            code, _, _ = self._run(
                ["decide", "--snapshot", str(snapshot), "--now", str(NOW + 31.0)]
            )
            self.assertEqual(code, 1)

    def test_unusable_input_returns_exit_2(self) -> None:
        code, _, err = self._run(["status", "--snapshot", "/does/not/exist.json"])
        self.assertEqual(code, 2)
        self.assertIn("cannot read", err)


if __name__ == "__main__":
    unittest.main()
