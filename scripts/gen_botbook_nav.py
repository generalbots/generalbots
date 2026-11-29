#!/usr/bin/env python3
"""Generate BotBook's four-book navigation and section tables of contents.

The book has exactly four self-contained guides, in this order:

    Lite      index.md + lite/**
    Standard  desktop/**
    Admin     admin/**
    Dev       dev/**

Only chapter/section names go in ``NAV.md`` (the left sidebar). Each section
links to a generated ``_toc/*.md`` page that lists its articles, so the sidebar
stays short and collapsible while every article stays reachable. ``SUMMARY.md``
keeps the full tree for the guards. Both files are generated here so a page
cannot be published under the wrong book and a legacy chapter cannot reappear
by hand.

Usage
-----
    python3 scripts/gen_botbook_nav.py            # write SUMMARY.md, NAV.md and TOCs
    python3 scripts/gen_botbook_nav.py --check    # exit 1 when any is stale/malformed
"""

from __future__ import annotations

import argparse
import os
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

# Reader-facing tab names differ from two folder names; no source rename.
FIRST_GROUP = {
    "lite": "Start here",
    "desktop": "Start here",
    "admin": "Run the server",
    "dev": "Developer path",
}
OTHER_GROUP = "Help and reference"
TOC_FOLDER = "_toc"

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


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-") or "section"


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


def direct_group(guide: str, path: Path) -> str:
    """Group loose guide-root pages so no book starts with a flat list."""
    if guide == "lite" or re.match(r"^\d{2}-", path.name) or path.name == "index.md":
        return FIRST_GROUP[guide]
    return OTHER_GROUP


def chapter_dirs(guide_dir: Path, guide: str) -> list[Path]:
    order = CHAPTER_ORDER.get(guide, [])
    dirs = [p for p in guide_dir.iterdir()
            if p.is_dir() and p.name != TOC_FOLDER]
    return sorted(
        dirs,
        key=lambda p: (0, order.index(p.name), p.name) if p.name in order
        else (1, 0, p.name),
    )


def toc_body(book_title: str, guide: str, section: str, toc_rel: str,
             links: list[tuple[str, str]]) -> str:
    """One page that is the table of contents for a sidebar section."""
    start = str(Path(toc_rel).parent)

    def relative(target: str) -> str:
        out = os.path.relpath(target, start=start).replace(os.sep, "/")
        return out if out.startswith(".") else "./" + out

    guide_index = "index.md" if guide == "lite" else f"{guide}/index.md"
    lines = [
        f"# Contents — {section}",
        "",
        f"Articles in the **{book_title}** guide under **{section}**. "
        "This is the table of contents for that sidebar section.",
        "",
    ]
    lines += [f"- [{title}]({relative(rel)})" for title, rel in links]
    lines += ["", "## Related", "", f"- [{book_title} guide]({relative(guide_index)})"]
    return "\n".join(lines) + "\n"


def build() -> tuple[str, str, dict[str, str], list[tuple[int, str, str | None]]]:
    order = old_order()
    tree: list[tuple[int, str, str | None]] = []
    nav_tree: list[tuple[int, str, str | None]] = []
    toc_pages: dict[str, str] = {}
    seen: dict[str, int] = {}

    for book_title, guide in BOOKS:
        guide_dir = BOOK / guide
        tree.append((0, book_title, None))
        nav_tree.append((0, book_title, None))

        sections: list[tuple[str, str, list[tuple[str, str]]]] = []
        direct = direct_pages(guide_dir, guide)
        direct.sort(key=lambda p: page_key(p, p.relative_to(BOOK), order))
        groups: dict[str, list[Path]] = {}
        for path in direct:
            groups.setdefault(direct_group(guide, path), []).append(path)
        for group_title, paths in groups.items():
            sections.append((group_title, slug(group_title), paths))

        for folder in chapter_dirs(guide_dir, guide):
            pages = sorted(
                (p for p in folder.rglob("*.md") if p.name not in SKIP),
                key=lambda p: page_key(p, p.relative_to(BOOK), order),
            )
            if pages:
                sections.append((chapter_title(folder), folder.name, pages))

        for section, section_slug, paths in sections:
            rels = [(title_of(path), path.relative_to(BOOK).as_posix())
                    for path in paths]
            toc_rel = f"{guide}/{TOC_FOLDER}/{slug(section_slug)}.md"
            tree.append((1, section, None))
            tree.append((2, "Table of contents", toc_rel))
            nav_tree.append((1, section, None))
            nav_tree.append((2, "Contents", toc_rel))
            seen[toc_rel] = seen.get(toc_rel, 0) + 1
            for title, rel in rels:
                tree.append((2, title, rel))
                seen[rel] = seen.get(rel, 0) + 1
            toc_pages[toc_rel] = toc_body(book_title, guide, section, toc_rel, rels)

    duplicates = sorted(rel for rel, count in seen.items() if count > 1)
    if duplicates:
        raise SystemExit(f"gen_botbook_nav: page listed twice: {duplicates[:10]}")

    actual = {p.relative_to(BOOK).as_posix() for p in BOOK.rglob("*.md")
              if p.name not in SKIP}
    missing = sorted(actual - set(seen))
    if missing:
        raise SystemExit(f"gen_botbook_nav: page outside the four books: {missing[:10]}")

    return render_summary(tree), render_nav(nav_tree), toc_pages, tree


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
    """Books and collapsible sections; each section holds one Contents link."""
    lines = ["<!--nav-->", ""]
    for level, title, href in tree:
        if level == 0:
            lines.append(f"- {title}")
        elif level == 1:
            lines.append(f"    - {title}" if href is None
                         else f"    - [{title}](./{href})")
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

    nav_text = NAV.read_text(encoding="utf-8") if NAV.is_file() else ""
    nav_pages = re.findall(r"\]\(\./([^)#]+)\)", nav_text)
    if nav_pages and any(not rel.startswith(("lite/_toc/", "desktop/_toc/",
                                             "admin/_toc/", "dev/_toc/"))
                         for rel in nav_pages):
        problems.append("NAV.md lists article links; only section TOCs belong in the sidebar")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true",
                        help="exit 1 when SUMMARY.md, NAV.md or a TOC page is stale/malformed")
    args = parser.parse_args()

    summary, nav, toc_pages, tree = build()
    stale = []
    if not SUMMARY.is_file() or SUMMARY.read_text(encoding="utf-8") != summary:
        stale.append("botbook/src/SUMMARY.md")
    if not NAV.is_file() or NAV.read_text(encoding="utf-8") != nav:
        stale.append("botbook/src/NAV.md")
    for rel, body in toc_pages.items():
        path = BOOK / rel
        if not path.is_file() or path.read_text(encoding="utf-8") != body:
            stale.append(f"botbook/src/{rel}")

    if args.check:
        problems = stale[:20] + shape_problems()
        if len(stale) > 20:
            problems.append(f"... and {len(stale) - 20} more stale file(s)")
        for problem in problems:
            print(f"gen_botbook_nav: {problem}")
        if problems:
            return 1
        print(f"gen_botbook_nav: OK — 4 books, {len(BOOKS)} tabs, "
              f"{len(toc_pages)} section TOCs, {len(tree)} SUMMARY entries")
        return 0

    SUMMARY.write_text(summary, encoding="utf-8")
    NAV.write_text(nav, encoding="utf-8")
    for rel, body in toc_pages.items():
        path = BOOK / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(body, encoding="utf-8")
    problems = shape_problems()
    if problems:
        for problem in problems:
            print(f"gen_botbook_nav: {problem}", file=sys.stderr)
        return 1
    print(f"gen_botbook_nav: wrote SUMMARY.md, NAV.md and {len(toc_pages)} section TOCs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
