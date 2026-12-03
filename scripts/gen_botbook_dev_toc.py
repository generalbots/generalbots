#!/usr/bin/env python3
"""Generate the Dev BotBook SUMMARY files for every supported locale.

The canonical TOC lives in botbook/editions/dev/toc.json. It uses stable IDs and
one title per locale. This script turns that single source of truth into:

    botbook/editions/dev/SUMMARY.md          (default locale)
    botbook/editions/dev/SUMMARY.<locale>.md (all other locales)

mdBook has no native multi-language support, so the build layer stages one
source tree per locale and swaps in that locale's SUMMARY.md. The TOC itself
must never be edited by hand in ten places.

Use:
    python3 scripts/gen_botbook_dev_toc.py
    python3 scripts/gen_botbook_dev_toc.py --check
    python3 scripts/gen_botbook_dev_toc.py --stats
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BOOK = ROOT / "botbook" / "editions" / "dev"
TOC = BOOK / "toc.json"


def load_toc() -> dict:
    with TOC.open(encoding="utf-8") as handle:
        return json.load(handle)


def validate(data: dict) -> list[str]:
    errors: list[str] = []
    locales = data.get("locales", [])
    codes = [entry.get("code") for entry in locales]
    if not codes:
        return ["toc.json: no locales"]
    if len(codes) != len(set(codes)):
        errors.append("toc.json: duplicate locale code")
    default = data.get("default_locale")
    if default not in codes:
        errors.append(f"toc.json: default_locale {default!r} is not in locales")

    part_ids: set[str] = set()
    slugs: set[str] = set()
    page_count = 0

    for part in data.get("parts", []):
        part_id = part.get("id")
        if not part_id:
            errors.append("toc.json: part without id")
        elif part_id in part_ids:
            errors.append(f"toc.json: duplicate part id {part_id!r}")
        else:
            part_ids.add(part_id)

        titles = part.get("titles", {})
        for code in codes:
            if not titles.get(code):
                errors.append(f"toc.json: part {part_id!r} missing title for {code!r}")
        extra = sorted(set(titles) - set(codes))
        if extra:
            errors.append(f"toc.json: part {part_id!r} has unknown locales {extra}")

        for page in part.get("pages", []):
            page_count += 1
            page_id = page.get("id")
            slug = page.get("slug")
            if not page_id:
                errors.append(f"toc.json: page without id in {part_id!r}")
            if not slug:
                errors.append(f"toc.json: page {page_id!r} missing slug")
            elif slug in slugs:
                errors.append(f"toc.json: duplicate slug {slug!r}")
            else:
                slugs.add(slug)

            ptitles = page.get("titles", {})
            for code in codes:
                if not ptitles.get(code):
                    errors.append(
                        f"toc.json: page {page_id!r} missing title for {code!r}"
                    )
            pextra = sorted(set(ptitles) - set(codes))
            if pextra:
                errors.append(f"toc.json: page {page_id!r} has unknown locales {pextra}")

    if page_count == 0:
        errors.append("toc.json: no pages")
    return errors


def render_locale(data: dict, locale: str) -> str:
    lines = ["# Summary", ""]
    for part in data["parts"]:
        lines.append(f"# {part['titles'][locale]}")
        lines.append("")
        for page in part["pages"]:
            lines.append(f"- [{page['titles'][locale]}]({page['slug']}.md)")
        lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def output_path(locale: str, default_locale: str) -> Path:
    if locale == default_locale:
        return BOOK / "SUMMARY.md"
    return BOOK / f"SUMMARY.{locale}.md"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--stats", action="store_true")
    args = parser.parse_args()

    data = load_toc()
    errors = validate(data)
    if errors:
        print("gen_botbook_dev_toc: invalid toc.json", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1

    locales = [entry["code"] for entry in data["locales"]]
    default = data["default_locale"]
    page_count = sum(len(part["pages"]) for part in data["parts"])

    if args.stats:
        print(f"locales: {len(locales)} ({', '.join(locales)})")
        print(f"parts: {len(data['parts'])}")
        print(f"pages: {page_count}")
        print(f"summary files: {len(locales)}")
        return 0

    stale: list[Path] = []
    for locale in locales:
        path = output_path(locale, default)
        rendered = render_locale(data, locale)
        if args.check:
            if not path.exists() or path.read_text(encoding="utf-8") != rendered:
                stale.append(path)
            continue
        path.write_text(rendered, encoding="utf-8", newline="\n")
        print(f"wrote {path.relative_to(ROOT)}")

    if args.check:
        if stale:
            print("gen_botbook_dev_toc: stale SUMMARY files", file=sys.stderr)
            for path in stale:
                print(f"  - {path.relative_to(ROOT)}", file=sys.stderr)
            return 1
        print(f"gen_botbook_dev_toc: {len(locales)} SUMMARY files up to date")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
