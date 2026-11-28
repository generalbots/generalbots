#!/usr/bin/env python3
"""BotBook style checker (issue #2999).

Enforces botbook/STYLE.md on the four new guide roots (lite, desktop, admin,
dev). The legacy NN-topic tree is exempt until its pages are moved; pass
--legacy to include it as a non-gating report.

Usage:
    python3 scripts/botbook_style.py --check
    python3 scripts/botbook_style.py --legacy
    python3 scripts/botbook_style.py --self-test
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "botbook" / "src"
GUIDES = ("lite", "desktop", "admin", "dev")
PAGE_NAME = re.compile(r"^\d{2}-[a-z0-9]+(?:-[a-z0-9]+)*\.md$")
EMOJI = re.compile(r"[\U0001F300-\U0001FAFF\u2600-\u27BF]")
BAD_TITLE = re.compile(r"\bChapter\s+\d|\b(?:GA|Preview|Deprecated|BETA|Supported)\b|\d+\.\d+")
LEGACY_ROOT = re.compile(r"^\d{2}-")


def guide_pages(base: Path, guides: tuple[str, ...]) -> list[Path]:
    pages: list[Path] = []
    for guide in guides:
        directory = base / guide
        if directory.is_dir():
            pages.extend(sorted(directory.rglob("*.md")))
    return pages


def check_page(page: Path, base: Path, strict_related: bool = True) -> list[str]:
    """Return violations for one page. Pure function so the self-test can fake a tree."""
    problems: list[str] = []
    rel = page.relative_to(base).as_posix()
    name = page.name
    if name != "index.md":
        if name == "README.md":
            if len(rel.split("/")) < 3:
                problems.append(f"{rel}: README.md is only allowed as a chapter index")
        elif not PAGE_NAME.match(name):
            problems.append(f"{rel}: filename must be NN-kebab-case.md")

    try:
        text = page.read_text(encoding="utf-8")
    except OSError as exc:
        return [f"{rel}: unreadable ({exc})"]

    if len(rel.split("/")) > 3:
        problems.append(f"{rel}: navigation depth exceeds 3 levels")

    titles = [line[2:].strip() for line in text.splitlines() if line.startswith("# ")]
    if len(titles) != 1:
        problems.append(f"{rel}: expected exactly one level-1 title")
    else:
        title = titles[0]
        if EMOJI.search(title) or BAD_TITLE.search(title):
            problems.append(f"{rel}: title must be sentence case without status or version: {title!r}")

    if "## Related" not in text:
        if strict_related:
            problems.append(f"{rel}: missing ## Related section")
    else:
        tail = text.split("## Related", 1)[1]
        if not re.search(r"\[[^\]]+\]\([^)]+\)", tail):
            problems.append(f"{rel}: ## Related needs at least one relative link")

    return problems


def legacy_pages(base: Path) -> list[Path]:
    return [
        page
        for child in sorted(base.iterdir())
        if child.is_dir() and LEGACY_ROOT.match(child.name)
        for page in sorted(child.rglob("*.md"))
    ]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail on new-guide violations")
    parser.add_argument("--legacy", action="store_true", help="report legacy tree without failing")
    parser.add_argument("--self-test", action="store_true", help="prove the checker is non-vacuous")
    args = parser.parse_args()
    if not (args.check or args.legacy or args.self_test):
        parser.error("choose --check, --legacy or --self-test")

    if args.self_test:
        return self_test()

    violations: list[str] = []
    for page in guide_pages(SRC, GUIDES):
        violations.extend(check_page(page, SRC))
    if args.legacy:
        for page in legacy_pages(SRC):
            for item in check_page(page, SRC, strict_related=False):
                violations.append("LEGACY " + item)

    if violations:
        for item in violations[:60]:
            print(f"STYLE: {item}")
        if len(violations) > 60:
            print(f"STYLE: ... and {len(violations) - 60} more")
        if args.check:
            print(f"botbook_style: FAIL — {len(violations)} style violation(s)")
            return 1
    if args.check:
        print(f"botbook_style: OK — {len(guide_pages(SRC, GUIDES))} new-tree pages conform")
    return 0


def self_test() -> int:
    """Build a tiny tree: a clean page passes, each broken shape is caught."""
    with tempfile.TemporaryDirectory(prefix="botbook-style-") as tmp:
        base = Path(tmp)
        (base / "lite").mkdir()
        good = base / "lite" / "01-start.md"
        good.write_text("# Start using GB Lite\n\nBody.\n\n## Related\n\n- [Next](./02-next.md)\n", encoding="utf-8")
        if check_page(good, base):
            print("SELFTEST clean page was rejected")
            return 1

        bad = base / "lite" / "Bad Name 2026.md"
        bad.write_text(
            "# Chapter 1: Thing 🟡 BETA v2.0\n\nBody.\n",
            encoding="utf-8",
        )
        found = " ".join(check_page(bad, base))
        for marker in ("filename", "title", "Related"):
            if marker not in found:
                print(f"SELFTEST missing detection: {marker}")
                return 1
    print("botbook_style: self-test OK — filename, title and Related cases detected")
    return 0


if __name__ == "__main__":
    sys.exit(main())
