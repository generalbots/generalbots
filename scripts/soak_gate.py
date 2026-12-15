#!/usr/bin/env python3
"""Soak and smoke gate for one node's vertical envelope (#3283).

The gate evaluates a **sample series** taken from the running server. Two
producers write that series:

* ``--collect`` polls an authenticated deployment for ``--duration`` seconds and
  writes the JSON series itself (``/ready``, ``/api/database/pool-budget``, plus
  RSS and file descriptors from ``/proc`` when ``--pid`` is supplied);
* a committed sample file, so a result can be re-checked byte-for-byte without
  the machine it was taken on.

Every criterion is a number, printed with what it measured and the bound it had
to stay inside. A criterion with no data is reported ``SKIP``, never ``PASS``:
a shared CI runner has no server and must not claim a soak it never ran.

Criteria
--------
``ready_status``      every sample after the first reports ``status: ok``.
``db_refusals``       ``refusals``/``checkout_failures`` never increase.
``db_capacity``       ``peak_tenant_connections`` stays inside ``tenant_capacity``
                      and ``tenant_pools`` inside ``max_tenant_pools``.
``llm_refusals``      ``llm_admission.refused_total`` never increases.
``llm_drained``       the last sample has no active or queued local generation.
``memory_drained``    the last sample has no active or queued upload/import.
``office_reservations`` admitted estimated heap stays within the shared ceiling
                       throughout the series and returns to zero after drain.
``rss_growth``        last-window median versus first-window median ≤ 5 %.
``rss_trend``         least-squares slope projected over the run ≤ 5 %.
``fd_growth``         last minus first file descriptor count ≤ 32.

Usage
-----
    # 60 s smoke against a local deployment
    python3 scripts/soak_gate.py --collect --base http://localhost:8080 \\
        --token "$GB_TOKEN" --pid "$(pgrep -f 'botserver --noconsole' | head -1)" \\
        --duration 60 --interval 2 --out /tmp/smoke.json

    # 60 min soak, then evaluate the committed series
    python3 scripts/soak_gate.py --sample /tmp/soak.json
    python3 scripts/soak_gate.py --sample /tmp/soak.json --json
    python3 scripts/soak_gate.py --self-test

Exit codes: 0 every criterion passed or skipped, 1 a criterion failed, 2 the
series is unusable (too few samples, unreadable, no successful poll).
"""

from __future__ import annotations

import argparse
import json
import math
import os
import statistics
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

RSS_GROWTH_MAX_PCT = 5.0
RSS_TREND_MAX_PCT = 5.0
FD_GROWTH_MAX = 32
DEFAULT_MIN_SAMPLES = 12
SMOKE_MIN_SAMPLES = 3
MEASUREMENT_MODES = frozenset({"measured", "simulated"})

# #3715 — a capacity claim must name the population it actually exercised.
# These are minimum declarations, not a promise that the run passed. A run
# with fewer subjects can still be useful for smoke testing, but it cannot be
# reported as one of the four SaaS workload profiles.
WORKLOAD_PROFILES = {
    "A": {"registered_accounts": 10_000},
    "B": {"established_sessions": 10_000},
    "C": {"established_sessions": 10_000, "active_editors": 2_000},
    "D": {"active_editors": 10_000},
}
WORKLOAD_FIELDS = (
    "registered_accounts", "established_sessions", "active_editors",
    "edits_per_second", "hottest_document_bytes",
)


def _fetch(url: str, token: str, timeout: float = 10.0) -> dict[str, Any]:
    request = urllib.request.Request(url, headers={"Authorization": f"Bearer {token}"})
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return json.loads(response.read().decode("utf-8"))


def _proc_metrics(pid: int) -> tuple[int | None, int | None]:
    """Resident set in KiB and open descriptors, or None when unreadable."""
    try:
        status = Path(f"/proc/{pid}/status").read_text(encoding="utf-8")
    except OSError:
        return None, None
    rss = None
    for line in status.splitlines():
        if line.startswith("VmRSS:"):
            parts = line.split()
            if len(parts) >= 2 and parts[1].isdigit():
                rss = int(parts[1])
    try:
        fds = len(os.listdir(f"/proc/{pid}/fd"))
    except OSError:
        fds = None
    return rss, fds


def collect(base: str, token: str, duration: float, interval: float,
            pid: int | None, profile: str) -> dict[str, Any]:
    """Poll the deployment and return the sample series."""
    base = base.rstrip("/")
    samples: list[dict[str, Any]] = []
    started = time.monotonic()
    failures = 0
    while True:
        elapsed = time.monotonic() - started
        sample: dict[str, Any] = {"t_s": round(elapsed, 1)}
        try:
            sample["ready"] = _fetch(f"{base}/ready", token)
            sample["budget"] = _fetch(f"{base}/api/database/pool-budget", token)
        except (urllib.error.URLError, ValueError, TimeoutError) as error:
            failures += 1
            sample["error"] = type(error).__name__
        else:
            if pid is not None:
                rss, fds = _proc_metrics(pid)
                sample["rss_kb"] = rss
                sample["fds"] = fds
            samples.append(sample)
            print(f"[soak] {sample['t_s']:.0f}s sample {len(samples)}", file=sys.stderr)
        if duration <= 0 or elapsed >= duration:
            break
        time.sleep(max(interval, 0.2))
    if not samples:
        raise SystemExit("soak: no successful poll; check --base, --token and the server")
    if failures > len(samples):
        raise SystemExit(f"soak: {failures} failed polls against {len(samples)} good ones")
    return {
        "issue": 3283,
        "profile": profile,
        "measurement_mode": "measured",
        "interval_s": interval,
        "duration_s": duration,
        "pid": pid,
        "failures": failures,
        "samples": samples,
    }


def _window(values: list[float], first: bool) -> list[float]:
    size = max(len(values) // 10, 1)
    return values[:size] if first else values[-size:]


def _slope(points: list[tuple[float, float]]) -> float:
    """Least-squares slope in units per second."""
    if len(points) < 2:
        return 0.0
    mean_x = sum(x for x, _ in points) / len(points)
    mean_y = sum(y for _, y in points) / len(points)
    denominator = sum((x - mean_x) ** 2 for x, _ in points)
    if denominator == 0:
        return 0.0
    return sum((x - mean_x) * (y - mean_y) for x, y in points) / denominator


def _criterion(name: str, status: str, observed: str, limit: str) -> dict[str, str]:
    return {"name": name, "status": status, "observed": observed, "limit": limit}


def workload_criterion(series: dict[str, Any]) -> dict[str, str]:
    """Require a declared population before a soak can support a claim."""
    workload = series.get("workload") or {}
    profile = str(series.get("workload_profile") or workload.get("profile") or "")
    required = WORKLOAD_PROFILES.get(profile)
    if not required:
        return _criterion(
            "workload_contract", "FAIL", "profile is missing or unknown",
            "profile A/B/C/D plus population and edit-rate fields",
        )
    missing = [name for name in WORKLOAD_FIELDS if name not in workload]
    if missing:
        return _criterion(
            "workload_contract", "FAIL", "missing " + ", ".join(missing),
            "registered accounts, sessions, active editors, edits/sec and hottest document",
        )
    invalid = [
        name for name in WORKLOAD_FIELDS
        if isinstance(workload.get(name), bool)
        or not isinstance(workload.get(name), (int, float))
        or not math.isfinite(float(workload.get(name)))
        or workload.get(name) < 0
    ]
    if invalid:
        return _criterion(
            "workload_contract", "FAIL", "invalid " + ", ".join(invalid),
            "all workload measurements are finite non-negative numbers",
        )
    undersized = [
        f"{name}={workload[name]} < {minimum}"
        for name, minimum in required.items()
        if workload[name] < minimum
    ]
    if undersized:
        return _criterion(
            "workload_contract", "FAIL", "; ".join(undersized),
            f"profile {profile} reaches its declared population",
        )
    return _criterion(
        "workload_contract", "PASS",
        f"profile {profile}: {workload['established_sessions']} sessions, "
        f"{workload['active_editors']} active editors, {workload['edits_per_second']} edits/sec",
        "population dimensions are recorded separately from registered accounts",
    )


def evaluate(series: dict[str, Any], min_samples: int = DEFAULT_MIN_SAMPLES) -> dict[str, Any]:
    """Apply every criterion to a sample series."""
    samples = series.get("samples") or []
    measurement_mode = series.get("measurement_mode", "simulated")
    if measurement_mode not in MEASUREMENT_MODES:
        return {
            "ok": False,
            "claim_ready": False,
            "measurement_mode": measurement_mode,
            "unverified": True,
            "skipped": [],
            "unusable": f"invalid measurement_mode {measurement_mode!r}; expected measured or simulated",
            "profile": series.get("profile"),
            "criteria": [],
        }
    if len(samples) < min_samples:
        return {"ok": False, "unusable": f"{len(samples)} samples, need {min_samples}", "criteria": []}

    criteria: list[dict[str, str]] = []
    criteria.append(workload_criterion(series))
    last = samples[-1]
    ready = last.get("ready") or {}
    budget = last.get("budget") or {}

    bad_status = [s["t_s"] for s in samples[1:] if ((s.get("ready") or {}).get("status") != "ok")]
    if bad_status:
        status_observed = f"{len(bad_status)} samples not ok (first at {bad_status[0]}s)"
    else:
        status_observed = f"all {len(samples) - 1} samples ok"
    criteria.append(_criterion(
        "ready_status", "PASS" if not bad_status else "FAIL", status_observed,
        "every sample after the first reports status ok",
    ))

    poll_failures = int(series.get("failures", 0) or 0)
    criteria.append(_criterion(
        "poll_errors", "PASS" if poll_failures == 0 else "FAIL",
        f"{poll_failures} failed live polls",
        "no /ready or /api/database/pool-budget poll fails",
    ))

    first_budget = (samples[0].get("budget") or {})
    refusals = (budget.get("refusals", 0) or 0) - (first_budget.get("refusals", 0) or 0)
    failures = (budget.get("checkout_failures", 0) or 0) - (first_budget.get("checkout_failures", 0) or 0)
    criteria.append(_criterion(
        "db_refusals", "PASS" if refusals <= 0 and failures <= 0 else "FAIL",
        f"refusals +{refusals}, checkout_failures +{failures}",
        "no connection-budget refusal and no checkout failure",
    ))

    capacity = budget.get("tenant_capacity")
    overflow = [
        s["t_s"] for s in samples
        if capacity is not None
        and ((s.get("budget") or {}).get("peak_tenant_connections") or 0) > capacity
    ]
    pool_overflow = [
        s["t_s"] for s in samples
        if (s.get("budget") or {}).get("max_tenant_pools") is not None
        and ((s.get("budget") or {}).get("tenant_pools") or 0)
        > (s.get("budget") or {}).get("max_tenant_pools", 0)
    ]
    criteria.append(_criterion(
        "db_capacity", "SKIP" if capacity is None else ("PASS" if not overflow and not pool_overflow else "FAIL"),
        f"peak {budget.get('peak_tenant_connections')} of {capacity} connections, "
        f"{budget.get('tenant_pools')} of {budget.get('max_tenant_pools')} pools",
        "peak_tenant_connections <= tenant_capacity and tenant_pools <= max_tenant_pools",
    ))

    llm_last = ((ready.get("llm_admission") or {}).get("refused_total"))
    llm_first = (((samples[0].get("ready") or {}).get("llm_admission") or {}).get("refused_total"))
    llm_refusals = "SKIP"
    llm_observed = "no llm_admission block"
    if llm_last is not None and llm_first is not None:
        delta = llm_last - llm_first
        llm_refusals = "PASS" if delta <= 0 else "FAIL"
        llm_observed = f"refused_total +{delta}"
    criteria.append(_criterion(
        "llm_refusals", llm_refusals, llm_observed,
        "llm_admission.refused_total does not increase",
    ))

    llm = ready.get("llm_admission") or {}
    active = sum((llm.get(key) or {}).get("active", 0) for key in ("interactive", "agent"))
    queued = sum((llm.get(key) or {}).get("queued", 0) for key in ("interactive", "agent"))
    criteria.append(_criterion(
        "llm_drained", "SKIP" if not llm else ("PASS" if active == 0 and queued == 0 else "FAIL"),
        f"active {active}, queued {queued} in the last sample",
        "no local generation is running or waiting when the run ends",
    ))

    admission = ready.get("admission") or {}
    busy = sum(admission.get("active") or [])
    waiting = sum(admission.get("queued") or [])
    criteria.append(_criterion(
        "memory_drained", "SKIP" if not admission else ("PASS" if busy == 0 and waiting == 0 else "FAIL"),
        f"active {busy}, queued {waiting} import/upload classes",
        "no import/upload holds a slot when the run ends",
    ))
    gates = [(s.get("ready") or {}).get("admission") or {} for s in samples]
    reserved = [(gate.get("reserved_peak_bytes"), gate.get("request_budget_bytes")) for gate in gates]
    has_reservations = all(type(used) is int and type(limit) is int for used, limit in reserved)
    reservation_verdict = "SKIP"
    reservation_observed = "reservation or budget metrics missing from one or more samples"
    if has_reservations:
        peak = max(used for used, _ in reserved)
        final_reserved = reserved[-1][0]
        exceeded = sum(not 0 <= used <= limit for used, limit in reserved)
        reservation_verdict = "PASS" if exceeded == 0 and final_reserved == 0 else "FAIL"
        reservation_observed = f"peak estimate {peak} bytes; final {final_reserved} bytes; {exceeded} over-budget samples"
    criteria.append(_criterion(
        "office_reservations", reservation_verdict, reservation_observed,
        "estimated reservations stay within the shared admission budget and release after drain",
    ))

    rss = [(s.get("t_s", 0.0), float(s["rss_kb"])) for s in samples if s.get("rss_kb")]
    if len(rss) >= 2:
        first = statistics.median(_window([value for _, value in rss], first=True))
        final = statistics.median(_window([value for _, value in rss], first=False))
        growth = (final - first) / first * 100 if first else 0.0
        criteria.append(_criterion(
            "rss_growth", "PASS" if growth <= RSS_GROWTH_MAX_PCT else "FAIL",
            f"first-window {first / 1024:.0f} MiB, last-window {final / 1024:.0f} MiB ({growth:+.1f} %)",
            f"last-window median <= first-window median + {RSS_GROWTH_MAX_PCT} %",
        ))
        projected = _slope(rss) * rss[-1][0] / first * 100 if rss[-1][0] else 0.0
        criteria.append(_criterion(
            "rss_trend", "PASS" if projected <= RSS_TREND_MAX_PCT else "FAIL",
            f"least-squares projection over the run {projected:+.1f} %",
            f"projected growth <= {RSS_TREND_MAX_PCT} % (no monotonic climb)",
        ))
    else:
        criteria.append(_criterion("rss_growth", "SKIP", "no rss_kb in the series", "--pid not supplied"))
        criteria.append(_criterion("rss_trend", "SKIP", "no rss_kb in the series", "--pid not supplied"))

    fds = [(s.get("t_s", 0.0), float(s["fds"])) for s in samples if s.get("fds")]
    if len(fds) >= 2:
        delta = fds[-1][1] - fds[0][1]
        criteria.append(_criterion(
            "fd_growth", "PASS" if delta <= FD_GROWTH_MAX else "FAIL",
            f"{fds[0][1]:.0f} -> {fds[-1][1]:.0f} descriptors ({delta:+.0f})",
            f"last minus first <= {FD_GROWTH_MAX}",
        ))
    else:
        criteria.append(_criterion("fd_growth", "SKIP", "no fds in the series", "--pid not supplied"))

    ok = all(entry["status"] != "FAIL" for entry in criteria)
    # An offline/self-test series can exercise the evaluator without proving a
    # deployment capacity claim. Keep `ok` useful for CI's structural guard,
    # but expose the distinction explicitly so callers cannot mistake a
    # skipped RSS/fd soak for measured capacity.
    measured = measurement_mode == "measured"
    skipped = [entry["name"] for entry in criteria if entry["status"] == "SKIP"]
    return {
        "ok": ok,
        "claim_ready": bool(ok and measured and not skipped),
        "measurement_mode": measurement_mode,
        "unverified": not measured or bool(skipped),
        "skipped": skipped,
        "unusable": None,
        "profile": series.get("profile"),
        "criteria": criteria,
        "first_failure": first_failure(samples),
    }


def first_failure(samples: list[dict[str, Any]]) -> dict[str, Any] | None:
    """The earliest sample at which a per-sample bound was crossed."""
    base = samples[0].get("budget") or {}
    base_llm = (samples[0].get("ready") or {}).get("llm_admission") or {}
    for sample in samples[1:]:
        ready = sample.get("ready") or {}
        budget = sample.get("budget") or {}
        checks = [
            (ready.get("status") != "ok", "ready_status"),
            (budget.get("tenant_capacity") is not None
             and (budget.get("peak_tenant_connections") or 0) > budget["tenant_capacity"],
             "db_capacity"),
            (budget.get("max_tenant_pools") is not None
             and (budget.get("tenant_pools") or 0) > budget["max_tenant_pools"],
             "db_capacity"),
            ((budget.get("refusals") or 0) > (base.get("refusals") or 0), "db_refusals"),
            ((budget.get("checkout_failures") or 0) > (base.get("checkout_failures") or 0),
             "db_refusals"),
            (((ready.get("llm_admission") or {}).get("refused_total") or 0)
             > (base_llm.get("refused_total") or 0), "llm_refusals"),
        ]
        for crossed, name in checks:
            if crossed:
                return {"name": name, "t_s": sample.get("t_s")}
    return None


def render(report: dict[str, Any]) -> str:
    if report.get("unusable"):
        return f"soak gate: UNUSABLE {report['unusable']}"
    lines = [
        f"soak gate: profile={report.get('profile') or 'unknown'} "
        f"criteria={len(report['criteria'])} "
        f"mode={report.get('measurement_mode', 'simulated')}"
    ]
    for entry in report["criteria"]:
        lines.append(
            f"  {entry['status']:4} {entry['name']:14} {entry['observed']} · {entry['limit']}"
        )
    first = report.get("first_failure")
    if first:
        lines.append(f"  FIRST FAILURE {first['name']} at {first['t_s']}s")
    lines.append("RESULT: " + ("ok" if report["ok"] else "FAILED"))
    if report.get("claim_ready"):
        lines.append("CLAIM: measured capacity envelope verified")
    else:
        reason = "simulated/offline series" if report.get("measurement_mode") != "measured" else "runtime criteria skipped"
        lines.append(f"CLAIM: UNVERIFIED ({reason})")
    return "\n".join(lines)


def self_test() -> int:
    """Build synthetic series and prove the gate fails closed."""
    def sample(t: float, rss: float | None, fds: int | None, *, status: str = "ok",
               refusals: int = 0, refused_llm: int = 0, active: int = 0,
               peak: int = 7, pools: int = 2) -> dict[str, Any]:
        return {
            "t_s": t,
            "rss_kb": rss,
            "fds": fds,
            "ready": {
                "status": status,
                "admission": {"active": [active, 0, 0, 0, 0, 0], "queued": [0, 0, 0, 0, 0, 0],
                              "reserved_peak_bytes": 0, "request_budget_bytes": 384 * 1024 * 1024},
                "llm_admission": {
                    "interactive": {"active": active, "queued": 0},
                    "agent": {"active": 0, "queued": 0},
                    "refused_total": refused_llm,
                },
            },
            "budget": {
                "tenant_capacity": 45,
                "tenant_pools": pools,
                "max_tenant_pools": 24,
                "peak_tenant_connections": peak,
                "refusals": refusals,
                "checkout_failures": 0,
            },
        }

    n = 24
    workload = {
        "profile": "C", "registered_accounts": 10_000,
        "established_sessions": 10_000, "active_editors": 2_000,
        "edits_per_second": 400, "hottest_document_bytes": 50 * 1024 * 1024,
    }
    clean = {"profile": "laptop", "workload_profile": "C", "workload": workload, "samples": [
        sample(i * 5.0, 512000 + (i % 2) * 512, 210) for i in range(n)]}
    leaky = {"profile": "laptop", "samples": [
        sample(i * 5.0, 512000 * (1 + i / 100), 210) for i in range(n)]}
    fds = {"profile": "laptop", "samples": [
        sample(i * 5.0, 512000, 210 + i * 3) for i in range(n)]}
    saturated = {"profile": "8vcpu", "samples": [
        sample(i * 5.0, 512000, 210, peak=60) for i in range(n)]}
    refused = {"profile": "2vcpu", "samples": [
        sample(i * 5.0, 512000, 210, refusals=i, refused_llm=i) for i in range(n)]}
    stuck = {"profile": "laptop", "samples": [
        sample(i * 5.0, 512000, 210, active=int(i == n - 1)) for i in range(n)]}
    degraded = {"profile": "laptop", "samples": [
        sample(i * 5.0, 512000, 210, status="degraded" if i == n - 1 else "ok")
        for i in range(n)]}
    poll_error = {"profile": "laptop", "failures": 1, "samples": clean["samples"]}
    short = {"profile": "laptop", "samples": clean["samples"][:2]}
    leaked_reservation = {"profile": "laptop", "samples": [
        sample(i * 5.0, 512000, 210) for i in range(n)]}
    leaked_reservation["samples"][-1]["ready"]["admission"]["reserved_peak_bytes"] = 1024

    expectations = [
        ("clean soak", clean, 0),
        ("rss leak", leaky, 1),
        ("fd leak", fds, 1),
        ("db saturation", saturated, 1),
        ("refusals", refused, 1),
        ("queue stuck", stuck, 1),
        ("memory reservation stuck after drain", leaked_reservation, 1),
        ("degraded last", degraded, 1),
        ("poll error", poll_error, 1),
        ("too few samples", short, 1),
    ]
    failures: list[str] = []
    for label, series, expected_failed in expectations:
        report = evaluate(series)
        failed = 1 if (report.get("unusable") or not report["ok"]) else 0
        if failed != expected_failed:
            failures.append(f"{label}: expected {'FAIL' if expected_failed else 'PASS'}")
        if report.get("unusable") and label != "too few samples":
            failures.append(f"{label}: unexpected UNUSABLE {report['unusable']}")
    simulated_report = evaluate(clean)
    if simulated_report["measurement_mode"] != "simulated" or simulated_report["claim_ready"]:
        failures.append("simulated series: must remain explicitly unverified")
    measured_report = evaluate({**clean, "measurement_mode": "measured"})
    if not measured_report["claim_ready"]:
        failures.append("complete measured series: should be claim-ready")
    invalid_report = evaluate({**clean, "measurement_mode": "hardware-ish"})
    if invalid_report.get("unusable") is None or invalid_report.get("claim_ready"):
        failures.append("invalid measurement mode: must fail closed")
    for failure in failures:
        print(f"SELF-TEST FAIL {failure}")
    print("RESULT: " + ("ok" if not failures else "FAILED"))
    return 0 if not failures else 1


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    # #3279 — the local-LLM permit soak is a different run with its own flags
    # (`--cycles`, `--drive-path`, `--settle`); it lives in a sibling module so
    # this file stays inside the line limit and the two gates stay readable.
    if "--llm-soak" in argv:
        argv.remove("--llm-soak")
        from soak_llm_admission import main as llm_soak_main

        return llm_soak_main(argv)
    parser = argparse.ArgumentParser(description="soak/smoke gate for the capacity envelope (#3283)")
    parser.add_argument("--sample", help="sample series JSON written by --collect")
    parser.add_argument("--collect", action="store_true", help="poll a live deployment first")
    parser.add_argument("--base", default="http://localhost:8080", help="server base URL")
    parser.add_argument("--token", default=os.environ.get("GB_TOKEN", ""), help="bearer token (or GB_TOKEN)")
    parser.add_argument("--pid", type=int, help="server pid for RSS/fd sampling from /proc")
    parser.add_argument("--duration", type=float, default=60.0, help="seconds to poll")
    parser.add_argument("--interval", type=float, default=5.0, help="seconds between samples")
    parser.add_argument("--profile", default="unknown", help="profile name for the report")
    parser.add_argument("--workload-profile", choices=sorted(WORKLOAD_PROFILES),
                        help="#3715 workload profile A/B/C/D")
    parser.add_argument("--registered-accounts", type=int, default=0)
    parser.add_argument("--established-sessions", type=int, default=0)
    parser.add_argument("--active-editors", type=int, default=0)
    parser.add_argument("--edits-per-second", type=float, default=0)
    parser.add_argument("--hottest-document-bytes", type=int, default=0)
    parser.add_argument("--min-samples", type=int, default=DEFAULT_MIN_SAMPLES,
                        help=f"samples required to evaluate (smoke: {SMOKE_MIN_SAMPLES})")
    parser.add_argument("--json", action="store_true", help="print the report as JSON")
    parser.add_argument("--self-test", action="store_true", help="prove the gate fails closed")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    if args.collect:
        if not args.token:
            print("soak: --token or GB_TOKEN is required to read /ready", file=sys.stderr)
            return 2
        if not args.sample:
            print("soak: --collect needs --sample <out.json>", file=sys.stderr)
            return 2
        try:
            series = collect(args.base, args.token, args.duration, args.interval, args.pid, args.profile)
        except SystemExit as stop:
            print(f"soak: {stop}", file=sys.stderr)
            return 2
        Path(args.sample).parent.mkdir(parents=True, exist_ok=True)
        if args.workload_profile:
            series["workload_profile"] = args.workload_profile
            series["workload"] = {
                "profile": args.workload_profile,
                "registered_accounts": args.registered_accounts,
                "established_sessions": args.established_sessions,
                "active_editors": args.active_editors,
                "edits_per_second": args.edits_per_second,
                "hottest_document_bytes": args.hottest_document_bytes,
            }
        Path(args.sample).write_text(json.dumps(series, indent=2), encoding="utf-8")
        print(f"soak: wrote {len(series['samples'])} samples to {args.sample}", file=sys.stderr)
    elif args.sample:
        try:
            series = json.loads(Path(args.sample).read_text(encoding="utf-8"))
        except (OSError, ValueError) as error:
            print(f"soak: cannot read {args.sample}: {error}", file=sys.stderr)
            return 2
    else:
        print("soak: pass --sample <json> or --collect", file=sys.stderr)
        return 2

    if args.workload_profile and not series.get("workload"):
        series["workload_profile"] = args.workload_profile
        series["workload"] = {
            "profile": args.workload_profile,
            "registered_accounts": args.registered_accounts,
            "established_sessions": args.established_sessions,
            "active_editors": args.active_editors,
            "edits_per_second": args.edits_per_second,
            "hottest_document_bytes": args.hottest_document_bytes,
        }

    minimum = SMOKE_MIN_SAMPLES if args.min_samples <= SMOKE_MIN_SAMPLES else args.min_samples
    report = evaluate(series, minimum)
    if report.get("unusable"):
        print(render(report))
        return 2
    print(json.dumps(report, indent=2, sort_keys=True) if args.json else render(report))
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
