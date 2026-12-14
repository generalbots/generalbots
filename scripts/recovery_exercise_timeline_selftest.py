#!/usr/bin/env python3
"""Offline acceptance checks for recovery-exercise timelines (#3776).

An exercise from another day, a recovery point after readiness, or an objective
approved after the exercise started must fail. Equality at the objectives and a
genuine zero-loss marker (equality at the outage) must still pass.
"""

from __future__ import annotations

import copy
import json
from typing import Any, Callable

from recovery_exercise_eval import evaluate
from recovery_exercise_report import render_report

Check = Callable[[bool, str], None]
Mutator = Callable[[dict], Any]


def _timeline(objectives: dict, exercise: dict, mutator: Mutator) -> tuple[dict, dict]:
    data = copy.deepcopy(exercise)
    mutator(data)
    return data, evaluate(objectives, data)


def timeline_self_test(objectives: dict, exercise: dict, check: Check) -> None:
    """Run the #3776 rows against independent copies of the clean exercise."""

    def previous_day(entry: dict) -> None:
        entry["workflows"][0]["ready_at"] = "2026-11-30T23:59:00Z"
        for step in entry["workflows"][0]["trace"]:
            step["at"] = step["at"].replace("2026-12-01", "2026-11-30")

    rejected, measured = _timeline(objectives, exercise, previous_day)
    check(
        any("trace_outside_recovery" in item for item in measured["failures"]),
        "a previous-day trace must be rejected as trace_outside_recovery",
    )
    check(
        measured["workflows"][0]["rto_seconds"] is None,
        "a rejected RTO must never be reported as zero",
    )
    check(
        measured["workflows"][0]["rpo_seconds"] == 120.0,
        "a valid RPO must survive a rejected RTO",
    )
    check(
        measured["workflows"][1]["rto_seconds"] == 2280.0,
        "the other workflow must keep its measurement",
    )

    row3, measured = _timeline(
        objectives,
        exercise,
        lambda entry: entry["workflows"][0].__setitem__(
            "newest_recoverable_at", "2026-12-01T00:39:00Z"
        ),
    )
    check(
        any("invalid_recovery_point" in item for item in measured["failures"]),
        "a recovery point after readiness must be rejected as invalid_recovery_point",
    )
    check(
        measured["workflows"][0]["rpo_seconds"] is None,
        "a rejected RPO must never be reported as zero",
    )
    check(
        measured["workflows"][0]["rto_seconds"] == 2100.0,
        "a valid RTO must survive a rejected RPO",
    )
    rendered = render_report(objectives, row3, measured)
    check(
        "invalid_recovery_point" in rendered and "| 0s |" not in rendered,
        "rejected evidence must stay visible in the Markdown report",
    )
    payload = json.dumps(measured)
    check(
        '"rpo_state": "invalid"' in payload
        and '"rpo_reason": "invalid_recovery_point"' in payload
        and '"rto_seconds": 2100.0' in payload,
        "a rejected RPO must keep the valid RTO and name its reason in JSON",
    )

    def out_of_order(entry: dict) -> None:
        entry["workflows"][0]["trace"][0]["at"] = "2026-12-01T00:21:00Z"

    disordered, measured = _timeline(objectives, exercise, out_of_order)
    check(
        any("chronological" in item for item in measured["failures"]),
        "an out-of-order trace must be rejected",
    )
    check(
        measured["workflows"][0]["rto_seconds"] is None,
        "an out-of-order trace must not produce an RTO",
    )

    late = copy.deepcopy(objectives)
    late["approved_at"] = "2026-12-02T00:00:00Z"
    check(
        any("retrospective" in item for item in evaluate(late, exercise)["failures"]),
        "an objective approved after the exercise started must be rejected",
    )

    zero_loss, measured = _timeline(
        objectives,
        exercise,
        lambda entry: entry["workflows"][0].__setitem__(
            "newest_recoverable_at", "2026-12-01T00:00:00Z"
        ),
    )
    check(
        measured["failures"] == []
        and measured["workflows"][0]["rpo_seconds"] == 0.0,
        "equality at the outage is a genuine zero-loss measurement",
    )
    check(
        render_report(objectives, zero_loss, measured).count("| 0s | 300s | PASS |") == 1,
        "a genuine zero-loss row must be distinguishable from rejected evidence",
    )

    def at_limits(entry: dict) -> None:
        entry["workflows"][0]["ready_at"] = "2026-12-01T01:00:00Z"
        entry["workflows"][0]["newest_recoverable_at"] = "2026-11-30T23:55:00Z"

    limits, measured = _timeline(objectives, exercise, at_limits)
    check(
        measured["failures"] == []
        and measured["workflows"][0]["rto_met"] is True
        and measured["workflows"][0]["rpo_met"] is True,
        "equality at both objectives must pass",
    )

    def one_second_beyond(entry: dict) -> None:
        entry["workflows"][0]["ready_at"] = "2026-12-01T01:00:01Z"
        entry["workflows"][0]["newest_recoverable_at"] = "2026-11-30T23:54:59Z"

    beyond, measured = _timeline(objectives, exercise, one_second_beyond)
    check(
        any("missed its RTO" in item for item in measured["failures"]),
        "one second beyond the RTO must be a measured miss",
    )
    check(
        any("missed its RPO" in item for item in measured["failures"]),
        "one second beyond the RPO must be a measured miss",
    )
    check(
        "| 3601s | 3600s | 301s | 300s | FAIL |" in render_report(objectives, beyond, measured),
        "a one-second miss must stay visible in the Markdown report",
    )

    def equivalent_offsets(entry: dict) -> None:
        entry["outage_started_at"] = "2026-11-30T19:00:00-05:00"
        entry["started_at"] = "2026-12-01T05:05:00+05:00"
        entry["service_restored_at"] = "2026-11-30T19:40:00-05:00"
        entry["workflows"][0]["ready_at"] = "2026-11-30T19:35:00-05:00"
        entry["workflows"][0]["newest_recoverable_at"] = "2026-11-30T18:58:00-05:00"

    offsets, measured = _timeline(objectives, exercise, equivalent_offsets)
    check(
        measured["failures"] == []
        and measured["elapsed_service_seconds"] == 2400
        and measured["workflows"][0]["rto_seconds"] == 2100.0
        and measured["workflows"][0]["rpo_seconds"] == 120.0,
        "equivalent timezone offsets must measure the same timeline",
    )
