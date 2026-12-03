#!/usr/bin/env python3
"""Static checks for the built Astro BotBook site (dist/)."""
from __future__ import annotations

import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlparse

DIST = Path(__file__).resolve().parents[1] / "dist"
FORBIDDEN = [
    "migrated into the new BotBook structure",
    "[[TITLE]]",
    "TODO",
]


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


def resolve(href: str, source: Path) -> Path | None:
    parsed = urlparse(href)
    if parsed.scheme or parsed.netloc or href.startswith("#"):
        return None
    path = parsed.path
    if not path:
        return source
    if path.endswith("/"):
        return DIST / path.lstrip("/") / "index.html"
    target = DIST / path.lstrip("/")
    if target.suffix == "":
        return target / "index.html"
    return target


def main() -> int:
    pages = sorted(DIST.rglob("*.html"))
    errors: list[str] = []
    titles: dict[str, str] = {}
    chapters: list[Path] = []

    for path in pages:
        parser = Page()
        parser.feed(path.read_text(encoding="utf-8", errors="replace"))
        rel = path.relative_to(DIST)

        if parser.h1 != 1:
            errors.append(f"{rel}: expected one h1, found {parser.h1}")
        html = path.read_text(encoding="utf-8", errors="replace")
        if '<meta name="viewport"' not in html:
            errors.append(f"{rel}: missing viewport meta")
        if 'lang="en"' not in html:
            errors.append(f"{rel}: missing lang=en")

        body = re.sub(r"\s+", " ", " ".join(parser.body_text)).strip()
        if "lite/en/" in str(rel) and rel.name != "index.html":
            chapters.append(path)
            if len(body) < 40:
                errors.append(f"{rel}: chapter body is only {len(body)} chars")

        for needle in FORBIDDEN:
            if needle in html:
                errors.append(f"{rel}: contains forbidden text {needle!r}")

        name, _, _ = parser.title.partition(" · ")
        if name:
            titles.setdefault(name, str(rel))

        for href in parser.hrefs:
            target = resolve(href, path)
            if target is not None and not target.exists():
                errors.append(f"{rel}: broken link {href} -> {target.relative_to(DIST)}")

    # Chapter continuity: every chapter except the first links to its predecessor.
    ordered = sorted(chapters, key=lambda p: str(p.relative_to(DIST)))
    for previous, current in zip(ordered, ordered[1:]):
        html = current.read_text(encoding="utf-8", errors="replace")
        previous_url = "/" + str(previous.relative_to(DIST)).replace("index.html", "")
        if previous_url not in html:
            errors.append(
                f"{current.relative_to(DIST)}: does not link back to {previous_url}"
            )

    pagefind = DIST / "pagefind" / "pagefind.js"
    if not pagefind.exists():
        errors.append("pagefind/pagefind.js missing")
    entry = DIST / "pagefind" / "pagefind-entry.json"
    if entry.exists() and '"en"' not in entry.read_text(encoding="utf-8"):
        errors.append("pagefind entry does not list the en language")

    print(f"verify-site: {len(pages)} HTML pages, {len(chapters)} Lite chapters")
    print(f"verify-site: {len(titles)} unique page titles")
    if errors:
        print(f"verify-site: FAILED with {len(errors)} error(s)")
        for error in errors[:40]:
            print("  -", error)
        return 1
    print("verify-site: OK (links, h1, lang, chapters, search index)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
