#!/usr/bin/env python3
"""Merge content.en.p*.json part files into an edition's toc.json page_content.

Usage:
    python3 scripts/merge_botbook_edition_content.py lite
    python3 scripts/merge_botbook_edition_content.py standard ops dev lite

Reads botbook/editions/<book>/content.en.p*.json (slug -> English markdown),
validates coverage against the TOC, writes page_content[slug]["en"], and keeps
a backup of the previous toc.json next to it.
"""
from __future__ import annotations

import json
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EDITIONS = ROOT / "botbook" / "editions"


def merge(book: str) -> int:
    edition = EDITIONS / book
    toc_path = edition / "toc.json"
    data = json.loads(toc_path.read_text(encoding="utf-8"))

    toc_slugs = [page["slug"] for part in data["parts"] for page in part["pages"]]
    toc_set = set(toc_slugs)
    assert len(toc_set) == len(toc_slugs), f"{book}: duplicate slugs in TOC"

    bodies: dict[str, str] = {}
    part_files = sorted(edition.glob("content.en.p*.json"))
    if not part_files:
        print(f"merge[{book}]: no content.en.p*.json files found", file=sys.stderr)
        return 1
    for path in part_files:
        chunk = json.loads(path.read_text(encoding="utf-8"))
        for slug, body in chunk.items():
            if slug in bodies:
                print(f"merge[{book}]: {slug} defined twice", file=sys.stderr)
                return 1
            if slug not in toc_set:
                print(f"merge[{book}]: {slug} is not in the TOC", file=sys.stderr)
                return 1
            if not isinstance(body, str) or not body.strip():
                print(f"merge[{book}]: {slug} has an empty body", file=sys.stderr)
                return 1
            bodies[slug] = body.strip()

    missing = sorted(toc_set - set(bodies))
    if missing:
        print(f"merge[{book}]: missing pages: {missing}", file=sys.stderr)
        return 1

    backup = Path("/tmp") / f"botbook-{book}-toc.json.bak"
    shutil.copyfile(toc_path, backup)

    page_content = data.setdefault("page_content", {})
    changed = 0
    words_before = words_after = 0
    for slug in toc_slugs:
        entry = page_content.setdefault(slug, {})
        old = entry.get("en", "")
        words_before += len(old.split())
        entry["en"] = bodies[slug]
        words_after += len(bodies[slug].split())
        if old.strip() != bodies[slug]:
            changed += 1

    toc_path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    counts = sorted(len(bodies[s].split()) for s in toc_slugs)
    print(
        f"merge[{book}]: {len(bodies)} pages ({changed} changed), "
        f"words {words_before} -> {words_after}, "
        f"min {counts[0]} / median {counts[len(counts) // 2]} / max {counts[-1]} "
        f"(backup: {backup})"
    )
    return 0


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    for book in sys.argv[1:]:
        code = merge(book)
        if code:
            return code
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
