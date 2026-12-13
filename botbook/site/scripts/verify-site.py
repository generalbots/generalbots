#!/usr/bin/env python3
"""Static checks for the built Astro BotBook site (dist/)."""
from __future__ import annotations

import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlparse

DIST = Path(__file__).resolve().parents[1] / "dist"
SITE = Path(__file__).resolve().parents[1]
REFERENCE_REDIRECTS = SITE / "src/data/reference-redirects.json"
BOOK = Path(__file__).resolve().parents[2]  # botbook/
LEDGER = BOOK / "editions" / "absorbed.json"
BOOKS = {"lite": 60, "standard": 60, "ops": 60, "dev": 56}
FORBIDDEN = [
    "migrated into the new BotBook structure",
    "[[TITLE]]",
    "This chapter connects the concept to the current Rust modules",
]


def legacy_slug(rel: str) -> str:
    """The address mdBook and the Astro shell give a legacy chapter."""
    if rel == "README.md" or rel.endswith("/README.md"):
        parent = rel[: -len("README.md")].rstrip("/")
        return "index" if not parent else f"{parent}/index"
    return rel[:-3]


def owner_rows() -> dict[str, str]:
    """Legacy chapter address -> the edition page the ledger hands it to (#3275)."""
    if not LEDGER.is_file():
        return {}
    data = json.loads(LEDGER.read_text(encoding="utf-8"))
    rows: dict[str, str] = {}
    for key, rels in data.get("owners", {}).items():
        book, _, slug = key.partition("/")
        for rel in rels:
            rows[legacy_slug(rel)] = f"/{book}/en/{slug}.html"
    return rows


class Page(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.h1 = 0
        self.hrefs: list[str] = []
        self.in_body = 0
        self.body_text: list[str] = []
        self.title = ""
        self._in_title = False
        self._skip = 0

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        values = dict(attrs)
        if tag == "h1":
            self.h1 += 1
        if tag == "a" and values.get("href"):
            self.hrefs.append(values["href"] or "")
        if tag == "div" and "data-pagefind-body" in values:
            self.in_body += 1
        if tag in ("script", "style"):
            self._skip += 1
        if tag == "title":
            self._in_title = True

    def handle_endtag(self, tag: str) -> None:
        if tag in ("script", "style") and self._skip:
            self._skip -= 1
        if tag == "title":
            self._in_title = False
        if tag == "div" and self.in_body:
            self.in_body -= 1

    def handle_data(self, data: str) -> None:
        if self._in_title:
            self.title += data
        if self.in_body and not self._skip:
            self.body_text.append(data)


def resolve(href: str, base: Path | None = None) -> Path | None:
    parsed = urlparse(href)
    if parsed.scheme or parsed.netloc or href.startswith("#"):
        return None
    path = parsed.path
    if not path:
        return None
    if path.startswith("/"):
        target = DIST / path.lstrip("/")
    else:
        target = (DIST / (base or Path()) / path).resolve()
    if path.endswith("/"):
        return target / "index.html"
    if target.suffix == "":
        return target / "index.html"
    return target


def main() -> int:
    pages = sorted(DIST.rglob("*.html"))
    errors: list[str] = []
    titles: dict[str, str] = {}
    chapters: dict[str, list[Path]] = {book: [] for book in BOOKS}
    rendered_slugs: dict[str, str] = {}

    for path in pages:
        text = path.read_text(encoding="utf-8", errors="replace")
        parser = Page()
        parser.feed(text)
        rel = path.relative_to(DIST)

        if parser.h1 != 1:
            errors.append(f"{rel}: expected one h1, found {parser.h1}")
        if '<meta name="viewport"' not in text:
            errors.append(f"{rel}: missing viewport meta")
        if 'lang="en"' not in text:
            errors.append(f"{rel}: missing lang=en")

        body = re.sub(r"\s+", " ", " ".join(parser.body_text)).strip()
        parts = rel.parts
        book = parts[0] if parts and parts[0] in BOOKS else None
        if book and len(parts) == 4 and parts[1] == "en":
            chapters[book].append(path)
            minimum = 100 if book == "lite" else 350
            if len(body) < minimum:
                errors.append(f"{rel}: chapter body is only {len(body)} chars")
            if "data-pagefind-body" not in text:
                errors.append(f"{rel}: missing data-pagefind-body")

        for needle in FORBIDDEN:
            if needle in text:
                errors.append(f"{rel}: contains forbidden text {needle!r}")

        rendered = re.search(r'data-page-slug="([^"]+)"', text)
        if rendered:
            rendered_slugs[rendered.group(1)] = ""

        name, _, _ = parser.title.partition(" · ")
        if name:
            titles.setdefault(name, str(rel))

        for href in set(parser.hrefs):
            target = resolve(href, rel.parent)
            if target is not None and not target.exists():
                errors.append(f"{rel}: broken link {href}")

    for book, expected in BOOKS.items():
        actual = len(chapters[book])
        if actual != expected:
            errors.append(f"{book}: expected {expected} chapters, found {actual}")
        landing = DIST / book / "en" / "index.html"
        if not landing.exists():
            errors.append(f"{book}: missing en landing page")

    reference = DIST / "reference" / "index.html"
    if not reference.exists():
        errors.append("reference/index.html missing")

    # One technical reference: only chapters no edition owns are published
    # under /reference/. Everything else is a redirect from its old address.
    source_pages = list((SITE / "src/content/legacy/en").glob("*.md"))
    reference_pages = [path for path in (DIST / "reference").rglob("*.html") if path != reference]
    if len(reference_pages) != len(source_pages):
        errors.append(
            f"reference: expected {len(source_pages)} chapters, found {len(reference_pages)}"
        )

    redirects = json.loads(REFERENCE_REDIRECTS.read_text(encoding="utf-8"))
    rows = owner_rows()
    missing_redirects = []
    wrong_redirects = []
    for slug, target in redirects.items():
        stub = DIST / f"{slug}.html"
        if not stub.exists():
            missing_redirects.append(slug)
            continue
        text = stub.read_text(encoding="utf-8", errors="replace")
        if target not in text:
            wrong_redirects.append(slug)
    if missing_redirects:
        errors.append(f"old addresses with no redirect: {len(missing_redirects)}")
    if wrong_redirects:
        errors.append(f"old addresses redirecting elsewhere: {len(wrong_redirects)}")

    # No chapter may be published twice: a reference slug must not be a ledger row.
    duplicated = sorted(slug for slug in rendered_slugs if slug in rows)
    for slug in duplicated:
        errors.append(f"{slug}: published in both a book and the reference")

    pagefind = DIST / "pagefind" / "pagefind.js"
    if not pagefind.exists():
        errors.append("pagefind/pagefind.js missing")
    entry = DIST / "pagefind" / "pagefind-entry.json"
    if entry.exists() and '"en"' not in entry.read_text(encoding="utf-8"):
        errors.append("pagefind entry does not list the en language")

    print(f"verify-site: {len(pages)} HTML pages, {len(titles)} unique page titles")
    for book, expected in BOOKS.items():
        print(f"verify-site: {book}: {len(chapters[book])}/{expected} chapters")
    print(
        f"verify-site: reference: {len(reference_pages)} chapters, "
        f"{len(redirects)} old addresses redirected"
    )
    print(
        f"verify-site: books: {len(rows)} owned chapters, "
        f"{len(duplicated)} published twice"
    )
    if errors:
        print(f"verify-site: FAILED with {len(errors)} error(s)")
        for error in errors[:40]:
            print("  -", error)
        return 1
    print("verify-site: OK (links, h1, lang, chapters, search index)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
