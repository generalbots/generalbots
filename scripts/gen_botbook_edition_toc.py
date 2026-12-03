#!/usr/bin/env python3
"""Generate per-locale SUMMARY files for every BotBook edition.

Canonical source: botbook/editions/<edition>/toc.json
Output:
    SUMMARY.md          (default locale)
    SUMMARY.<locale>.md (all other locales)

Usage:
    python3 scripts/gen_botbook_edition_toc.py
    python3 scripts/gen_botbook_edition_toc.py --check
    python3 scripts/gen_botbook_edition_toc.py --stats
    python3 scripts/gen_botbook_edition_toc.py --edition lite
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EDITIONS = ROOT / "botbook" / "editions"


def load(path: Path) -> dict:
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def validate(data: dict, label: str) -> list[str]:
    errors: list[str] = []
    locales = data.get("locales", [])
    codes = [entry.get("code") for entry in locales]
    if not codes:
        return [f"{label}: no locales"]
    if len(codes) != len(set(codes)):
        errors.append(f"{label}: duplicate locale code")
    default = data.get("default_locale")
    if default not in codes:
        errors.append(f"{label}: default_locale {default!r} is not in locales")
    part_ids: set[str] = set()
    slugs: set[str] = set()
    for part in data.get("parts", []):
        part_id = part.get("id")
        if not part_id:
            errors.append(f"{label}: part without id")
        elif part_id in part_ids:
            errors.append(f"{label}: duplicate part id {part_id!r}")
        else:
            part_ids.add(part_id)
        titles = part.get("titles", {})
        for code in codes:
            if not titles.get(code):
                errors.append(f"{label}: part {part_id!r} missing title for {code!r}")
        if set(titles) != set(codes):
            errors.append(f"{label}: part {part_id!r} has wrong locale set")
        for page in part.get("pages", []):
            page_id = page.get("id")
            slug = page.get("slug")
            if not page_id:
                errors.append(f"{label}: page without id in {part_id!r}")
            if not slug:
                errors.append(f"{label}: page {page_id!r} missing slug")
            elif slug in slugs:
                errors.append(f"{label}: duplicate slug {slug!r}")
            else:
                slugs.add(slug)
            ptitles = page.get("titles", {})
            for code in codes:
                if not ptitles.get(code):
                    errors.append(f"{label}: page {page_id!r} missing title for {code!r}")
            if set(ptitles) != set(codes):
                errors.append(f"{label}: page {page_id!r} has wrong locale set")
    if not data.get("parts"):
        errors.append(f"{label}: no parts")
    return errors


def render(data: dict, locale: str) -> str:
    lines = ["# Summary", ""]
    for part in data["parts"]:
        lines.append(f"# {part['titles'][locale]}")
        lines.append("")
        for page in part["pages"]:
            lines.append(f"- [{page['titles'][locale]}]({page['slug']}.md)")
        lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def output_path(edition: Path, locale: str, default: str) -> Path:
    if locale == default:
        return edition / "SUMMARY.md"
    return edition / f"SUMMARY.{locale}.md"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--stats", action="store_true")
    parser.add_argument("--edition")
    args = parser.parse_args()

    paths = sorted(EDITIONS.glob("*/toc.json"))
    if args.edition:
        paths = [EDITIONS / args.edition / "toc.json"]
        if not paths[0].exists():
            print(f"gen_botbook_edition_toc: unknown edition {args.edition!r}", file=sys.stderr)
            return 1
    if not paths:
        print("gen_botbook_edition_toc: no editions found", file=sys.stderr)
        return 1

    stale: list[Path] = []
    for path in paths:
        data = load(path)
        label = path.parent.name
        errors = validate(data, label)
        if errors:
            print(f"gen_botbook_edition_toc: {label}: invalid toc.json", file=sys.stderr)
            for error in errors:
                print(f"  - {error}", file=sys.stderr)
            return 1
        locales = [entry["code"] for entry in data["locales"]]
        pages = sum(len(part["pages"]) for part in data["parts"])
        if args.stats:
            print(
                f"{label}: {len(locales)} locales, {len(data['parts'])} parts, {pages} pages"
            )
            continue
        for locale in locales:
            out = output_path(path.parent, locale, data["default_locale"])
            rendered = render(data, locale)
            if args.check:
                if not out.exists() or out.read_text(encoding="utf-8") != rendered:
                    stale.append(out)
                continue
            out.write_text(rendered, encoding="utf-8", newline="\n")
            print(f"wrote {out.relative_to(ROOT)}")

    if args.check:
        if stale:
            print("gen_botbook_edition_toc: stale SUMMARY files", file=sys.stderr)
            for out in stale:
                print(f"  - {out.relative_to(ROOT)}", file=sys.stderr)
            return 1
        print(f"gen_botbook_edition_toc: {len(paths)} edition(s) up to date")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
