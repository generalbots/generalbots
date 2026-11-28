#!/usr/bin/env python3
"""Generate BotBook's four-book navigation from the filesystem.

The book has exactly four self-contained guides, in this order:

    Lite      index.md + lite/**
    Standard  desktop/**
    Admin     admin/**
    Dev       dev/**

``SUMMARY.md`` is the guard's source of truth; ``NAV.md`` is the single list
that ``mkdocs-literate-nav`` renders. Both are generated here so a page cannot
be published under the wrong book and a legacy chapter cannot reappear by hand.

Usage
-----
    python3 scripts/gen_botbook_nav.py            # write SUMMARY.md and NAV.md
    python3 scripts/gen_botbook_nav.py --check    # exit 1 when they are stale
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BOOK = ROOT / "botbook" / "src"
SUMMARY = BOOK / "SUMMARY.md"
NAV = BOOK / "NAV.md"

BOOKS = [
    ("Lite", "lite"),
    ("Standard", "desktop"),
    ("Admin", "admin"),
    ("Dev", "dev"),
]

# The reader-facing tab names differ from the folder names for the first two
# books: the source tree keeps `lite/` and `desktop/` (no renames).
FIRST_GROUP = {
    "lite": "Start here",
    "desktop": "Start here",
    "admin": "Run the server",
    "dev": "Developer path",
}
OTHER_GROUP = "Help and reference"


def direct_group(guide: str, path: Path) -> str:
    """Group loose guide-root pages so no book starts with a flat list."""
    if guide == "lite" or re.match(r"^\d{2}-", path.name) or path.name == "index.md":
        return FIRST_GROUP[guide]
    return OTHER_GROUP

# Chapter order follows the reader's path, not the old chapter numbers.
CHAPTER_ORDER = {
    "desktop": ["getting-started", "interface", "office"],
    "admin": ["channels", "security", "deploy", "scale"],
    "dev": ["architecture", "basic", "api", "multi-agent", "knowledge-ai",
            "ai-os", "reference"],
}

CHAPTER_PREFIX = re.compile(r"^Chapter\s+\d+\s*[:–—-]\s*", re.I)
SKIP = {"SUMMARY.md", "NAV.md"}


def guide_of(rel: Path) -> str | None:
    if rel.as_posix() == "index.md":
        return "lite"
    first = rel.parts[0]
    return first if first in {"lite", "desktop", "admin", "dev"} else None


def title_of(path: Path) -> str:
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith("# "):
            title = CHAPTER_PREFIX.sub("", line[2:]).strip()
            return title.replace("[", r"\[").replace("]", r"\]")
    return path.stem.replace("-", " ").replace("_", " ").title()


def chapter_title(folder: Path) -> str:
    for name in ("README.md", "index.md"):
        candidate = folder / name
        if candidate.is_file():
            return title_of(candidate)
    return folder.name.replace("-", " ").title()


def old_order() -> dict[str, int]:
    """Keep the curated order from the previous SUMMARY.md when possible."""
    if not SUMMARY.is_file():
        return {}
    order: dict[str, int] = {}
    for index, line in enumerate(SUMMARY.read_text(encoding="utf-8").splitlines()):
        match = re.search(r"\]\((\./[^)#]+)\)", line)
        if match:
            rel = match.group(1)[2:]
            order.setdefault(rel, index)
    return order


def page_key(path: Path, rel: Path, order: dict[str, int]) -> tuple:
    numeric = re.match(r"(\d+)-", path.name)
    is_index = 0 if path.name in {"README.md", "index.md"} else 1
    return (is_index, order.get(rel.as_posix(), 10**9),
            int(numeric.group(1)) if numeric else 10**6, path.name)


def direct_pages(guide_dir: Path, guide: str) -> list[Path]:
    pages = [p for p in guide_dir.glob("*.md") if p.name not in SKIP]
    if guide == "lite" and (BOOK / "index.md").is_file():
        pages.append(BOOK / "index.md")
    return pages


def chapter_dirs(guide_dir: Path, guide: str) -> list[Path]:
    order = CHAPTER_ORDER.get(guide, [])
    dirs = [p for p in guide_dir.iterdir() if p.is_dir()]
    return sorted(
        dirs,
        key=lambda p: (0, order.index(p.name), p.name) if p.name in order
        else (1, 0, p.name),
    )


def build() -> tuple[str, str, list[tuple[int, str, str | None]]]:
    order = old_order()
    tree: list[tuple[int, str, str | None]] = []
    seen: dict[str, int] = {}

    for book_title, guide in BOOKS:
        guide_dir = BOOK / guide
        tree.append((0, book_title, None))

        direct = direct_pages(guide_dir, guide)
        direct.sort(key=lambda p: page_key(p, p.relative_to(BOOK), order))
        groups: dict[str, list[Path]] = {}
        for path in direct:
            groups.setdefault(direct_group(guide, path), []).append(path)
        for group_title, paths in groups.items():
            tree.append((1, group_title, None))
            for path in paths:
                rel = path.relative_to(BOOK).as_posix()
                tree.append((2, title_of(path), rel))
                seen[rel] = seen.get(rel, 0) + 1

        for folder in chapter_dirs(guide_dir, guide):
            pages = sorted(
                (p for p in folder.rglob("*.md") if p.name not in SKIP),
                key=lambda p: page_key(p, p.relative_to(BOOK), order),
            )
            if not pages:
                continue
            tree.append((1, chapter_title(folder), None))
            for path in pages:
                rel = path.relative_to(BOOK).as_posix()
                tree.append((2, title_of(path), rel))
                seen[rel] = seen.get(rel, 0) + 1

    duplicates = sorted(rel for rel, count in seen.items() if count > 1)
    if duplicates:
        raise SystemExit(f"gen_botbook_nav: page listed twice: {duplicates[:10]}")

    actual = {p.relative_to(BOOK).as_posix() for p in BOOK.rglob("*.md")
              if p.name not in SKIP}
    missing = sorted(actual - set(seen))
    if missing:
        raise SystemExit(f"gen_botbook_nav: page outside the four books: {missing[:10]}")

    summary_lines = render_summary(tree)
    nav_lines = render_nav(tree)
    return summary_lines, nav_lines, tree


def render_summary(tree: list[tuple[int, str, str | None]]) -> str:
    lines: list[str] = []
    for level, title, href in tree:
        if level == 0:
            if lines:
                lines.append("")
            lines.append(f"# {title}")
            lines.append("")
        elif level == 1 and href is None:
            if lines and lines[-1] != "":
                lines.append("")
            lines.append(f"## {title}")
            lines.append("")
        elif level == 1:
            lines.append(f"- [{title}](./{href})")
        else:
            lines.append(f"   - [{title}](./{href})")
    return "\n".join(lines).rstrip() + "\n"


def render_nav(tree: list[tuple[int, str, str | None]]) -> str:
    lines = ["<!--nav-->", ""]
    for level, title, href in tree:
        if level == 0:
            lines.append(f"- {title}")
        elif level == 1 and href is None:
            lines.append(f"    - {title}")
        elif level == 1:
            lines.append(f"    - [{title}](./{href})")
        else:
            lines.append(f"        - [{title}](./{href})")
    return "\n".join(lines).rstrip() + "\n"


def shape_problems() -> list[str]:
    problems: list[str] = []
    text = SUMMARY.read_text(encoding="utf-8") if SUMMARY.is_file() else ""
    sections = re.split(r"^# ", text, flags=re.M)[1:]
    if len(sections) != 4:
        problems.append(f"SUMMARY.md has {len(sections)} top-level books, expected 4")
    for section in sections:
        lines = section.splitlines()
        title = lines[0].strip()
        links = re.findall(r"\]\((\./[^)#]+)\)", section)
        if title == "Lite":
            bad = [link for link in links
                   if link[2:] != "index.md" and not link[2:].startswith("lite/")]
            if bad:
                problems.append(f"Lite contains non-Lite pages: {bad[:5]}")
        elif title in {"Standard", "Admin", "Dev"}:
            prefix = "./desktop/" if title == "Standard" else f"./{title.lower()}/"
            bad = [link for link in links if not link.startswith(prefix)]
            if bad:
                problems.append(f"{title} contains pages from another book: {bad[:5]}")
        else:
            problems.append(f"unexpected book heading: {title!r}")
        for line in lines:
            if re.match(r"^#+\s+Chapter\s+\d+", line, re.I):
                problems.append(f"legacy chapter heading in {title}: {line.strip()}")
            if re.search(r"\]\([^)]*Chapter\s+\d+", line, re.I):
                problems.append(f"legacy chapter link in {title}: {line.strip()}")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true",
                        help="exit 1 when SUMMARY.md or NAV.md is stale or malformed")
    args = parser.parse_args()

    summary, nav, tree = build()
    stale = []
    if not SUMMARY.is_file() or SUMMARY.read_text(encoding="utf-8") != summary:
        stale.append("botbook/src/SUMMARY.md")
    if not NAV.is_file() or NAV.read_text(encoding="utf-8") != nav:
        stale.append("botbook/src/NAV.md")

    if args.check:
        problems = stale + shape_problems()
        for problem in problems:
            print(f"gen_botbook_nav: {problem}")
        if problems:
            return 1
        print(f"gen_botbook_nav: OK — 4 books, {len(tree)} nav entries")
        return 0

    SUMMARY.write_text(summary, encoding="utf-8")
    NAV.write_text(nav, encoding="utf-8")
    problems = shape_problems()
    if problems:
        for problem in problems:
            print(f"gen_botbook_nav: {problem}", file=sys.stderr)
        return 1
    print(f"gen_botbook_nav: wrote SUMMARY.md and NAV.md "
          f"({len(tree)} nav entries, 4 books)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
