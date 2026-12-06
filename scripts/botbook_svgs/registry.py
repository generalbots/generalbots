"""Authorities read as data: the app registry and the endpoint-prefix map.

Nothing here is a list of apps maintained by hand: ids, titles, categories,
colours and URLs are parsed out of ``botserver/src/apps/registry/entries*.rs``,
and the REST prefix of an app comes from ``endpoint_prefix_map.rs``.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from functools import lru_cache

from .paths import PREFIX_MAP, REGISTRY


@dataclass(frozen=True)
class App:
    id: str
    title: str
    category: str
    color: str
    url: str
    description: str
    kind: str  # "app" | "widget"


_FIELD_RE = {
    "id": re.compile(r'\bid:\s*"([^"]+)"'),
    "title": re.compile(r'\btitle:\s*"([^"]+)"'),
    "category": re.compile(r'\bcategory:\s*"([^"]+)"'),
    "color": re.compile(r'\bcolor:\s*"([^"]+)"'),
    "url": re.compile(r'\burl:\s*"([^"]+)"'),
    "description": re.compile(r'\bdescription:\s*"([^"]+)"'),
}
_SPEC_OPEN = re.compile(r"AppSpec\s*\{")


def _balanced(text: str, start: int) -> str:
    """Body of the brace block that opens at ``start`` (index of '{')."""
    depth = 0
    for index in range(start, len(text)):
        char = text[index]
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return text[start + 1 : index]
    return ""


def _specs(text: str) -> list[tuple[str, str]]:
    """Every (kind, AppSpec body) in declaration order."""
    out: list[tuple[str, str]] = []
    for match in _SPEC_OPEN.finditer(text):
        brace = text.index("{", match.start())
        prefix = text[max(0, match.start() - 40) : match.start()]
        kind = "widget" if "widget_app" in prefix else "app"
        out.append((kind, _balanced(text, brace)))
    return out


@lru_cache(maxsize=1)
def apps() -> dict[str, App]:
    """registry id -> App, in declaration order."""
    found: dict[str, App] = {}
    parsed = 0
    for source in ("entries.rs", "entries_extra.rs"):
        text = (REGISTRY / source).read_text(encoding="utf-8")
        for kind, body in _specs(text):
            parsed += 1
            spec = {name: rx.search(body) for name, rx in _FIELD_RE.items()}
            if any(match is None for match in spec.values()):
                raise SystemExit(f"{source}: an AppSpec block is missing a field: {body[:60]!r}")
            values = {name: match.group(1) for name, match in spec.items() if match}
            app = App(
                id=values["id"],
                title=values["title"],
                category=values["category"],
                color=values["color"],
                url=values["url"],
                description=values["description"],
                kind=kind,
            )
            found[app.id] = app
    if not found:
        raise SystemExit("registry: no AppSpec entries parsed")
    if parsed != len(found):
        raise SystemExit(f"registry: {parsed} AppSpec blocks but {len(found)} distinct ids")
    return found


@lru_cache(maxsize=1)
def categories() -> dict[str, str]:
    text = (REGISTRY / "mod.rs").read_text(encoding="utf-8")
    block = re.search(r"pub const CATEGORIES[^=]*=\s*&\[(.*?)\];", text, re.S)
    if block is None:
        raise SystemExit("registry: CATEGORIES not found in mod.rs")
    return {key: label for key, label in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', block.group(1))}


@lru_cache(maxsize=1)
def endpoint_prefixes() -> dict[str, str]:
    """REST prefix -> owning app id (``ENDPOINT_PREFIX_APPS``)."""
    text = PREFIX_MAP.read_text(encoding="utf-8")
    block = re.search(r"ENDPOINT_PREFIX_APPS[^=]*=\s*&\[(.*?)\n\];", text, re.S)
    if block is None:
        raise SystemExit("endpoint_prefix_map.rs: ENDPOINT_PREFIX_APPS not found")
    return {prefix: app for prefix, app in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', block.group(1))}


def page_for(app_id: str) -> str | None:
    """Suite page path for an app, resolved from the registry URL."""
    app = apps().get(app_id)
    if app is None:
        return None
    path = app.url.split("?")[0]
    if path.startswith("/suite/"):
        return path[len("/suite/") :]
    return None
