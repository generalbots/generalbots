#!/usr/bin/env python3
"""Generate BotBook's four-book navigation and chapter contents pages.

The book has exactly four self-contained guides, in this order:

    Lite      index.md + lite/**
    Standard  desktop/**
    Admin     admin/**
    Dev       dev/**

``NAV.md`` contains only book names and short, readable chapter names. Each
chapter has one ``Contents`` link to a generated ``*/contents/*.md`` page that
lists its articles. ``SUMMARY.md`` keeps the full tree so the guards can verify
that every published page is reachable. Both files are generated here so a page
cannot be published under the wrong book and a legacy chapter cannot reappear
by hand.

Usage
-----
    python3 scripts/gen_botbook_nav.py            # write SUMMARY.md, NAV.md and contents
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

TOC_FOLDER = "contents"

# Reader-facing names for the generated chapter nodes. No numbers, no status
# badges, no legacy "Chapter N:" prefixes — just the name of the task.
CHAPTER_LABELS = {
    ("lite", "overview"): "GB Lite guide",
    ("desktop", "overview"): "Overview",
    ("desktop", "reference"): "Help & reference",
    ("desktop", "getting-started"): "Quick start",
    ("desktop", "interface"): "User interface",
    ("desktop", "office"): "Office suite",
    ("admin", "overview"): "Get started",
    ("admin", "channels"): "Channels",
    ("admin", "security"): "Security",
    ("admin", "deploy"): "Deployment",
    ("admin", "scale"): "Scaling",
    ("dev", "overview"): "Start here",
    ("dev", "architecture"): "Architecture",
    ("dev", "basic"): "BASIC scripting",
    ("dev", "api"): "REST API",
    ("dev", "multi-agent"): "Agents",
    ("dev", "knowledge-ai"): "Knowledge & AI",
    ("dev", "ai-os"): "AI OS",
    ("dev", "reference"): "Reference",
}

# Chapter order follows the reader's path, not the old chapter numbers.
CHAPTER_ORDER = {
    "lite": ["overview"],
    "desktop": ["overview", "getting-started", "interface", "office", "reference"],
    "admin": ["overview", "channels", "security", "deploy", "scale"],
    "dev": ["overview", "architecture", "basic", "api", "multi-agent",
            "knowledge-ai", "ai-os", "reference"],
}

CHAPTER_PREFIX = re.compile(r"^Chapter\s+\d+\s*[:–—-]\s*", re.I)
STATUS_MID = re.compile(
    r"\s*[🟡🔴🟢⚪📊]\s*"
    r"(?:BETA|PREVIEW|IN TEST|IN PROGRESS|GA|STABLE)"
    r"(?:\s*\([^)]*\))?\s*[—–-]\s*",
    re.I,
)
STATUS_SUFFIX = re.compile(
    r"\s*[🟡🔴🟢⚪📊]?\s*"
    r"(?:BETA|PREVIEW(?:\s*[—–-]\s*IN TEST)?|IN TEST|IN PROGRESS|GA|STABLE)\s*$",
    re.I,
)
SKIP = {"SUMMARY.md", "NAV.md"}


def guide_of(rel: Path) -> str | None:
    if rel.as_posix() == "index.md":
        return "lite"
    first = rel.parts[0]
    return first if first in {"lite", "desktop", "admin", "dev"} else None


def clean_title(text: str) -> str:
    text = CHAPTER_PREFIX.sub("", text).strip()
    text = STATUS_MID.sub(" — ", text)
    return STATUS_SUFFIX.sub("", text).strip()


def title_of(path: Path) -> str:
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith("# "):
            title = clean_title(line[2:])
            return title.replace("[", r"\[").replace("]", r"\]")
    return path.stem.replace("-", " ").replace("_", " ").title()


def chapter_title(guide: str, key: str, folder: Path | None) -> str:
    label = CHAPTER_LABELS.get((guide, key))
    if label:
        return label
    if folder:
        for name in ("index.md", "README.md"):
            candidate = folder / name
            if candidate.is_file():
                return title_of(candidate)
        return folder.name.replace("-", " ").title()
    return key.replace("-", " ").title()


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
    is_index = 0 if path.name in {"index.md", "README.md"} else 1
    return (is_index, order.get(rel.as_posix(), 10**9), path.name)


def direct_pages(guide_dir: Path, guide: str) -> list[Path]:
    pages = [p for p in guide_dir.glob("*.md") if p.name not in SKIP]
    if guide == "lite" and (BOOK / "index.md").is_file():
        pages.append(BOOK / "index.md")
    return pages


def loose_key(guide: str, path: Path) -> str:
    """Loose guide-root pages become one overview and one reference chapter."""
    if path.name == "index.md":
        return "overview"
    if guide == "desktop" and not re.match(
            r"^(find-an-app|chat|files-and-office|organize-work|communicate|business-apps)\.md$",
            path.name):
        return "reference"
    return "overview"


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
    """One page that is the table of contents for a sidebar chapter."""
    start = str(Path(toc_rel).parent)

    def relative(target: str) -> str:
        out = os.path.relpath(target, start=start).replace(os.sep, "/")
        return out if out.startswith(".") else "./" + out

    guide_index = "index.md" if guide == "lite" else f"{guide}/index.md"
    lines = [
        f"# {section}",
        "",
        f"Articles in the **{book_title}** guide under **{section}**.",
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

        sections: list[tuple[str, str, list[Path]]] = []
        direct = direct_pages(guide_dir, guide)
        direct.sort(key=lambda p: page_key(p, p.relative_to(BOOK), order))
        groups: dict[str, list[Path]] = {}
        for path in direct:
            groups.setdefault(loose_key(guide, path), []).append(path)
        for key, paths in groups.items():
            if paths:
                sections.append((chapter_title(guide, key, None), key, paths))

        for folder in chapter_dirs(guide_dir, guide):
            pages = sorted(
                (p for p in folder.rglob("*.md") if p.name not in SKIP),
                key=lambda p: page_key(p, p.relative_to(BOOK), order),
            )
            if pages:
                sections.append((chapter_title(guide, folder.name, folder),
                                 folder.name, pages))

        # Loose chapters and chapter folders share one reader-first order.
        order_list = CHAPTER_ORDER.get(guide, [])
        sections.sort(
            key=lambda item: (0, order_list.index(item[1]), item[1])
            if item[1] in order_list else (1, 0, item[1])
        )

        for section, key, paths in sections:
            rels = [(title_of(path), path.relative_to(BOOK).as_posix())
                    for path in paths]
            toc_rel = f"{guide}/{TOC_FOLDER}/{slug(key)}.md"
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
    """Books and collapsible chapters; each chapter holds one Contents link."""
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
            if STATUS_SUFFIX.search(line.lstrip("#- ")) or STATUS_MID.search(line.lstrip("#- ")):
                problems.append(f"status badge in {title}: {line.strip()}")

    nav_text = NAV.read_text(encoding="utf-8") if NAV.is_file() else ""
    nav_pages = re.findall(r"\]\(\./([^)#]+)\)", nav_text)
    contents_prefixes = tuple(f"{guide}/{TOC_FOLDER}/" for _, guide in BOOKS)
    if nav_pages and any(not rel.startswith(contents_prefixes) for rel in nav_pages):
        problems.append("NAV.md lists article links; only chapter Contents belong in the sidebar")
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
        print(f"gen_botbook_nav: OK — 4 books, 4 tabs, "
              f"{len(toc_pages)} chapter TOCs, {len(tree)} SUMMARY entries")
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
    print(f"gen_botbook_nav: wrote SUMMARY.md, NAV.md and {len(toc_pages)} chapter TOCs")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
