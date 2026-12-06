"""Paths and small repository helpers for the BotBook SVG generator (#3276).

Every path in one place so the generator can be run from any cwd and so the
``--check`` mode can resolve an asset's provenance.
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BOTBOOK = ROOT / "botbook"
BOOK = BOTBOOK / "src"
ASSETS = BOOK / "assets"
SUITE_ASSETS = ASSETS / "suite"
SUITE_UI = ROOT / "botui" / "ui" / "suite"
LOCALES = ROOT / "botlib" / "locales" / "en"
REGISTRY = ROOT / "botserver" / "src" / "apps" / "registry"
PREFIX_MAP = ROOT / "botserver" / "src" / "core" / "bot" / "endpoint_prefix_map.rs"
CRATES = ROOT / "botserver" / "crates"
TOKENS_CSS = SUITE_UI / "identity" / "tokens.css"
DESIGN_SYSTEM = ROOT / "DESIGN-SYSTEM.md"

# Pages that embed suite artwork. Used by the orphan check and by the
# "which page owns this asset" report.
BOOK_PAGE_GLOBS = ("*.md",)


def book_pages() -> list[Path]:
    return sorted(p for p in BOOK.rglob("*.md") if p.is_file())


def rel(path: Path) -> str:
    """Repository-relative posix path (stable in reports and on every OS)."""
    try:
        return path.resolve().relative_to(ROOT).as_posix()
    except ValueError:
        return path.as_posix()


def strip_tags(text: str) -> str:
    return re.sub(r"<[^>]+>", " ", text)


def collapse(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()
