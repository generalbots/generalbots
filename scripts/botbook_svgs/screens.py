"""Screen models: the app's real shell, drawn with skeleton records."""

from __future__ import annotations

import re
from functools import lru_cache

from . import inventory, markup, registry
from .render import Screen

# Catalog strings that describe a state or a dialog, never a screen region.
NOISE_RE = re.compile(r"^(loading[.…]*|loading\b.*|service unavailable|saving|saved|cancel|close|ok|yes|no)$", re.I)


def _clean(values, limit: int) -> tuple[str, ...]:
    out: list[str] = []
    for value in values:
        value = (value or "").strip()
        if not value or NOISE_RE.match(value) or "{" in value:
            continue
        if value not in out:
            out.append(value)
    return tuple(out[:limit])


@lru_cache(maxsize=None)
def screen(asset_name: str) -> Screen:
    """Build the render model for one referenced screen asset."""
    asset = next(item for item in inventory.assets() if item.name == asset_name)
    app = registry.apps().get(asset.app_id)
    structure = markup.structure(asset.sources, asset.focus)
    category = registry.categories().get(app.category, app.category) if app else ""
    accent = app.color if app else ""
    return Screen(
        app_id=asset.app_id,
        title=asset.title,
        category=category,
        accent=accent,
        nav=_clean(structure.nav, 6),
        columns=_clean(structure.columns, 6),
        filters=_clean(structure.filters, 1),
        actions=_clean(structure.actions, 2),
        regions=_clean(structure.regions, 3),
        board=structure.has_board and len(structure.columns) < 2,
        calendar=structure.has_calendar and not structure.has_board,
        caption="",
        sources=structure.source,
    )


def coverage() -> dict[str, dict[str, int]]:
    """How much real structure each screen carries (used by ``--list``)."""
    summary: dict[str, dict[str, int]] = {}
    for asset in inventory.assets():
        if asset.kind != "screen":
            continue
        model = screen(asset.name)
        summary[asset.name] = {
            "nav": len(model.nav),
            "columns": len(model.columns),
            "filters": len(model.filters),
            "actions": len(model.actions),
            "regions": len(model.regions),
        }
    return summary


def screen_source_paths(asset_name: str) -> tuple[str, ...]:
    asset = next(item for item in inventory.assets() if item.name == asset_name)
    return asset.sources
