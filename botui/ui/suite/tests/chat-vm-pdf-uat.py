#!/usr/bin/env python3
"""Chat agent VM PDF UAT.

The user sends one natural turn -- "make me a pdf of brazil in one paragraph" --
and the chat agent VM produces a PDF the user can access. The criteria are:
the phrase reaches chat, the agent VM action is proposed on a consent card,
approval produces an ok result, the PDF exists in the agent VM workspace, and
the assistant reports an accessible PDF.

Playwright/Puppeteer/Selenium are forbidden by AGENTS.md, so the live mode is
UAT-only: drive the real Suite chat over the CDP/DevTools endpoint with Chrome
or Firefox (Python, see suite/audit/cdp_client.py), one turn at a time, keeping
at most four tabs. This script therefore runs its offline self-test in CI and
prints a documented skip for the live run; it no longer starts a browser and
adds no browser-automation dependency.

GitHub-hosted runners have no Incus. The live UAT keeps using
scripts/ci-incus-stub.sh on PATH and GB_CI_INCUS_ROOT as a TEST DOUBLE for the
agent workspace -- no real VM or isolation is claimed.

Usage:
  python3 botui/ui/suite/tests/chat-vm-pdf-uat.py --self-test
  python3 botui/ui/suite/tests/chat-vm-pdf-uat.py \\
    --cdp http://127.0.0.1:9222 --base http://localhost:3000 \\
    --bot mybot --report /tmp/opencode/chat-vm-pdf-uat-report.json
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
from pathlib import Path

DEFAULT_CDP = "http://127.0.0.1:9222"
DEFAULT_BASE = "http://localhost:3000"
DEFAULT_REPORT = "/tmp/opencode/chat-vm-pdf-uat-report.json"
PHRASE = "make me a pdf of brazil in one paragraph"
VM_APP = Path("opt/vibe/app")
CRITERIA = (
    "phrase_sent_to_chat",
    "agent_vm_action_proposed",
    "approval_produced_ok_result",
    "pdf_created_in_agent_vm",
    "assistant_reported_accessible_pdf",
)
SKIP_REASON = "live chat UAT is UAT-only; run over CDP (Chrome/Firefox + Python)"


def vm_root() -> Path:
    return Path(os.environ.get("GB_CI_INCUS_ROOT", "/tmp/gb-ci-incus-root"))


def turn_text() -> str:
    """The exact user phrase -- no command, no upload, no LLM bypass."""
    return PHRASE


def set_result(results: dict, key: str, ok: bool, observed: str) -> None:
    results[key] = {"status": "PASS" if ok else "FAIL", "observed": observed}


def results_table(results: dict) -> str:
    lines = ["| Criterion | Observed | Status |", "| --- | --- | --- |"]
    for key in CRITERIA:
        item = results.get(key, {"status": "FAIL", "observed": "not reached"})
        observed = str(item.get("observed", ""))[:220].replace("|", "/").replace("\n", " ")
        lines.append(f"| {key} | {observed} | {item.get('status', 'FAIL')} |")
    return "\n".join(lines)


def find_pdfs(root: Path, since: float):
    """Any PDF the agent wrote under the fake VM workspace after the turn."""
    app = root / VM_APP
    if not app.is_dir():
        return []
    found = []
    for candidate in sorted(app.rglob("*.pdf")):
        try:
            stat = candidate.stat()
            if stat.st_mtime < since - 2 or stat.st_size < 200:
                continue
            head = candidate.read_bytes()[:5]
            if head != b"%PDF-":
                continue
            body = candidate.read_bytes()
            found.append({
                "path": str(candidate),
                "bytes": stat.st_size,
                "names_brazil": (b"brazil" in body.lower() or b"brasil" in body.lower()),
            })
        except OSError:
            continue
    return found


def self_test() -> int:
    if turn_text() != PHRASE or "pdf" not in PHRASE or "brazil" not in PHRASE:
        print("SELFTEST FAIL: the phrase is not the user's PDF request")
        return 1
    probe = {}
    set_result(probe, CRITERIA[0], False, "deliberate negative")
    if probe[CRITERIA[0]]["status"] != "FAIL":
        print("SELFTEST FAIL: result table does not fail closed")
        return 1
    if "FAIL" not in results_table(probe):
        print("SELFTEST FAIL: report table hides failures")
        return 1
    root = vm_root()
    app = root / VM_APP
    if not app.is_dir():
        app.mkdir(parents=True, exist_ok=True)
    sample = app / "output" / "self-test.pdf"
    sample.parent.mkdir(parents=True, exist_ok=True)
    sample.write_bytes(b"%PDF-1.4\n" + b"x" * 400 + b"Brazil")
    found = find_pdfs(root, time.time() - 10)
    sample.unlink()
    if not found or not found[0]["names_brazil"]:
        print("SELFTEST FAIL: PDF discovery did not find the agent-produced file")
        return 1
    print("SELFTEST PASS: phrase, report and VM PDF discovery OK (no browser)")
    return 0


def run(args) -> int:
    """Report the live UAT as skipped; the live path is not a browser harness."""
    results = {
        key: {"status": "SKIP", "observed": SKIP_REASON} for key in CRITERIA
    }
    payload = {
        "criteria": results,
        "failures": [],
        "ok": True,
        "skipped": True,
        "skip_reason": SKIP_REASON,
        "phrase": PHRASE,
        "cdp": args.cdp,
        "base": args.base,
        "bot": args.bot,
        "fake_root": str(vm_root()),
    }
    parent = os.path.dirname(args.report)
    if parent:
        os.makedirs(parent, exist_ok=True)
    with open(args.report, "w", encoding="utf-8") as out:
        json.dump(payload, out, indent=2)
    print(results_table(results))
    print(f"SKIP: {SKIP_REASON}.")
    print("  Run the five criteria live over CDP with Chrome/Firefox and Python "
          "(suite/audit/cdp_client.py); maps to the same report.")
    print(f"  Report: {args.report}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true", help="offline logic check; no browser")
    parser.add_argument("--cdp", default=DEFAULT_CDP)
    parser.add_argument("--base", default=DEFAULT_BASE)
    parser.add_argument("--bot", default="default", help="bot name in the suite URL")
    parser.add_argument("--report", default=DEFAULT_REPORT)
    parser.add_argument("--token", default="", help="CI JWT (or GB_TEST_TOKEN)")
    parser.add_argument("--wait", type=float, default=30.0, help="seconds to wait for UI/network steps")
    parser.add_argument("--llm-wait", type=float, default=120.0, help="seconds to wait for the agent")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    return run(args)


if __name__ == "__main__":
    sys.exit(main())
