"""English catalog values (the only source of UI labels)."""

from __future__ import annotations

import re
from functools import lru_cache

from .paths import LOCALES

_KEY_RE = re.compile(r"^([A-Za-z0-9-]+)\s*=\s*(.*)$")


@lru_cache(maxsize=1)
def catalog() -> dict[str, str]:
    """FTL key -> English value, across every ``botlib/locales/en`` file.

    Continuation lines (indented) are joined; comments are skipped.
    """
    values: dict[str, str] = {}
    for path in sorted(LOCALES.glob("*.ftl")):
        key: str | None = None
        parts: list[str] = []
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.startswith("#") or not line.strip():
                continue
            if line[:1].isspace() and key is not None:
                parts.append(line.strip())
                continue
            if key is not None:
                values.setdefault(key, " ".join(parts).strip())
            match = _KEY_RE.match(line)
            key = match.group(1) if match else None
            parts = [match.group(2).strip()] if match else []
        if key is not None:
            values.setdefault(key, " ".join(parts).strip())
    if not values:
        raise SystemExit("locales: no catalog entries parsed from botlib/locales/en")
    return values


@lru_cache(maxsize=1)
def label_values() -> frozenset[str]:
    """Every English label string, normalised for membership checks."""
    return frozenset(re.sub(r"\s+", " ", value).strip() for value in catalog().values() if value.strip())


def label(key: str | None) -> str | None:
    if not key:
        return None
    value = catalog().get(key)
    if value is None:
        return None
    value = re.sub(r"\{[^}]*\}", "", value)  # drop FTL placeholders
    value = re.sub(r"\s+", " ", value).strip()
    return value or None
