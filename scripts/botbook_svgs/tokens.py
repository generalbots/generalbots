"""Design-system tokens for the rendered SVGs.

The palette is not chosen here: it is read from
``botui/ui/suite/identity/tokens.css`` (the implementation of
``DESIGN-SYSTEM.md``) so an artwork can never drift from the product's
identity tokens. The SVG inlines the same custom properties it would inherit
in the app, then styles every shape through ``var(--id-*)``.
"""

from __future__ import annotations

import re
from functools import lru_cache
from pathlib import Path

from .paths import TOKENS_CSS

_LIGHT_RE = re.compile(r":root\s*\{(.*?)\}", re.S)
_DARK_RE = re.compile(r":root\[data-theme=[\"']dark[\"']\]\s*\{(.*?)\}", re.S)
_DECL_RE = re.compile(r"(--id-[a-z0-9-]+)\s*:\s*([^;]+);")

# Only the tokens the artwork actually paints with: keeping the list short
# keeps the SVG small while every value still comes from tokens.css.
NEEDED = (
    "--id-frame",
    "--id-paper",
    "--id-surface-solid",
    "--id-fill",
    "--id-line",
    "--id-ink",
    "--id-text",
    "--id-muted",
    "--id-gray-100",
    "--id-gray-200",
    "--id-gray-300",
    "--id-gray-400",
    "--id-gray-500",
    "--id-accent",
    "--id-accent-text",
    "--id-accent-soft",
    "--id-on-accent",
    "--id-danger",
    "--id-success",
    "--id-warn",
    "--id-radius-panel",
    "--id-radius-control",
    "--id-radius-sm",
    "--id-gutter",
    "--id-font",
    "--id-font-mono",
    "--id-text-xs",
    "--id-text-sm",
    "--id-text-base",
    "--id-text-lg",
)


def _block(pattern: re.Pattern[str], css: str) -> dict[str, str]:
    match = pattern.search(css)
    if match is None:
        return {}
    return {name: value.strip() for name, value in _DECL_RE.findall(match.group(1))}


@lru_cache(maxsize=1)
def token_tables() -> tuple[dict[str, str], dict[str, str]]:
    css = TOKENS_CSS.read_text(encoding="utf-8")
    light = _block(_LIGHT_RE, css)
    dark = _block(_DARK_RE, css)
    missing = [name for name in NEEDED if name not in light]
    if missing:
        raise SystemExit(f"tokens.css is missing design tokens: {', '.join(missing)}")
    return light, dark


def _decls(table: dict[str, str], names: tuple[str, ...]) -> str:
    return "\n".join(f"    {name}: {table[name]};" for name in names if name in table)


def style_block(accent: str) -> str:
    """CSS for one artwork: tokens + semantic classes, light and dark."""
    light, dark = token_tables()
    dark_names = tuple(sorted(dark))
    return (
        "<style>\n"
        "  /* Tokens: botui/ui/suite/identity/tokens.css (DESIGN-SYSTEM.md) */\n"
        "  :root {\n"
        f"{_decls(light, NEEDED)}\n"
        f"    --sheet-accent: {accent};\n"
        "  }\n"
        "  @media (prefers-color-scheme: dark) {\n"
        "    :root {\n"
        f"{_decls(dark, dark_names)}\n"
        "    }\n"
        "  }\n"
        "  .bg { fill: var(--id-surface-solid); }\n"
        "  .frame { fill: var(--id-paper); }\n"
        "  .chrome { fill: var(--id-fill); }\n"
        "  .line { stroke: var(--id-line); stroke-width: 1; fill: none; }\n"
        "  .soft-line { stroke: var(--id-line); stroke-width: 1; fill: none; stroke-dasharray: 3 3; }\n"
        "  .skeleton { fill: var(--id-gray-200); }\n"
        "  .skeleton-soft { fill: var(--id-gray-100); }\n"
        "  .accent { fill: var(--sheet-accent); }\n"
        "  .accent-soft { fill: var(--sheet-accent); fill-opacity: .12; }\n"
        "  .accent-line { stroke: var(--sheet-accent); stroke-width: 1.4; fill: none; }\n"
        "  .ink { fill: var(--id-ink); }\n"
        "  .text { fill: var(--id-text); }\n"
        "  .muted { fill: var(--id-muted); }\n"
        "  .pill { fill: var(--id-fill); }\n"
        "  .on-accent { fill: var(--id-surface-solid); }\n"
        "  .text-main { font-family: var(--id-font); font-size: var(--id-text-base); fill: var(--id-ink); }\n"
        "  .text-sm { font-family: var(--id-font); font-size: var(--id-text-sm); fill: var(--id-text); }\n"
        "  .text-xs { font-family: var(--id-font); font-size: var(--id-text-xs); fill: var(--id-muted); }\n"
        "  .text-title { font-family: var(--id-font); font-size: var(--id-text-lg); font-weight: 600; fill: var(--id-ink); }\n"
        "  .text-mono { font-family: var(--id-font-mono); font-size: var(--id-text-xs); fill: var(--id-muted); }\n"
        "  .arrow-head { fill: var(--id-gray-400); }\n"
        "</style>\n"
    )
