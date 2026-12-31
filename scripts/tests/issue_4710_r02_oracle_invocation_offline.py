#!/usr/bin/env python3
"""Cargo-free check for R02 (#4710) font metrics oracle invocation docs.

The oracle's --check and --selftest flags are a mutually exclusive argparse
group, so docs must list them as separate commands and combined invocation must
fail. Runs both documented commands against the real pinned fixtures and checks
the fixture README, evaluation note, botbook page and oracle usage text.

Run: python3 scripts/tests/issue_4710_r02_oracle_invocation_offline.py
"""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ORACLE = ROOT / "tools/r02_font_metrics_oracle.py"
DOCS = [
    ORACLE,
    ROOT / "botserver/crates/botooxml/tests/fixtures/4710/README.md",
    ROOT / "botserver/crates/botooxml/R02_FONT_EVALUATION.md",
    ROOT / "botbook/src/07-user-interface/apps/office-text-shaping.md",
]
CHECK_CMD = "python3 tools/r02_font_metrics_oracle.py --check"
SELFTEST_CMD = "python3 tools/r02_font_metrics_oracle.py --selftest"


class R02OracleInvocationTests(unittest.TestCase):
    def test_docs_show_check_and_selftest_as_separate_commands(self):
        for path in DOCS:
            text = path.read_text(encoding="utf-8")
            rel = path.relative_to(ROOT)
            self.assertIn(CHECK_CMD, text, f"{rel} missing documented --check command")
            self.assertIn(SELFTEST_CMD, text, f"{rel} missing documented --selftest command")
            for line in text.splitlines():
                if "--check" in line and "--selftest" in line:
                    self.fail(f"{rel} combines --check and --selftest on one line: {line.strip()}")

    def test_documented_check_and_selftest_pass_separately(self):
        cases = (
            ("--check", "OK: metrics_reference.json and provenance.txt match pinned fonts"),
            ("--selftest", "OK: selftest verified 4 faces, 10/20 oracle samples differ as expected"),
        )
        for flag, expected in cases:
            result = subprocess.run(
                [sys.executable, str(ORACLE), flag],
                cwd=str(ROOT),
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, f"{flag}: {result.stderr}")
            self.assertIn(expected, result.stdout, f"{flag}: {result.stdout}")

    def test_combined_flags_are_rejected_by_mutually_exclusive_cli(self):
        result = subprocess.run(
            [sys.executable, str(ORACLE), "--check", "--selftest"],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertTrue(result.stderr.strip(), "expected argparse usage error on stderr")


if __name__ == "__main__":
    unittest.main(verbosity=2)
