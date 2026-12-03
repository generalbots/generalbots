#!/usr/bin/env python3
"""Build the Dev BotBook in every public locale.

This is the staging layer that mdBook does not provide natively:

1. read the canonical TOC and locale list;
2. stage a temporary source tree per locale;
3. drop in that locale's SUMMARY.md;
4. create placeholder pages for any TOC entry that has no real source yet;
5. copy the localized screen-atlas SVGs;
6. run mdBook into botbook/book/dev/<locale>/.

Once real pages exist under botbook/editions/dev/src/<slug>.md, they are used
instead of the placeholder. No content is forked per language.

Usage:
    python3 scripts/build_botbook_dev_i18n.py
    python3 scripts/build_botbook_dev_i18n.py --locale pt
    python3 scripts/build_botbook_dev_i18n.py --clean
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EDITION = ROOT / "botbook" / "editions" / "dev"
TOC = EDITION / "toc.json"
SOURCE = EDITION / "src"
OUT = ROOT / "botbook" / "book" / "dev"
ATLAS = ROOT / "botbook" / "src" / "common" / "screen-atlas"


def load_toc() -> dict:
    with TOC.open(encoding="utf-8") as handle:
        return json.load(handle)


def write_book_toml(path: Path, locale: str, title: str) -> None:
    path.write_text(
        "[book]\n"
        f'title = "{title}"\n'
        'authors = ["General Bots Team"]\n'
        f'language = "{locale}"\n'
        'src = "src"\n'
        "\n"
        "[build]\n"
        'build-dir = "book"\n'
        "\n"
        "[output.html]\n"
        'default-theme = "light"\n'
        'preferred-dark-theme = "navy"\n'
        f'site-url = "/dev/{locale}/"\n',
        encoding="utf-8",
    )


def stage_locale(data: dict, locale: str, stage: Path) -> None:
    src = stage / "src"
    src.mkdir(parents=True, exist_ok=True)

    summary = EDITION / ("SUMMARY.md" if locale == data["default_locale"] else f"SUMMARY.{locale}.md")
    shutil.copyfile(summary, src / "SUMMARY.md")

    if SOURCE.exists():
        shutil.copytree(SOURCE, src, dirs_exist_ok=True)

    preview = data["notices"]["preview"][locale]
    for part in data["parts"]:
        for page in part["pages"]:
            target = src / f"{page['slug']}.md"
            if target.exists():
                continue
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(
                f"# {page['titles'][locale]}\n\n"
                f"> {preview}\n\n"
                "## What this chapter will cover\n\n"
                "This chapter is being migrated into the new Dev structure.\n",
                encoding="utf-8",
            )

    atlas = ATLAS / "dist" / locale
    if atlas.exists():
        shutil.copytree(atlas, src / "assets" / "screen-atlas", dirs_exist_ok=True)

    write_book_toml(
        stage / "book.toml",
        locale,
        f"General Bots for developers ({locale})",
    )


def build_locale(data: dict, locale: str) -> int:
    dest = OUT / locale
    with tempfile.TemporaryDirectory(prefix=f"botbook-dev-{locale}-") as tmp:
        stage = Path(tmp)
        stage_locale(data, locale, stage)
        subprocess.run(
            ["mdbook", "build", str(stage), "-d", str(dest)],
            check=True,
        )

    index = dest / "index.html"
    if not index.exists():
        print(f"build_botbook_dev_i18n: {locale}: missing index.html", file=sys.stderr)
        return 1
    search = list(dest.glob("searchindex-*.js"))
    if not search:
        print(f"build_botbook_dev_i18n: {locale}: missing search index", file=sys.stderr)
        return 1
    pages = len(list(dest.rglob("*.html")))
    print(f"build_botbook_dev_i18n: {locale}: {pages} HTML pages")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--locale", help="build one locale only")
    parser.add_argument("--clean", action="store_true", help="remove botbook/book/dev first")
    args = parser.parse_args()

    if shutil.which("mdbook") is None:
        print("build_botbook_dev_i18n: mdbook is not installed (need 0.5.x)", file=sys.stderr)
        return 1

    data = load_toc()
    locales = [entry["code"] for entry in data["locales"]]
    if args.locale:
        if args.locale not in locales:
            print(f"build_botbook_dev_i18n: unknown locale {args.locale!r}", file=sys.stderr)
            return 1
        locales = [args.locale]
    elif args.clean:
        shutil.rmtree(OUT, ignore_errors=True)

    OUT.mkdir(parents=True, exist_ok=True)
    failures = 0
    for locale in locales:
        if build_locale(data, locale):
            failures += 1
    if failures:
        return 1
    print(f"build_botbook_dev_i18n: built {len(locales)} locale(s)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
