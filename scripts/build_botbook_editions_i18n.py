#!/usr/bin/env python3
"""Build every BotBook edition in every public locale.

Editions are discovered from botbook/editions/<id>/toc.json. Each edition gets:

    botbook/book/<edition>/<locale>/
    botbook/book/<edition>/index.html   (language chooser)
    botbook/book/books/index.html       (all editions)

The English source is canonical. A locale build swaps in its generated
SUMMARY.md, reuses any real page under botbook/editions/<id>/src/<slug>.md, and
creates a clearly marked placeholder for pages that are still being migrated.

Usage:
    python3 scripts/build_botbook_editions_i18n.py
    python3 scripts/build_botbook_editions_i18n.py --edition lite
    python3 scripts/build_botbook_editions_i18n.py --edition ops --locale pt
    python3 scripts/build_botbook_editions_i18n.py --clean
"""

from __future__ import annotations

import argparse
import html
import json
import shutil
import subprocess
import sys
import tempfile
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EDITIONS = ROOT / "botbook" / "editions"
BOOK = ROOT / "botbook" / "book"
ATLAS = ROOT / "botbook" / "src" / "common" / "screen-atlas"
SUMMARY_LINK_RE = re.compile(r"\]\(([^)#\s]+\.md)(?:#[^)]*)?\)")

EDITION_TITLES = {
    "lite": "GB Lite",
    "standard": "General Bots",
    "ops": "Running General Bots",
    "dev": "General Bots for developers",
}
EXPECTED_EDITIONS = frozenset(EDITION_TITLES)


def load(path: Path) -> dict:
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def edition_ids() -> list[str]:
    return sorted(path.parent.name for path in EDITIONS.glob("*/toc.json"))


def validate_edition_registry() -> list[str]:
    """Return structural registry errors before any output directory is written."""
    problems: list[str] = []
    seen_books: dict[str, str] = {}
    registered: set[str] = set()
    for toc in sorted(EDITIONS.glob("*/toc.json")):
        edition_id = toc.parent.name
        try:
            data = load(toc)
        except (OSError, json.JSONDecodeError) as exc:
            problems.append(f"{edition_id}: invalid toc.json: {exc}")
            continue
        book = data.get("book")
        if not isinstance(book, str) or not book:
            problems.append(f"{edition_id}: missing book id")
            continue
        registered.add(edition_id)
        if book != edition_id:
            problems.append(f"{edition_id}: book id {book!r} does not match directory")
        if book in seen_books:
            problems.append(f"{edition_id}: book id {book!r} duplicates {seen_books[book]}")
        else:
            seen_books[book] = edition_id
        if book not in EDITION_TITLES:
            problems.append(f"{edition_id}: no public title registered for {book!r}")
        default = data.get("default_locale")
        locales = data.get("locales")
        codes = [entry.get("code") for entry in locales] if isinstance(locales, list) else []
        if not isinstance(locales, list) or not codes or any(not isinstance(code, str) or not code for code in codes):
            problems.append(f"{edition_id}: locales must contain non-empty codes")
        elif len(codes) != len(set(codes)):
            problems.append(f"{edition_id}: duplicate locale code")
        if default not in codes:
            problems.append(f"{edition_id}: default locale {default!r} is not registered")
    missing = EXPECTED_EDITIONS - registered
    problems.extend(f"{edition}: missing toc.json" for edition in sorted(missing))
    unexpected = registered - EXPECTED_EDITIONS
    problems.extend(f"{edition}: unexpected public edition" for edition in sorted(unexpected))
    return problems


def summary_path(edition: Path, locale: str, default: str) -> Path:
    return edition / ("SUMMARY.md" if locale == default else f"SUMMARY.{locale}.md")


def write_book_toml(path: Path, locale: str, title: str, book: str) -> None:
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
        f'site-url = "/{book}/{locale}/"\n',
        encoding="utf-8",
    )


def stage_locale(data: dict, edition: Path, locale: str, stage: Path) -> None:
    src = stage / "src"
    src.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(summary_path(edition, locale, data["default_locale"]), src / "SUMMARY.md")

    source = edition / "src"
    if source.exists():
        shutil.copytree(source, src, dirs_exist_ok=True, symlinks=False)

    content = data.get("content")
    for part in data["parts"]:
        for page in part["pages"]:
            target = src / f"{page['slug']}.md"
            if target.exists():
                continue
            title = page["titles"][locale]
            target.parent.mkdir(parents=True, exist_ok=True)
            override = data.get("page_content", {}).get(page["slug"], {}).get(locale)
            if override:
                body = f"# {title}\n\n{override}\n"
            elif content:
                intro = content["intro"][locale].replace("[[TITLE]]", title)
                heading = content["learn_heading"][locale]
                bullets = "\n".join(f"- {item}" for item in content["bullets"][locale])
                body = f"# {title}\n\n{intro}\n\n## {heading}\n\n{bullets}\n"
            else:
                preview = data["notices"]["preview"][locale]
                body = (
                    f"# {title}\n\n> {preview}\n\n"
                    "## What this chapter will cover\n\n"
                    "This chapter is being migrated into the new BotBook structure.\n"
                )
            target.write_text(body, encoding="utf-8")

    atlas = ATLAS / "dist" / locale
    if atlas.exists():
        shutil.copytree(atlas, src / "assets" / "screen-atlas", dirs_exist_ok=True)

    write_book_toml(
        stage / "book.toml",
        locale,
        f"{EDITION_TITLES.get(data['book'], data['book'])} ({locale})",
        data["book"],
    )


def validate_summary_links(stage: Path) -> list[str]:
    """Return markdown links in the staged SUMMARY that do not resolve.

    Edition SUMMARY files are generated beside placeholder pages in the staging
    directory. Checking the staged tree (rather than the source edition) makes
    redistribution failures visible before mdBook silently emits a partial
    navigation tree.
    """
    summary = stage / "src" / "SUMMARY.md"
    missing: list[str] = []
    for target in SUMMARY_LINK_RE.findall(summary.read_text(encoding="utf-8")):
        if not (summary.parent / target).is_file():
            missing.append(target)
    return missing


def build_locale(data: dict, edition: Path, locale: str) -> int:
    dest = BOOK / data["book"] / locale
    with tempfile.TemporaryDirectory(prefix=f"botbook-{data['book']}-{locale}-") as tmp:
        stage = Path(tmp)
        stage_locale(data, edition, locale, stage)
        missing = validate_summary_links(stage)
        if missing:
            print(
                f"build_botbook_editions_i18n: {data['book']}/{locale}: "
                f"SUMMARY has {len(missing)} missing link(s): {', '.join(missing[:5])}",
                file=sys.stderr,
            )
            return 1
        subprocess.run(["mdbook", "build", str(stage), "-d", str(dest)], check=True)

    if not (dest / "index.html").exists():
        print(f"build_botbook_editions_i18n: {data['book']}/{locale}: missing index", file=sys.stderr)
        return 1
    if not list(dest.glob("searchindex*.js")):
        print(f"build_botbook_editions_i18n: {data['book']}/{locale}: missing search index", file=sys.stderr)
        return 1
    pages = len(list(dest.rglob("*.html")))
    print(f"build_botbook_editions_i18n: {data['book']}/{locale}: {pages} HTML pages")
    return 0


def write_chooser(data: dict, out: Path, heading: str, intro: str, back: str) -> None:
    cards = []
    for entry in data["locales"]:
        code = entry["code"]
        cards.append(
            f'<a class="card" href="/{data["book"]}/{code}/">'
            f'<strong>{html.escape(entry["name"])}</strong><span>{code}</span></a>'
        )
    page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{html.escape(heading)}</title>
<style>
:root{{color-scheme:dark}}
*{{box-sizing:border-box}}
body{{margin:0;background:#050505;color:#ededed;font-family:Geist,system-ui,-apple-system,'Segoe UI',sans-serif}}
main{{max-width:980px;margin:0 auto;padding:72px 24px 56px}}
.eyebrow{{margin:0 0 18px;color:#a1a1a1;font:600 12px 'Geist Mono',ui-monospace,monospace;letter-spacing:.14em;text-transform:uppercase}}
h1{{margin:0;font-size:clamp(36px,6vw,64px);line-height:1;letter-spacing:-.05em;font-weight:600}}
.lede{{margin:20px 0 40px;max-width:640px;color:#a1a1a1;font-size:18px;line-height:1.55}}
.grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:12px}}
.card{{display:flex;flex-direction:column;gap:22px;padding:20px;border:1px solid #262626;border-radius:14px;background:#0f0f0f;color:#ededed;text-decoration:none;transition:border-color .2s,background .2s,transform .2s}}
.card:hover{{border-color:#f5b83d;background:#111111;transform:translateY(-2px)}}
.card strong{{font-size:20px;font-weight:600;letter-spacing:-.02em}}
.card span{{color:#737373;font:600 11px 'Geist Mono',ui-monospace,monospace;letter-spacing:.12em;text-transform:uppercase}}
footer{{margin-top:48px;padding-top:20px;border-top:1px solid #1f1f1f;color:#737373;font-size:13px;line-height:1.6}}
a{{color:#f5b83d}}
</style>
</head>
<body>
<main>
<p class="eyebrow">General Bots</p>
<h1>{html.escape(heading)}</h1>
<p class="lede">{html.escape(intro)}</p>
<div class="grid">{''.join(cards)}</div>
<footer>{html.escape(back)}</footer>
</main>
</body>
</html>
"""
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(page, encoding="utf-8", newline="\n")
    print(f"build_botbook_editions_i18n: wrote {out.relative_to(ROOT)}")


def write_editions_portal(editions: list[tuple[dict, Path]]) -> None:
    cards = []
    for data, _edition in editions:
        book = data["book"]
        cards.append(
            f'<a class="card" href="/{book}/">'
            f'<strong>{html.escape(EDITION_TITLES.get(book, book))}</strong>'
            f'<span>{book}</span></a>'
        )
    page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>General Bots documentation editions</title>
<style>
:root{{color-scheme:dark}}
*{{box-sizing:border-box}}
body{{margin:0;background:#050505;color:#ededed;font-family:Geist,system-ui,-apple-system,'Segoe UI',sans-serif}}
main{{max-width:980px;margin:0 auto;padding:72px 24px 56px}}
.eyebrow{{margin:0 0 18px;color:#a1a1a1;font:600 12px 'Geist Mono',ui-monospace,monospace;letter-spacing:.14em;text-transform:uppercase}}
h1{{margin:0;font-size:clamp(36px,6vw,64px);line-height:1;letter-spacing:-.05em;font-weight:600}}
.lede{{margin:20px 0 40px;max-width:660px;color:#a1a1a1;font-size:18px;line-height:1.55}}
.grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:12px}}
.card{{display:flex;flex-direction:column;gap:22px;padding:20px;border:1px solid #262626;border-radius:14px;background:#0f0f0f;color:#ededed;text-decoration:none;transition:border-color .2s,background .2s,transform .2s}}
.card:hover{{border-color:#f5b83d;background:#111111;transform:translateY(-2px)}}
.card strong{{font-size:20px;font-weight:600;letter-spacing:-.02em}}
.card span{{color:#737373;font:600 11px 'Geist Mono',ui-monospace,monospace;letter-spacing:.12em;text-transform:uppercase}}
footer{{margin-top:48px;padding-top:20px;border-top:1px solid #1f1f1f;color:#737373;font-size:13px;line-height:1.6}}
a{{color:#f5b83d}}
</style>
</head>
<body>
<main>
<p class="eyebrow">General Bots</p>
<h1>Documentation editions</h1>
<p class="lede">Four books, one platform. Choose the edition that matches the work you are doing today.</p>
<div class="grid">{''.join(cards)}</div>
<footer><a href="/">Current full reference book</a></footer>
</main>
</body>
</html>
"""
    out = BOOK / "books" / "index.html"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(page, encoding="utf-8", newline="\n")
    print(f"build_botbook_editions_i18n: wrote {out.relative_to(ROOT)}")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--edition")
    parser.add_argument("--locale")
    parser.add_argument("--clean", action="store_true")
    args = parser.parse_args()

    registry_problems = validate_edition_registry()
    if registry_problems:
        for problem in registry_problems:
            print(f"build_botbook_editions_i18n: {problem}", file=sys.stderr)
        return 1

    if shutil.which("mdbook") is None:
        print("build_botbook_editions_i18n: mdbook is not installed (need 0.5.x)", file=sys.stderr)
        return 1

    ids = edition_ids()
    if args.edition:
        if args.edition not in ids:
            print(f"build_botbook_editions_i18n: unknown edition {args.edition!r}", file=sys.stderr)
            return 1
        ids = [args.edition]
    if args.clean:
        for edition_id in ids:
            shutil.rmtree(BOOK / edition_id, ignore_errors=True)

    loaded = [(load(EDITIONS / edition_id / "toc.json"), EDITIONS / edition_id) for edition_id in ids]
    failures = 0
    for data, edition in loaded:
        locales = [entry["code"] for entry in data["locales"]]
        if args.locale:
            if args.locale not in locales:
                print(f"build_botbook_editions_i18n: {data['book']}: unknown locale {args.locale!r}", file=sys.stderr)
                return 1
            locales = [args.locale]
        for locale in locales:
            if build_locale(data, edition, locale):
                failures += 1
        if not args.locale:
            write_chooser(
                data,
                BOOK / data["book"] / "index.html",
                EDITION_TITLES.get(data["book"], data["book"]),
                "Choose your language. One canonical source, ten localized editions.",
                "Preview scaffold. Chapters are being migrated from the legacy BotBook.",
            )

    if failures:
        return 1
    if not args.edition and not args.locale:
        write_editions_portal(loaded)
    print(f"build_botbook_editions_i18n: built {len(loaded)} edition(s)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
