#!/usr/bin/env python3
"""Shared paths and helpers for the generated BotBook reference pages.

`gen_catalogs.py` is the entry point for the catalogs; `gen_connector_catalog.py`
and `gen_skills_catalog.py` own one catalog each. `insert_toc` is used by every
reference generator (`gen_schema_reference`, `gen_api_reference`,
`gen_basic_reference`, `gen_catalogs`) so a long generated page carries a table
of contents without anyone editing the page by hand. Everything here is pure:
no timestamps, no network, sorted output, so a re-run is byte-identical.
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "botserver" / "src" / "apps" / "integration_catalog"
ADAPTERS = ROOT / "botserver" / "crates" / "botintegrations" / "src" / "providers"
SKILLS = ROOT / "botskills"
BOOK = ROOT / "botbook" / "src"
CONN_DIR = BOOK / "06-channels" / "connectors"
SKILLS_PAGE = BOOK / "13-ai-os" / "skills-catalog.md"
SUMMARY = BOOK / "SUMMARY.md"

CONN_BEGIN = "<!-- BEGIN GENERATED CONNECTOR CATALOG -->"
CONN_END = "<!-- END GENERATED CONNECTOR CATALOG -->"
SKILL_BEGIN = "<!-- BEGIN GENERATED SKILLS CATALOG -->"
SKILL_END = "<!-- END GENERATED SKILLS CATALOG -->"

MAX_PAGE_LINES = 400


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def cell(text: str) -> str:
    """Escape a value for a Markdown table cell."""
    return text.replace("|", "\\|").replace("\n", " ").strip()


def anchor(text: str) -> str:
    """mdBook heading slug for `text`."""
    slug = re.sub(r"[^\w\s-]", "", text.lower()).strip()
    return re.sub(r"\s+", "-", slug)


def update_summary(current: str, block: str, begin: str, end: str, anchor_line: str) -> str:
    """Replace the generated block, or insert it after `anchor_line` once."""
    if begin in current and end in current:
        start = current.index(begin)
        stop = current.index(end) + len(end) + 1
        return current[:start] + block + current[stop:]
    marker = anchor_line + "\n"
    if marker not in current:
        return current + "\n" + block
    return current.replace(marker, marker + block, 1)


# ─── table of contents for long generated pages ───────────────────────────────
#
# A generated reference page past 2,000 words is unreadable without a map. The
# page builders below add one block of links after the intro; the pages are
# never edited by hand, so the block has to come from the generator.

TOC_TITLE = "## Table of Contents"
TOC_MIN_WORDS = 2000   # whitespace token count of the markdown (same as `wc -w`)
TOC_MIN_HEADINGS = 3   # fewer sections than this leaves nothing useful to list
SECTION_RE = re.compile(r"^(##|###)\s+(.+?)\s*$")


def heading_id(title: str) -> str:
    """The id mdBook assigns to a heading: keep letters, digits, `_`, `-`, space.

    Unlike `anchor` this does not collapse runs of spaces, because mdBook does
    not either ("Totals — 101 …" renders as `totals--101-…`).
    """
    kept = "".join(ch for ch in title.lower() if ch.isalnum() or ch in "_- ")
    return kept.replace(" ", "-")


def sections(body: str) -> list[tuple[int, str, str]]:
    """(level, title, anchor) for every `##`/`###` heading outside code fences."""
    found: list[tuple[int, str, str]] = []
    fenced = False
    for line in body.splitlines():
        if line.startswith("```"):
            fenced = not fenced
        elif not fenced:
            match = SECTION_RE.match(line)
            if match:
                found.append((len(match.group(1)), match.group(2), heading_id(match.group(2))))
    return found


def insert_toc(body: str) -> str:
    """Insert a table of contents after the intro of a long generated page.

    Returns the body unchanged when it is not over `TOC_MIN_WORDS`, when it has
    fewer than `TOC_MIN_HEADINGS` sections (a pure table has nothing to list),
    or when it already carries a TOC.
    """
    if TOC_TITLE in body or len(body.split()) <= TOC_MIN_WORDS:
        return body
    headings = sections(body)
    if len(headings) < TOC_MIN_HEADINGS:
        return body
    lines = body.splitlines()
    insert_at, fenced = len(lines), False
    for index, line in enumerate(lines):
        if line.startswith("```"):
            fenced = not fenced
        elif not fenced and re.match(r"^#{2,3} ", line):
            insert_at = index
            break
    block = [TOC_TITLE, ""]
    nested = any(level == 2 for level, _, _ in headings)
    for level, title, slug in headings:
        indent = "  " if nested and level == 3 else ""
        block.append(f"{indent}- [{title}](#{slug})")
    block.append("")
    tail = "\n" if body.endswith("\n") else ""
    return "\n".join(lines[:insert_at] + block + lines[insert_at:]) + tail
