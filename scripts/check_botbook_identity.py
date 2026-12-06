#!/usr/bin/env python3
"""Fail when BotBook prose carries the old company identity again (#3274).

The product is **General Bots** (website/copyright **GeneralBots.org**, contact
``info@generalbots.org``). A maintainer's legal name may appear only as one
maintainer among others — never as the product owner, author voice, support
desk or a deployment example. Run from the repo root::

    python3 scripts/check_botbook_identity.py
    python3 scripts/check_botbook_identity.py --self-test

The only tolerated literal is the shipped legacy application bundle id
``br.com.pragmatismo.botapp``, which identifies installed software and cannot be
renamed without breaking upgrades; it is stripped before matching.
"""

from __future__ import annotations

import re
import subprocess
import sys
import tempfile
from pathlib import Path

BOTBOOK = Path("botbook")
SUFFIXES = {".md", ".json", ".astro", ".svg", ".js", ".yml"}
IDENTITY = re.compile(r"pragmatismo", re.IGNORECASE)
# The shipped bundle id is data, not identity: it names already-installed
# desktop software and renaming it would orphan the user's installation.
LEGACY_BUNDLE_ID = "br.com.pragmatismo.botapp"


def tracked_files() -> list[Path]:
    result = subprocess.run(
        ["git", "ls-files", "botbook"],
        check=True,
        capture_output=True,
        text=True,
    )
    return [
        Path(line)
        for line in result.stdout.splitlines()
        if line and Path(line).suffix in SUFFIXES
    ]


def scan_text(text: str) -> list[tuple[int, str]]:
    findings: list[tuple[int, str]] = []
    for number, line in enumerate(text.splitlines(), 1):
        cleaned = line.replace(LEGACY_BUNDLE_ID, "")
        for match in IDENTITY.finditer(cleaned):
            start = max(0, match.start() - 30)
            end = min(len(cleaned), match.end() + 30)
            findings.append((number, cleaned[start:end].strip()))
    return findings


def scan(path: Path) -> list[tuple[int, str]]:
    try:
        return scan_text(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError) as error:
        print(f"skip {path}: {error}", file=sys.stderr)
        return []


def self_test() -> int:
    """Prove the guard rejects an added reference and tolerates the bundle id."""
    cases = [
        ("the Pragmatismo Inovações team publishes General Bots", False),
        ("contact support@generalbots.org", True),
        ('<key>br.com.pragmatismo.botapp</key>', True),
        ("deploy as user pragmatismo on chat.pragmatismo.com.br", False),
    ]
    failures = 0
    for text, tolerated in cases:
        found = scan_text(text)
        ok = (not found) if tolerated else bool(found)
        print(f"{'ok  ' if ok else 'FAIL'} {text!r}")
        failures += 0 if ok else 1
    return 0 if failures == 0 else 1


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    files = tracked_files()
    if not files and not BOTBOOK.is_dir():
        print("check_botbook_identity: no botbook/ in this checkout")
        return 0
    total = 0
    for path in files:
        findings = scan(path)
        for number, excerpt in findings:
            print(f"{path}:{number}: {excerpt}")
        total += len(findings)
    if total:
        print(
            f"check_botbook_identity: FAIL — {total} old-identity reference(s); "
            "use General Bots / GeneralBots.org / info@generalbots.org"
        )
        return 1
    print(f"check_botbook_identity: OK — {len(files)} file(s), 0 references")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
