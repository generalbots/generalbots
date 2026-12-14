#!/usr/bin/env python3
"""Consolidated offline enterprise-readiness verification (#3557).

Issue #3557 asks one question across several completed workstreams: can a
release be judged from committed sources alone, without a server, browser, VM
or network? Each gate below already answers one part of that question:

* BASIC catalog accuracy — every advertised form has a handler and a binding,
  and the generated reference is current;
* security exceptions — every suppression has a scope, owner and future expiry;
* production change trace — request -> deploy -> rollback is reconstructable;
* record retention — primary, copy and derived records expire and are disposed;
* mobile budget — the suite did not regress past its checked-in ratchet;
* BotBook — chapters, links, versions and ports are traceable;
* i18n — catalogs and the keys the UI asks for stay consistent.

The checks themselves never touch a live host. This runner only executes them
and fails when any one fails, so the consolidated status cannot disagree with
the individual gates. Live UAT, deployment and hardware evidence remain
explicit GAPs owned by their issues; nothing here claims them.

Usage:
    python3 scripts/check_enterprise_readiness.py            # run every gate
    python3 scripts/check_enterprise_readiness.py --list     # show the registry
    python3 scripts/check_enterprise_readiness.py --only basic-surface
    python3 scripts/check_enterprise_readiness.py --self-test

Exit codes: 0 every gate passed, 1 a gate failed or timed out, 2 usage error.
Standard library only, no network.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
PYTHON = "{python}"

PASS, FAIL, TIMEOUT = "PASS", "FAIL", "TIMEOUT"


@dataclass(frozen=True)
class Gate:
    """One offline check, run from the repository root."""

    id: str
    title: str
    command: tuple[str, ...]
    timeout: int = 600


@dataclass(frozen=True)
class Result:
    gate: Gate
    status: str
    elapsed: float
    detail: str = ""


GATES: tuple[Gate, ...] = (
    Gate(
        id="basic-surface",
        title="Every advertised BASIC form has a handler",
        command=(PYTHON, "scripts/check_basic_surface.py"),
    ),
    Gate(
        id="basic-bindings",
        title="Every advertised BASIC spelling has a verified binding",
        command=(PYTHON, "scripts/check_basic_bindings.py"),
    ),
    Gate(
        id="basic-reference",
        title="The generated BASIC reference matches the source registrations",
        command=(PYTHON, "scripts/gen_basic_reference.py", "--check"),
    ),
    Gate(
        id="security-exceptions",
        title="Every automated security exception is owned, scoped and unexpired",
        command=(PYTHON, "scripts/check_security_exceptions.py"),
    ),
    Gate(
        id="change-trace",
        title="Production request -> deploy -> rollback provenance is intact",
        command=(PYTHON, "scripts/check_production_change_trace_audit.py"),
    ),
    Gate(
        id="record-retention",
        title="Primary, copy and derived records are bounded and disposed",
        command=(PYTHON, "scripts/check_record_retention_audit.py"),
    ),
    Gate(
        id="mobile-budget",
        title="Suite mobile debt stays within the checked-in ratchet",
        command=(PYTHON, "scripts/check_mobile_budget.py", "--check"),
    ),
    Gate(
        id="botbook-guards",
        title="BotBook chapters, links, versions and ports are traceable",
        command=(PYTHON, "scripts/botbook_guards.py", "--check"),
    ),
    Gate(
        id="i18n",
        title="Locale catalogs and the keys the UI asks for are consistent",
        command=("bash", "scripts/check-i18n.sh"),
    ),
)


def command_for(gate: Gate) -> tuple[str, ...]:
    """Resolve the `{python}` placeholder to the interpreter running this file."""
    return tuple(sys.executable if part == PYTHON else part for part in gate.command)


def run_gate(gate: Gate) -> Result:
    """Run one gate; a failure is returned, never raised."""
    started = time.monotonic()
    try:
        completed = subprocess.run(
            command_for(gate),
            cwd=REPO,
            capture_output=True,
            text=True,
            timeout=gate.timeout,
        )
    except subprocess.TimeoutExpired as exc:
        elapsed = time.monotonic() - started
        output = _output(exc.stdout, exc.stderr)
        detail = f"exceeded {gate.timeout}s"
        if output:
            detail = f"{detail}\n{output}"
        return Result(gate, TIMEOUT, elapsed, detail)
    except OSError as exc:
        elapsed = time.monotonic() - started
        return Result(gate, FAIL, elapsed, f"could not execute: {exc}")

    elapsed = time.monotonic() - started
    output = _output(completed.stdout, completed.stderr)
    if completed.returncode == 0:
        return Result(gate, PASS, elapsed, output)
    detail = f"exit {completed.returncode}"
    if output:
        detail = f"{detail}\n{output}"
    return Result(gate, FAIL, elapsed, detail)


def _output(stdout: str | bytes | None, stderr: str | bytes | None) -> str:
    """Join stdout and stderr, tolerating bytes from a timeout exception."""
    parts: list[str] = []
    for stream in (stdout, stderr):
        if stream is None:
            continue
        text = stream.decode("utf-8", "replace") if isinstance(stream, bytes) else stream
        if text.strip():
            parts.append(text.strip())
    return "\n".join(parts)


def _clip(text: str, limit: int = 4000) -> str:
    """Keep the useful tail of a failing gate without flooding the log."""
    text = text.strip()
    if len(text) <= limit:
        return text
    return "…\n" + text[-limit:]


def run_gates(gates: tuple[Gate, ...]) -> list[Result]:
    """Run gates in registry order and keep every result for the summary."""
    results: list[Result] = []
    for gate in gates:
        result = run_gate(gate)
        print(f"{result.status:7} {gate.id} ({result.elapsed:.1f}s) — {gate.title}")
        if result.detail:
            # Keep the gate's own evidence (including explicit GAP lines) in the
            # consolidated log; never re-word a PASS into a stronger claim.
            print(_indent(_clip(result.detail)))
        results.append(result)
    return results


def _indent(text: str, prefix: str = "        ") -> str:
    return "\n".join(f"{prefix}{line}" for line in text.splitlines())


def exit_code(results: list[Result]) -> int:
    """0 only when every gate passed; shared by the summary and self-test."""
    return 0 if all(result.status == PASS for result in results) else 1


def summarize(results: list[Result]) -> int:
    failed = [result for result in results if result.status != PASS]
    total = len(results)
    if not failed:
        print(f"\nRESULT: PASS ({total}/{total} gate(s)) — offline evidence only")
        return 0
    print(f"\nRESULT: FAIL ({total - len(failed)}/{total} passed)")
    for result in failed:
        print(f"  {result.status} {result.gate.id}")
    print("Live UAT, deployment and hardware evidence are not claimed by this runner.")
    return 1


def _gate_by_id(identifier: str) -> Gate | None:
    return next((gate for gate in GATES if gate.id == identifier), None)


def self_test() -> int:
    """Prove the runner passes on success and fails closed on a bad gate."""
    passed = Gate("self-pass", "injected pass", (PYTHON, "-c", "print('ok')"))
    failed = Gate(
        "self-fail",
        "injected failure",
        (PYTHON, "-c", "import sys; print('injected failure'); sys.exit(7)"),
    )
    results = [run_gate(passed), run_gate(failed)]
    problems: list[str] = []
    if results[0].status != PASS:
        problems.append("self-test: a successful command did not pass")
    if results[1].status != FAIL or "exit 7" not in results[1].detail:
        problems.append("self-test: a failing command was not reported with its exit code")
    if exit_code(results) != 1:
        problems.append("self-test: the summary accepted a failed gate")
    if not problems:
        print("self-test: OK")
        return 0
    for problem in problems:
        print(problem)
    return 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--list", action="store_true", help="list the registered gates")
    parser.add_argument(
        "--only",
        action="append",
        metavar="ID",
        help="run only this gate; repeat to select more than one",
    )
    parser.add_argument("--self-test", action="store_true", help="inject a failure and assert exit 1")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    if args.list:
        for gate in GATES:
            print(f"{gate.id:20} {gate.title}")
        return 0

    selected = GATES
    if args.only:
        chosen: list[Gate] = []
        for identifier in args.only:
            gate = _gate_by_id(identifier)
            if gate is None:
                parser.error(f"unknown gate: {identifier}")
            if gate not in chosen:
                chosen.append(gate)
        selected = tuple(chosen)

    print(f"enterprise-readiness: {len(selected)} offline gate(s) (#3557)")
    return summarize(run_gates(selected))


if __name__ == "__main__":
    sys.exit(main())
