#!/usr/bin/env python3
"""Generate localized SVG screen-reference variants.

English is the canonical authoring language. A screen template contains
``{{key}}`` placeholders. This script renders one SVG per supported locale so
the same screen reference can be embedded in every localized book build.

Source:
    botbook/src/common/screen-atlas/screens.json
    botbook/src/common/screen-atlas/templates/*.svg
    botbook/src/common/screen-atlas/labels.json

Output:
    botbook/src/common/screen-atlas/dist/<locale>/<screen-id>.svg

Usage:
    python3 scripts/gen_screen_atlas_i18n.py
    python3 scripts/gen_screen_atlas_i18n.py --check
    python3 scripts/gen_screen_atlas_i18n.py --stats
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ATLAS = ROOT / "botbook" / "src" / "common" / "screen-atlas"
SCREENS = ATLAS / "screens.json"
LABELS = ATLAS / "labels.json"
PLACEHOLDER = re.compile(r"\{\{([^{}]+)\}\}")


def load(path: Path) -> dict:
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def render(template: str, labels: dict[str, str], screen_id: str) -> str:
    def replace(match: re.Match[str]) -> str:
        key = match.group(1)
        if key not in labels:
            raise KeyError(f"{screen_id}: missing label {key!r}")
        return labels[key]

    rendered = PLACEHOLDER.sub(replace, template)
    if "{{" in rendered or "}}" in rendered:
        raise ValueError(f"{screen_id}: unresolved placeholder")
    return rendered


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--stats", action="store_true")
    args = parser.parse_args()

    screens_data = load(SCREENS)
    labels_data = load(LABELS)

    locales: list[str] = labels_data["locales"]
    default_locale = labels_data.get("default_locale", "en")
    if default_locale not in locales:
        print("gen_screen_atlas_i18n: default_locale is not in locales", file=sys.stderr)
        return 1
    if len(locales) != len(set(locales)):
        print("gen_screen_atlas_i18n: duplicate locale", file=sys.stderr)
        return 1

    labels_by_locale = labels_data["labels"]
    for locale in locales:
        if locale not in labels_by_locale:
            print(f"gen_screen_atlas_i18n: missing labels for {locale!r}", file=sys.stderr)
            return 1

    screens = screens_data.get("screens", [])
    if not screens:
        print("gen_screen_atlas_i18n: no screens", file=sys.stderr)
        return 1

    if args.stats:
        print(f"locales: {len(locales)} ({', '.join(locales)})")
        print(f"screens: {len(screens)}")
        print(f"generated files: {len(screens) * len(locales)}")
        return 0

    stale: list[Path] = []
    generated = 0
    for screen in screens:
        screen_id = screen["id"]
        template_path = ATLAS / screen["template"]
        template = template_path.read_text(encoding="utf-8")
        for locale in locales:
            labels = labels_by_locale[locale]
            try:
                svg = render(template, labels, screen_id)
            except KeyError as error:
                print(f"gen_screen_atlas_i18n: {error}", file=sys.stderr)
                return 1
            except ValueError as error:
                print(f"gen_screen_atlas_i18n: {error}", file=sys.stderr)
                return 1

            out = ATLAS / "dist" / locale / f"{screen_id}.svg"
            if args.check:
                if not out.exists() or out.read_text(encoding="utf-8") != svg:
                    stale.append(out)
                continue
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_text(svg, encoding="utf-8", newline="\n")
            generated += 1
            print(f"wrote {out.relative_to(ROOT)}")

    if args.check:
        if stale:
            print("gen_screen_atlas_i18n: stale SVG files", file=sys.stderr)
            for path in stale:
                print(f"  - {path.relative_to(ROOT)}", file=sys.stderr)
            return 1
        print(
            "gen_screen_atlas_i18n: "
            f"{len(screens) * len(locales)} localized SVGs up to date"
        )
    else:
        print(f"gen_screen_atlas_i18n: wrote {generated} localized SVGs")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
