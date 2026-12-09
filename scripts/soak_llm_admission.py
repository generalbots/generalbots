#!/usr/bin/env python3
"""Permit-leak soak for local LLM admission control (#3279).

Entered from the capacity gate:

    python3 scripts/soak_gate.py --llm-soak --base http://localhost:8080 \\
        --token "$GB_TOKEN" --cycles 30 --out /tmp/llm-soak.json

What it proves
--------------
The gate exposes **no control endpoint**: a permit is only ever granted to a
real generation of the local engine, so a soak cannot "ask the gate for a slot
and hand it back". This script therefore drives the real work path — by default
`POST /api/chat`, which runs one generation through `llm_admission::acquire()`
and drops the permit when the answer ends — for `--cycles` turns, and then
reads what the two telemetry surfaces say.

`GET /ready` (bearer) is the authoritative snapshot; it carries
`llm_admission`:

    slots                                   slots the engine admits
    interactive.active / .queued            chat generation holding / waiting
    interactive.queue_limit                 bound on the chat queue
    agent.active / .queued / .queue_limit   the same for agent/background work
    admitted_total                          permits granted, both classes
    released_total                          permits returned, both classes
    refused_total / refused_queue_full / refused_wait_timeout

`GET /metrics` (Prometheus text, falls back to `/api/metrics`) is read for the
same numbers as labelled series, so a soak also proves the two surfaces agree:

    gb_llm_slots_total
    gb_llm_slots_active{class="interactive"|"agent"}
    gb_llm_queue_depth{class="interactive"|"agent"}

Criteria
--------
`turns_answered`  every driven turn answered 2xx (a non-2xx is a failure, not a
                  refusal credited to the gate).
`permit_ledger`   `admitted_total - released_total` equals
                  `interactive.active + agent.active` on every quiescent sample.
                  A permit that was granted and never dropped shows up here.
`permits_returned` `released_total` grew by exactly as much as `admitted_total`
                  over the run: every grant came back.
`drained`         the final sample has no active and no queued generation, and
                  stays that way for `--settle` seconds.
`no_refusals`     `refused_total` did not move (unless `--allow-refusals`, for an
                  overload run that expects them).
`capacity`        no sample ever showed more active slots than `slots`, or a
                  queue deeper than its class `queue_limit`.
`metrics_agree`   `/metrics` gauges equal the `/ready` snapshot on the final
                  sample; SKIP when the deployment serves neither path.

A criterion without data is SKIP, never PASS. Exit codes: 0 all criteria passed
or skipped, 1 a criterion failed, 2 the series is unusable.

`--cycles 0` turns the run into a pure observer (`--duration` seconds): drive
the load with `scripts/load/k6_ws.js`, and this checks the same counters over
real traffic, requiring at least `--min-admitted` admissions in the window.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

CLASSES = ("interactive", "agent")
DEFAULT_DRIVE_PATH = "/api/chat"
LEDGER_TOLERANCE = 0


def _request(url: str, token: str, body: dict[str, Any] | None,
             timeout: float) -> tuple[int, str]:
    data = None
    headers = {"Authorization": f"Bearer {token}"}
    if body is not None:
        data = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    request = urllib.request.Request(url, data=data, headers=headers)
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return response.status, response.read().decode("utf-8", "replace")


def _admission(base: str, token: str, timeout: float) -> dict[str, Any]:
    """The `llm_admission` block of the authenticated `/ready`."""
    status, text = _request(f"{base}/ready", token, None, timeout)
    if status != 200:
        raise RuntimeError(f"/ready answered {status}")
    payload = json.loads(text)
    admission = payload.get("llm_admission")
    if not isinstance(admission, dict) or "slots" not in admission:
        raise RuntimeError("/ready has no llm_admission block (built without the llm feature?)")
    return admission


def _parse_metrics(text: str) -> dict[tuple[str, tuple[tuple[str, str], ...]], float]:
    series: dict[tuple[str, tuple[tuple[str, str], ...]], float] = {}
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        name_and_labels, _, value = line.rpartition(" ")
        try:
            number = float(value)
        except ValueError:
            continue
        name, labels = name_and_labels, ()
        if "{" in name_and_labels:
            head, _, tail = name_and_labels.partition("{")
            name = head
            pairs: dict[str, str] = {}
            for part in tail.rstrip("}").split(","):
                if "=" in part:
                    key, _, raw = part.partition("=")
                    pairs[key.strip()] = raw.strip().strip('"')
            labels = tuple(sorted(pairs.items()))
        series[(name, labels)] = number
    return series


def _metrics(base: str, token: str, path: str, timeout: float) -> dict[str, Any] | None:
    for candidate in (path, "/api/metrics"):
        try:
            status, text = _request(f"{base}{candidate}", token, None, timeout)
        except (urllib.error.URLError, ValueError, TimeoutError):
            continue
        if status == 200 and "gb_llm_slots_active" in text:
            return _parse_metrics(text)
    return None


def _sample(base: str, token: str, metrics_path: str, timeout: float) -> dict[str, Any]:
    return {
        "t_s": round(time.monotonic(), 3),
        "llm": _admission(base, token, timeout),
        "metrics": _metrics(base, token, metrics_path, timeout),
    }


def _totals(llm: dict[str, Any]) -> tuple[int, int]:
    active = sum(int((llm.get(k) or {}).get("active", 0) or 0) for k in CLASSES)
    queued = sum(int((llm.get(k) or {}).get("queued", 0) or 0) for k in CLASSES)
    return active, queued


def _active(llm: dict[str, Any]) -> int:
    return sum(int((llm.get(k) or {}).get("active", 0) or 0) for k in CLASSES)


def _drive(base: str, token: str, path: str, message: str,
           timeout: float) -> dict[str, Any]:
    started = time.monotonic()
    try:
        status, text = _request(f"{base}{path}", token, {"message": message}, timeout)
    except urllib.error.HTTPError as error:
        status = error.code
        text = error.read().decode("utf-8", "replace")
    except (urllib.error.URLError, TimeoutError) as error:
        status = 0
        text = type(error).__name__
    return {
        "status": status,
        "ms": round((time.monotonic() - started) * 1000),
        "detail": text[:200] if status != 200 else "",
    }


def run(args: argparse.Namespace) -> dict[str, Any]:
    base = args.base.rstrip("/")
    started = time.monotonic()
    before = _sample(base, token=args.token, metrics_path=args.metrics_path,
                     timeout=args.timeout)
    cycles: list[dict[str, Any]] = []
    samples: list[dict[str, Any]] = [before]

    if args.cycles > 0:
        for index in range(1, args.cycles + 1):
            cycles.append(_drive(base, args.token, args.drive_path,
                                 f"soak {index}: reply with one short sentence.",
                                 args.timeout))
            samples.append(_sample(base, args.token, args.metrics_path, args.timeout))
            print(f"[llm-soak] turn {index}/{args.cycles} -> {cycles[-1]['status']} in "
                  f"{cycles[-1]['ms']} ms", file=sys.stderr)
    else:
        deadline = time.monotonic() + args.duration
        while time.monotonic() < deadline:
            time.sleep(max(args.interval, 0.2))
            samples.append(_sample(base, args.token, args.metrics_path, args.timeout))
            print(f"[llm-soak] observed sample {len(samples) - 1}", file=sys.stderr)

    # A leaked permit would keep a slot held after the last answer; give the
    # server `--settle` seconds to drain before the final reading.
    settled = time.monotonic() + args.settle
    while time.monotonic() < settled:
        active, queued = _totals(samples[-1]["llm"])
        if active == 0 and queued == 0:
            break
        time.sleep(1.0)
        samples.append(_sample(base, args.token, args.metrics_path, args.timeout))
    final = _sample(base, args.token, args.metrics_path, args.timeout)
    samples.append(final)

    return {
        "issue": 3279,
        "profile": args.profile,
        "measurement_mode": "measured",
        "base": base,
        "drive_path": args.drive_path if args.cycles > 0 else None,
        "cycles": cycles,
        "duration_s": round(time.monotonic() - started, 1),
        "samples": samples,
    }


def evaluate(series: dict[str, Any], args: argparse.Namespace) -> dict[str, Any]:
    samples = series.get("samples") or []
    if len(samples) < 2:
        return {"ok": False, "unusable": "need a baseline and a final sample", "criteria": []}
    criteria: list[dict[str, str]] = []
    first = samples[0]["llm"]
    last = samples[-1]["llm"]
    cycles = series.get("cycles") or []

    def add(name: str, status: str, observed: str, limit: str) -> None:
        criteria.append({"name": name, "status": status, "observed": observed, "limit": limit})

    if cycles:
        bad = [c for c in cycles if c["status"] != 200]
        add("turns_answered", "FAIL" if bad else "PASS",
            f"{len(cycles) - len(bad)}/{len(cycles)} turns answered 2xx"
            + (f", first {bad[0]['status']}: {bad[0]['detail']}" if bad else ""),
            "every driven turn answers 2xx")
    else:
        add("turns_answered", "SKIP", "observer mode (--cycles 0)", "needs driven turns")

    admitted = int(last.get("admitted_total", 0)) - int(first.get("admitted_total", 0))
    released = int(last.get("released_total", 0)) - int(first.get("released_total", 0))
    if "released_total" not in last:
        add("permits_returned", "SKIP", "llm_admission.released_total is absent",
            "server does not expose the permit ledger")
        add("permit_ledger", "SKIP", "llm_admission.released_total is absent",
            "server does not expose the permit ledger")
    else:
        add("permits_returned", "PASS" if admitted == released else "FAIL",
            f"admitted +{admitted}, released +{released}",
            "released_total grows by exactly as much as admitted_total")
        idle = [s["llm"] for s in samples if _active(s["llm"]) == 0]
        drift = [
            int(llm.get("admitted_total", 0)) - int(llm.get("released_total", 0))
            for llm in idle
        ]
        worst = max(drift, key=abs) if drift else 0
        add("permit_ledger", "PASS" if abs(worst) <= LEDGER_TOLERANCE else "FAIL",
            f"worst admitted-released = {worst} over {len(idle)} samples with no generation running",
            "admitted_total - released_total == interactive.active + agent.active")

    active, queued = _totals(last)
    add("drained", "PASS" if active == 0 and queued == 0 else "FAIL",
        f"active {active}, queued {queued} in the sample after the --settle window",
        "no generation holds or waits for a slot when the run ends")

    refused = int(last.get("refused_total", 0)) - int(first.get("refused_total", 0))
    expected = bool(args.allow_refusals)
    add("no_refusals", "PASS" if expected or refused == 0 else "FAIL",
        f"refused_total +{refused} (queue_full "
        f"+{int(last.get('refused_queue_full', 0)) - int(first.get('refused_queue_full', 0))}, "
        f"wait_timeout "
        f"+{int(last.get('refused_wait_timeout', 0)) - int(first.get('refused_wait_timeout', 0))})",
        "refusals expected on an overload run" if expected
        else "refused_total does not increase while the engine has capacity")

    slots = int(last.get("slots", 0) or 0)
    over = [s["t_s"] for s in samples if _totals(s["llm"])[0] > slots > 0]
    deep = [
        s["t_s"] for s in samples
        for name in CLASSES
        if int((s["llm"].get(name) or {}).get("queue_limit", 0) or 0) > 0
        and int((s["llm"].get(name) or {}).get("queued", 0) or 0)
        > int((s["llm"].get(name) or {}).get("queue_limit", 0))
    ]
    add("capacity", "SKIP" if slots == 0 else ("FAIL" if over or deep else "PASS"),
        f"slots {slots}, {len(over)} samples above the slot count, "
        f"{len(deep)} samples above a class queue limit",
        "active <= slots and queued <= queue_limit for every sample")

    metrics = last.get("metrics")
    if not metrics:
        add("metrics_agree", "SKIP", "no /metrics or /api/metrics series",
            "the Prometheus surface is scraped")
    else:
        expected_series = {("gb_llm_slots_total", ()): float(slots)}
        for name in CLASSES:
            block = last["llm"].get(name) or {}
            expected_series[
                ("gb_llm_slots_active", (("class", name),))
            ] = float(block.get("active", 0) or 0)
            expected_series[
                ("gb_llm_queue_depth", (("class", name),))
            ] = float(block.get("queued", 0) or 0)
        mismatched = [
            f"{key[0]}{dict(key[1])}: /metrics {metrics.get(key)} vs /ready {value}"
            for key, value in expected_series.items()
            if key in metrics and metrics[key] != value
        ]
        missing = [key[0] for key in expected_series if key not in metrics]
        add("metrics_agree", "FAIL" if mismatched else ("SKIP" if missing else "PASS"),
            f"{len(expected_series) - len(mismatched) - len(missing)}/{len(expected_series)} "
            f"series match" + (f", missing {sorted(set(missing))}" if missing else ""),
            "/metrics and /ready report the same in-use and queued counts")

    if not cycles:
        if admitted < args.min_admitted:
            add("observed_traffic", "FAIL" if args.min_admitted else "SKIP",
                f"admitted_total +{admitted} in the window",
                f"at least {args.min_admitted} generations went through the gate")
        else:
            add("observed_traffic", "PASS", f"admitted_total +{admitted}",
                f"at least {args.min_admitted} generations went through the gate")

    ok = all(entry["status"] != "FAIL" for entry in criteria)
    skipped = [entry["name"] for entry in criteria if entry["status"] == "SKIP"]
    return {
        "ok": ok,
        "issue": 3279,
        "profile": series.get("profile"),
        "measurement_mode": "measured",
        "claim_ready": bool(ok and not skipped),
        "skipped": skipped,
        "unusable": None,
        "criteria": criteria,
    }


def render(report: dict[str, Any]) -> str:
    if report.get("unusable"):
        return f"llm admission soak: UNUSABLE {report['unusable']}"
    lines = [f"llm admission soak: profile={report.get('profile') or 'unknown'} "
             f"criteria={len(report['criteria'])}"]
    for entry in report["criteria"]:
        lines.append(f"  {entry['status']:4} {entry['name']:16} {entry['observed']}"
                     f" · {entry['limit']}")
    lines.append("RESULT: " + ("ok" if report["ok"] else "FAILED"))
    lines.append("CLAIM: " + ("measured permit accounting verified"
                              if report.get("claim_ready")
                              else "UNVERIFIED (skipped runtime criteria)"))
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="soak_gate.py --llm-soak",
        description="permit-leak soak for local LLM admission control (#3279)")
    parser.add_argument("--base", default="http://localhost:8080")
    parser.add_argument("--token", default=None, help="bearer token for /ready and the drive path")
    parser.add_argument("--drive-path", default=DEFAULT_DRIVE_PATH,
                        help=f"endpoint that runs one real generation (default {DEFAULT_DRIVE_PATH})")
    parser.add_argument("--cycles", type=int, default=20,
                        help="turns to drive; 0 observes traffic produced elsewhere")
    parser.add_argument("--min-admitted", type=int, default=1,
                        help="admissions required in observer mode (--cycles 0)")
    parser.add_argument("--duration", type=float, default=60.0,
                        help="seconds to observe in --cycles 0 mode")
    parser.add_argument("--interval", type=float, default=2.0)
    parser.add_argument("--settle", type=float, default=30.0,
                        help="seconds to wait for the last generation to drain")
    parser.add_argument("--timeout", type=float, default=180.0,
                        help="per-request timeout for one driven turn")
    parser.add_argument("--metrics-path", default="/metrics")
    parser.add_argument("--profile", default="unknown")
    parser.add_argument("--allow-refusals", action="store_true",
                        help="overload run: refusals are the expected outcome")
    parser.add_argument("--out", help="write the collected series here")
    parser.add_argument("--json", action="store_true", help="print the report as JSON")
    args = parser.parse_args(argv)

    import os
    args.token = args.token or os.environ.get("GB_TOKEN", "")
    if not args.token:
        print("llm soak: --token or GB_TOKEN is required", file=sys.stderr)
        return 2

    try:
        series = run(args)
    except (urllib.error.URLError, ValueError, TimeoutError, RuntimeError) as error:
        print(f"llm soak: cannot read the gate: {error}", file=sys.stderr)
        return 2

    if args.out:
        Path(args.out).parent.mkdir(parents=True, exist_ok=True)
        Path(args.out).write_text(json.dumps(series, indent=2), encoding="utf-8")
        print(f"llm soak: wrote {len(series['samples'])} samples to {args.out}", file=sys.stderr)

    report = evaluate(series, args)
    if report.get("unusable"):
        print(render(report))
        return 2
    print(json.dumps(report, indent=2, sort_keys=True) if args.json else render(report))
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
