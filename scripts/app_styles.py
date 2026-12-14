#!/usr/bin/env python3
"""Style-loading matrix for the per-app smoke harness (#3552).

For every advertised app fragment this module resolves the linked stylesheets
and their ``@import`` graph locally, then fails on a missing asset, a non-CSS
link, an external/CDN sheet, a sheet loaded twice or an unresolved
``--id-*`` design token. It is intentionally static: no browser, server or
network is used, so the same gate runs before and after deployment.
"""

from __future__ import annotations

import re
from pathlib import Path

CSS_LINK_RE = re.compile(r"<link\b[^>]*>", re.IGNORECASE)
IMPORT_RE = re.compile(
    r"@import\s+(?:url\(\s*)?([\"']?)([^\"')]+)\1\s*\)?[^;]*;",
    re.IGNORECASE,
)
TOKEN_FILES = (
    "css/identity-tokens.css",
    "identity/tokens.css",
    "css/palette-tokens.css",
    "css/palette-tokens-part2.css",
)


class StyleError(Exception):
    """One app failed the style-loading matrix."""


def stylesheet_hrefs(body: str) -> list[str]:
    hrefs: list[str] = []
    for tag in CSS_LINK_RE.findall(body):
        if not re.search(r'\brel\s*=\s*["\']stylesheet["\']', tag, re.IGNORECASE):
            continue
        match = re.search(r'\bhref\s*=\s*["\']([^"\']+)["\']', tag, re.IGNORECASE)
        if match:
            hrefs.append(match.group(1))
    return hrefs


def resolve_css(href: str, ui_root: Path, base: Path | None = None) -> Path:
    path = href.split("?", 1)[0].split("#", 1)[0]
    if path.startswith(("http://", "https://", "//")):
        raise StyleError(f"external stylesheet {href!r} (local assets only)")
    if path.startswith("/suite/"):
        target = ui_root / path.lstrip("/")
    elif path.startswith("/"):
        raise StyleError(f"stylesheet {href!r} leaves the suite root")
    elif base is not None:
        target = base / path
    else:
        raise StyleError(f"stylesheet {href!r} is not absolute")
    if target.suffix.lower() != ".css":
        raise StyleError(
            f"stylesheet {href!r} resolves to {target.suffix or 'no extension'} (expected .css)"
        )
    return target.resolve()


def css_graph(entry: Path, ui_root: Path, seen: set[Path], depth: int = 0) -> list[Path]:
    if entry in seen:
        return []
    seen.add(entry)
    if not entry.is_file():
        raise StyleError(f"missing stylesheet {entry.relative_to(ui_root)}")
    files = [entry]
    if depth >= 6:
        raise StyleError(f"stylesheet import depth exceeds 6 at {entry.relative_to(ui_root)}")
    text = re.sub(r"/\*.*?\*/", "", entry.read_text(encoding="utf-8", errors="replace"), flags=re.S)
    for match in IMPORT_RE.finditer(text):
        files.extend(
            css_graph(resolve_css(match.group(2).strip(), ui_root, entry.parent), ui_root, seen, depth + 1)
        )
    return files


def check_styles(ui_root: Path, app: str, route: str) -> None:
    fragment = (ui_root / route.lstrip("/")).resolve()
    if not fragment.is_file():
        raise StyleError(f"missing fragment {fragment.relative_to(ui_root)}")
    body = fragment.read_text(encoding="utf-8", errors="replace")
    hrefs = stylesheet_hrefs(body)
    if not hrefs:
        if "<style" in body.lower():
            return
        raise StyleError(f"GET {route} -> no stylesheet link and no inline style")
    keys = [href.split("?", 1)[0].split("#", 1)[0] for href in hrefs]
    duplicates = sorted({key for key in keys if keys.count(key) > 1})
    if duplicates:
        raise StyleError(f"GET {route} -> stylesheet loaded twice: {', '.join(duplicates)}")

    seen: set[Path] = set()
    files: list[Path] = []
    for href in hrefs:
        files.extend(css_graph(resolve_css(href, ui_root), ui_root, seen))
    definitions: set[str] = set()
    for name in TOKEN_FILES:
        token_file = (ui_root / "suite" / name).resolve()
        if token_file.is_file():
            definitions.update(
                re.findall(r"(--id-[a-z0-9-]+)\s*:", token_file.read_text(encoding="utf-8"))
            )
    for css in files:
        text = re.sub(r"/\*.*?\*/", "", css.read_text(encoding="utf-8", errors="replace"), flags=re.S)
        definitions.update(re.findall(r"(--id-[a-z0-9-]+)\s*:", text))
    missing: set[str] = set()
    for css in files:
        text = re.sub(r"/\*.*?\*/", "", css.read_text(encoding="utf-8", errors="replace"), flags=re.S)
        for token in re.findall(r"var\(\s*(--id-[a-z0-9-]+)\s*\)", text):
            if token not in definitions:
                missing.add(token)
    if missing:
        raise StyleError(
            f"GET {route} -> unresolved design token(s): {', '.join(sorted(missing))}"
        )
