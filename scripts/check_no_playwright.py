#!/usr/bin/env python3
"""Static guard: Playwright, Puppeteer and Selenium stay out of the tree.

AGENTS.md makes Chrome/Firefox driven by Python over the CDP/DevTools endpoint
the only supported browser automation. Playwright, Puppeteer and Selenium are
forbidden: no dependency, no import, no script, no CI install.

This gate is deliberately static and fast (no browser, no network):

* ``botui/package.json`` (and its lockfile) may not mention any of the three.
* every tracked ``.js``/``.cjs``/``.mjs``/``.py``/``.yml`` file may not contain
  a direct require/import, a Puppeteer launch or Selenium; a workflow also may
  not install one.

A few files are exempt, by explicit path:

* ``scripts/office_readiness_3727.py`` -- its ban list names the drivers.
* ``scripts/tests/test_office_readiness_3727.py`` -- a negative-assertion test.
* ``AGENTS.md`` -- the policy itself (not a scanned extension).
* this script -- its self-test plants the banned strings in a temporary tree.

Usage::

    python3 scripts/check_no_playwright.py --check
    python3 scripts/check_no_playwright.py --self-test
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCANNED_SUFFIXES = {".js", ".cjs", ".mjs", ".py", ".yml", ".yaml"}
PACKAGE_FILES = ("botui/package.json", "botui/package-lock.json")
ALLOWED_PATHS = {
    "scripts/office_readiness_3727.py": "the release-readiness ban list names the drivers",
    "scripts/tests/test_office_readiness_3727.py": "negative-assertion tests for that ban list",
    "AGENTS.md": "the browser-driver policy itself",
    "scripts/check_no_playwright.py": "this guard and its self-test fixtures",
}
# Exact strings from the policy, tolerating whitespace/quoting variants.
BANNED = (
    (re.compile(r"""require\s*\(\s*["']playwright["']\s*\)"""), 'require("playwright")'),
    (re.compile(r"\bfrom\s+playwright\b"), "from playwright"),
    (re.compile(r"\bimport\s+playwright\b"), "import playwright"),
    (re.compile(r"\bpuppeteer\s*\.\s*launch\b"), "puppeteer.launch"),
    (re.compile(r"\bselenium\b"), "selenium"),
)
PACKAGE_BANNED = re.compile(r"\b(playwright|puppeteer|selenium)\b", re.IGNORECASE)
# A workflow can reintroduce the driver without any import: an install command
# or a third-party action. Only install-shaped lines are matched, so the guard's
# own step name and the policy comments stay readable.
INSTALL_BANNED = re.compile(
    r"(?:\b(?:pip3?|npm|npx|pnpm|yarn|bun)\b|uses:)[^\n]*(playwright|puppeteer|selenium)",
    re.IGNORECASE,
)
SKIP_DIRS = {".git", "node_modules", "target", ".cache"}
# The same rules as BANNED, as one POSIX ERE for `git grep -l`. Keeping the
# first pass inside git makes the gate fast: only files that already match are
# opened in Python (usually none).
GREP_PATTERN = (
    r"""require[[:space:]]*\([[:space:]]*["']playwright["']"""
    r"|from[[:space:]]+playwright"
    r"|import[[:space:]]+playwright"
    r"|puppeteer[[:space:]]*\.[[:space:]]*launch"
    r"|selenium"
    r"|(pip3?|npm|npx|pnpm|yarn|bun)[^\n]*(playwright|puppeteer)"
    r"|uses:[^\n]*(playwright|puppeteer)"
)
PATHSPECS = ("*.js", "*.cjs", "*.mjs", "*.py", "*.yml", "*.yaml")


def git_candidates(root: Path) -> list[str] | None:
    """Tracked files that match the grep, or None outside a git checkout."""
    try:
        completed = subprocess.run(
            ["git", "-C", str(root), "grep", "-l", "-I", "-E", GREP_PATTERN, "--", *PATHSPECS],
            capture_output=True,
            text=True,
        )
    except OSError:
        return None
    if completed.returncode == 1:
        return []
    if completed.returncode != 0:
        return None
    return [line for line in completed.stdout.splitlines() if line]


def tracked_files(root: Path) -> list[Path]:
    """Every git-tracked file, or a filesystem walk outside a git checkout."""
    try:
        completed = subprocess.run(
            ["git", "-C", str(root), "ls-files", "-z"],
            capture_output=True,
            check=True,
        )
    except (OSError, subprocess.CalledProcessError):
        files: list[Path] = []
        for path in root.rglob("*"):
            if not path.is_file():
                continue
            if any(part in SKIP_DIRS for part in path.relative_to(root).parts):
                continue
            files.append(path)
        return sorted(files)
    names = completed.stdout.decode("utf-8", "replace").split("\0")
    return [root / name for name in names if name]


def read_lines(path: Path) -> list[str]:
    try:
        return path.read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError:
        return []


def scan_text(relative: str, lines: list[str], findings: list[str]) -> None:
    if relative in ALLOWED_PATHS:
        return
    is_workflow = relative.endswith((".yml", ".yaml"))
    for number, line in enumerate(lines, 1):
        for pattern, label in BANNED:
            if pattern.search(line):
                findings.append(f"{relative}:{number}: {label}")
        if is_workflow and INSTALL_BANNED.search(line):
            findings.append(f"{relative}:{number}: forbidden browser driver install")


def check(root: Path) -> list[str]:
    findings: list[str] = []
    for package in PACKAGE_FILES:
        path = root / package
        for number, line in enumerate(read_lines(path), 1):
            if PACKAGE_BANNED.search(line):
                findings.append(f"{package}:{number}: forbidden browser dependency")
    candidates = git_candidates(root)
    if candidates is None:
        # Not a git checkout (the self-test and a copied tree): walk instead.
        candidates = []
        for path in tracked_files(root):
            try:
                relative = path.relative_to(root).as_posix()
            except ValueError:
                continue
            if relative in ALLOWED_PATHS:
                continue
            if path.suffix.lower() in SCANNED_SUFFIXES:
                candidates.append(relative)
    for relative in candidates:
        if relative in ALLOWED_PATHS:
            continue
        scan_text(relative, read_lines(root / relative), findings)
    return findings


def self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "botui").mkdir()
        (root / "botui" / "package.json").write_text(
            '{\n  "devDependencies": {\n    "playwright": "^1.65.2"\n  }\n}\n',
            encoding="utf-8",
        )
        (root / "scripts").mkdir()
        (root / "scripts" / "clean.py").write_text("print('ok')\n", encoding="utf-8")
        findings = check(root)
        if not any("botui/package.json" in item for item in findings):
            print("SELFTEST FAIL: package.json dependency was not detected")
            return 1
        (root / "botui" / "package.json").write_text('{"devDependencies": {}}\n', encoding="utf-8")
        (root / "botui" / "probe.js").write_text(
            'const { chromium } = require("playwright");\n', encoding="utf-8"
        )
        findings = check(root)
        if not any("botui/probe.js:1" in item for item in findings):
            print("SELFTEST FAIL: a direct require was not detected")
            return 1
        (root / "botui" / "probe.js").unlink()
        (root / "scripts" / "office_readiness_3727.py").write_text(
            'BANNED = ("playwright", "selenium")\n', encoding="utf-8"
        )
        (root / "AGENTS.md").write_text("Playwright is forbidden.\n", encoding="utf-8")
        if check(root):
            print("SELFTEST FAIL: the allowlisted ban list or policy text was flagged")
            return 1
        (root / "scripts" / "probe.py").write_text(
            "import playwright\n", encoding="utf-8"
        )
        findings = check(root)
        if not any("scripts/probe.py:1" in item for item in findings):
            print("SELFTEST FAIL: a direct import was not detected")
            return 1
        (root / "scripts" / "probe.py").unlink()
        (root / "scripts" / "probe.py").write_text(
            "from selenium import webdriver\n", encoding="utf-8"
        )
        findings = check(root)
        if not any("scripts/probe.py:1" in item for item in findings):
            print("SELFTEST FAIL: a Selenium import was not detected")
            return 1
        (root / "scripts" / "probe.py").write_text(
            "from playwright.sync_api import sync_playwright\n", encoding="utf-8"
        )
        findings = check(root)
        if not any("scripts/probe.py:1" in item for item in findings):
            print("SELFTEST FAIL: a from-playwright import was not detected")
            return 1
        (root / "scripts" / "probe.py").unlink()
        (root / "scripts" / "probe.js").write_text(
            "puppeteer.launch({ headless: true });\n", encoding="utf-8"
        )
        findings = check(root)
        if not any("scripts/probe.js:1" in item for item in findings):
            print("SELFTEST FAIL: a Puppeteer launch was not detected")
            return 1
        (root / "scripts" / "probe.js").unlink()
        (root / ".github" / "workflows").mkdir(parents=True)
        (root / ".github" / "workflows" / "probe.yml").write_text(
            "      - run: npm install --no-save playwright\n", encoding="utf-8"
        )
        findings = check(root)
        if not any(".github/workflows/probe.yml:1" in item for item in findings):
            print("SELFTEST FAIL: a workflow install was not detected")
            return 1
    print("SELFTEST PASS: dependency, require, import, install, selenium and allowlists")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="scan the repository")
    parser.add_argument("--self-test", action="store_true", help="exercise the detector in a temporary tree")
    parser.add_argument("--root", type=Path, default=ROOT, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    findings = check(args.root)
    if findings:
        print("FAIL: Playwright/Puppeteer/Selenium reappeared (AGENTS.md forbids them):")
        for item in findings:
            print(f"  {item}")
        print("Use Chrome/Firefox over the CDP/DevTools endpoint instead.")
        return 1
    print("OK: no Playwright/Puppeteer/Selenium dependency or import in tracked files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
