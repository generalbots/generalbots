#!/usr/bin/env python3
"""Read the advertised and removed BASIC verbs from the Rust sources.

Kept out of ``basic_parse.py`` so the parser stays under the 450-line limit and
the catalog rules live next to a small, testable unit. Standard library only.
"""

from __future__ import annotations

import re
from pathlib import Path


def _read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def _function_body(text: str, signature: str) -> str:
    match = re.search(signature + r"[^{]*\{", text)
    if not match:
        return ""
    end = text.find("\n}", match.end())
    return text[match.end():end if end > 0 else len(text)]


def parse_advertised(keywords_mod: Path) -> list[str]:
    """Names in `get_all_keywords()` (real `.to_string()` entries only)."""
    if not keywords_mod.is_file():
        return []
    body = _function_body(_read(keywords_mod), r"fn get_all_keywords\(\)")
    # Comments inside the function may quote example forms such as `"url"`.
    entries = re.findall(r'"([^"]+)"\.to_string\(\)', body)
    return sorted({" ".join(entry.split()) for entry in entries})


def parse_unavailable(keywords_mod: Path, unsupported: Path) -> list[dict]:
    """Removed verbs: `get_unavailable_keywords()` plus the compiler table."""
    pairs: list[tuple[str, str]] = []
    if keywords_mod.is_file():
        body = _function_body(_read(keywords_mod), r"fn get_unavailable_keywords\(\)")
        pairs.extend(re.findall(
            r'\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,?\s*\)', body, re.S
        ))
    if unsupported.is_file():
        match = re.search(
            r"UNAVAILABLE_STATEMENTS[^=]*=\s*&\[(.*?)\n\];",
            _read(unsupported),
            re.S,
        )
        if match:
            pairs.extend(re.findall(
                r'\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,?\s*\)', match.group(1), re.S
            ))
    unique: dict[str, str] = {}

    def clean(value: str) -> str:
        """Collapse Rust line-continuation backslashes and stray whitespace."""
        return " ".join(re.sub(r"\\\s+", " ", value).split())

    for name, alternative in pairs:
        unique.setdefault(clean(name), clean(alternative))
    return [{"name": name, "alternative": unique[name]} for name in sorted(unique)]
