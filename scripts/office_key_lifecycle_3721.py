#!/usr/bin/env python3
"""Fail-closed offline proof of the protected Office artifact key lifecycle (#3721).

The #3727 control row asks for a reviewed record that recovery and key lifecycle
were *exercised* for protected Office artifacts. This runner does two separate
things and never blurs them:

``drill`` (executed here)
    Generates real AES-256-GCM key material, protects a synthetic DOCX, XLSX and
    PPTX, rotates the KEK and rewraps every DEK, rotates the DEK and re-encrypts
    every artifact, retires the old keys, recovers from a recovery envelope in a
    process that has no key material in memory, and exercises the refusals:
    referenced keys cannot retire, retired keys cannot be used, a wrong
    passphrase, a tampered envelope, a tampered ciphertext and a ciphertext moved
    between artifacts all fail authentication.

``attestation`` (only read, never produced here)
    ``ops/evidence/3721/key-lifecycle-drill.json`` is the machine transcript this
    runner writes when asked. ``ops/evidence/3727/control-3721-recovery-keys.json``
    is the reviewed control record owned by #3727. This script never writes the
    control record and never turns a missing or hand-written record into PASS.

The shipped Rust implementation in ``botsecurity-crypto`` is checked for its
source contract only. Running it requires cargo, which is out of scope here, so
``shipped.runtime`` is SUPPORT (a stated limitation, never a PASS) and the drill
proves the lifecycle model, not the compiled binary. The reviewed #3727 control
record remains the only way to turn the control row green, and this script does
not create it.

Usage::

    python3 scripts/office_key_lifecycle_3721.py                 # no drill, no green
    python3 scripts/office_key_lifecycle_3721.py --run           # execute the drill
    python3 scripts/office_key_lifecycle_3721.py --run --json
    python3 scripts/office_key_lifecycle_3721.py --run --write-evidence PATH
    python3 scripts/office_key_lifecycle_3721.py --run --report /tmp/3721.json

Exit codes: 0 every required row PASS, 1 any FAIL/GAP, 2 usage or environment
error. No browser, cargo, network or production secret is used.
"""


from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from office_key_lifecycle_core import *  # noqa: F401,F403 - public facade for tests
from office_key_lifecycle_core import _all_keys  # noqa: F401 - tests and report use it
from office_key_lifecycle_drill import DrillResult, run_drill
from office_key_lifecycle_report import (
    detect_build,
    evaluate,
    render_text,
    source_contract,
    write_evidence_file,
)
from office_key_lifecycle_validate import validate_control, validate_evidence
from office_key_lifecycle_vault import Vault

# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------
def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Fail-closed offline proof for #3721")
    parser.add_argument("--run", action="store_true", help="execute the offline key-lifecycle drill")
    parser.add_argument("--json", action="store_true", help="print the machine-readable report")
    parser.add_argument("--report", type=Path, help="write the JSON report to this path")
    parser.add_argument("--root", type=Path, default=ROOT, help="repository root (tests use a temp root)")
    parser.add_argument("--evidence", type=Path, help=f"machine transcript path (default {DEFAULT_EVIDENCE})")
    parser.add_argument("--control", type=Path, help=f"reviewed control path (default {CONTROL_EVIDENCE})")
    parser.add_argument(
        "--write-evidence",
        type=Path,
        nargs="?",
        const=DEFAULT_EVIDENCE,
        help="write the current drill transcript (default ops/evidence/3721/key-lifecycle-drill.json)",
    )
    parser.add_argument("--force", action="store_true", help="allow --write-evidence to replace an existing record")
    parser.add_argument("--revision", help="override the detected build revision")
    parser.add_argument("--dirty", choices=("true", "false"), help="override the detected dirty state")
    parser.add_argument(
        "--allow-stale-evidence",
        action="store_true",
        help="validate a transcript structurally without comparing it to this drill run",
    )
    args = parser.parse_args(argv)

    if args.write_evidence is not None and not args.run:
        print("office_key_lifecycle_3721: --write-evidence requires --run", file=sys.stderr)
        return 2

    build = detect_build(args.root)
    if args.revision is not None:
        build["revision"] = args.revision
    if args.dirty is not None:
        build["dirty"] = args.dirty == "true"

    try:
        report = evaluate(
            args.root,
            run=args.run,
            build=build,
            evidence_path=args.evidence,
            control_path=args.control,
            write_evidence=args.write_evidence,
            force=args.force,
            strict_match=not args.allow_stale_evidence,
        )
    except EvidenceError as error:
        print(f"office_key_lifecycle_3721: {error}", file=sys.stderr)
        return 2

    if args.report is not None:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        print(render_text(report))
    return 0 if report["result"] == PASS else 1


if __name__ == "__main__":
    sys.exit(main())
