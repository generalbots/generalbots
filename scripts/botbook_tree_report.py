#!/usr/bin/env python3
"""Report the shape of the BotBook four-book tree.

Usage:
    python3 scripts/botbook_tree_report.py
    python3 scripts/botbook_tree_report.py --check   # fail on any structural debt
"""

from __future__ import annotations

import argparse
import re
from collections import Counter
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "botbook/src"
SUMMARY = SRC / "SUMMARY.md"
MAP = ROOT / "botbook/ia-map.yml"
SKIP = {"SUMMARY.md", "NAV.md"}
GUIDES = ("lite", "desktop", "admin", "dev")
LEGACY = re.compile(r"^\d{2}-|^[1-4]-user-|^user/|^contact/")


def guide_of(rel: str) -> str | None:
    first = rel.split("/", 1)[0]
    return first if first in GUIDES else ("lite" if rel == "index.md" else None)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()

    pages = sorted(p.relative_to(SRC).as_posix() for p in SRC.rglob("*.md")
                   if p.name not in SKIP and '/contents/' not in p.relative_to(SRC).as_posix())
    legacy = [p for p in pages if LEGACY.match(p)]
    per_root = Counter(guide_of(p) or "other" for p in pages)

    summary = SUMMARY.read_text(encoding="utf-8").splitlines()
    sections: dict[str, list[str]] = {}
    current: str | None = None
    for line in summary:
        heading = re.match(r"^# (.+)", line)
        if heading:
            current = heading.group(1)
            sections[current] = []
        elif current and (link := re.search(r"\]\(\./([^)#]+)\)", line)):
            sections[current].append(link.group(1))

    chapter = re.compile(r"Chapter\s+\d+", re.I)
    nav_legacy = [p for links in sections.values() for p in links if LEGACY.match(p)]
    nav_chapters = [line.strip() for line in summary if chapter.search(line)]
    nav_dupes = [p for p, n in Counter(
        p for links in sections.values() for p in links).items() if n > 1]

    rows = yaml.safe_load(MAP.read_text(encoding="utf-8"))
    active = [r["new"] for r in rows if r["action"] in {"keep", "rewrite", "generate"}]
    missing = [r for r in active if not (SRC / r).is_file()]
    outside = [r for r in active if guide_of(r) is None]

    print(f"botbook_tree_report: {len(pages)} pages; per root "
          f"{dict((g, per_root[g]) for g in (*GUIDES, 'other'))}")
    print(f"  nav sections: {[(k, len(v)) for k, v in sections.items()]}")
    print(f"  legacy pages: {len(legacy)}; legacy nav links: {len(nav_legacy)}; "
          f"Chapter N lines: {len(nav_chapters)}; duplicated nav links: {len(nav_dupes)}")
    print(f"  ia-map: {len(rows)} rows, {len(set(active))} published targets; "
          f"missing: {len(missing)}; outside guides: {len(outside)}")

    problems = []
    if legacy:
        problems.append(f"{len(legacy)} legacy pages remain under NN-topic roots")
    if list(sections) != ["Lite", "Standard", "Admin", "Dev"]:
        problems.append(f"unexpected nav sections: {list(sections)}")
    if nav_legacy:
        problems.append(f"legacy links in nav: {nav_legacy[:5]}")
    if nav_chapters:
        problems.append(f"Chapter N lines in nav: {nav_chapters[:5]}")
    if nav_dupes:
        problems.append(f"duplicated nav links: {nav_dupes[:5]}")
    if missing:
        problems.append(f"ia-map targets missing: {missing[:5]}")
    if outside:
        problems.append(f"ia-map targets outside guides: {outside[:5]}")
    if problems:
        for p in problems:
            print("  FAIL", p)
        return 1 if args.check else 0
    print("botbook_tree_report: OK — four self-contained books, no legacy chapters")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
