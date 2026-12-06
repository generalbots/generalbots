"""Read the real shell of a suite app out of its markup.

The artwork is never drawn from a template: tabs, columns, filters, actions
and region titles are the labels that the app's own HTML carries, resolved
through the English catalog. Modal-only markup (``<dialog>``, ``.modal``) is
excluded — a screen must show the app surface, not a dialog.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from functools import lru_cache
from html.parser import HTMLParser
from pathlib import Path

from . import locales
from .paths import ROOT, collapse, rel

VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"}
SKIP_TAGS = {"script", "style", "dialog", "template", "svg", "noscript"}
# Classes that mark a dialog/subtree the screen must not show.
SKIP_CLASS_RE = re.compile(r"(^|\s)(modal|dialog|popover|dropdown|drawer|toast|overlay)(\s|$)")
NAV_CLASS_RE = re.compile(r"(^|\s)(nav-item|tab|tabs|[a-z0-9-]+-tab|pill|filter-pill|chip|seg-[a-z0-9-]*|menu-item)(\s|$)")
ACTION_CLASS_RE = re.compile(r"(^|\s)(btn-primary|compose-btn|primary|[a-z0-9-]*-primary|fab)(\s|$)")


@dataclass
class Node:
    tag: str
    attrs: dict[str, str]
    children: list["Node"] = field(default_factory=list)
    texts: list[str] = field(default_factory=list)
    parent: "Node | None" = None

    @property
    def classes(self) -> list[str]:
        return (self.attrs.get("class") or "").split()

    def text(self) -> str:
        parts = list(self.texts)
        for child in self.children:
            parts.append(child.text())
        return collapse(" ".join(parts))

    def walk(self):
        yield self
        for child in self.children:
            yield from child.walk()


class _Builder(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.root = Node("#root", {})
        self.stack = [self.root]
        self.skipped: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attributes = {name: (value or "") for name, value in attrs}
        if self.skipped:
            if tag not in VOID:
                self.skipped.append(tag)
            return
        classes = attributes.get("class", "")
        # Suite shells ship hidden and are revealed on hydration, so a hidden
        # container is still the real surface (botbook/AGENTS.md, "App screens").
        if tag in SKIP_TAGS or SKIP_CLASS_RE.search(classes):
            if tag not in VOID:
                self.skipped.append(tag)
            return
        node = Node(tag, attributes, parent=self.stack[-1])
        self.stack[-1].children.append(node)
        if tag not in VOID:
            self.stack.append(node)

    def handle_endtag(self, tag: str) -> None:
        if self.skipped:
            if self.skipped[-1] == tag:
                self.skipped.pop()
            return
        for index in range(len(self.stack) - 1, 0, -1):
            if self.stack[index].tag == tag:
                del self.stack[index:]
                return

    def handle_data(self, data: str) -> None:
        if self.skipped or not data.strip():
            return
        self.stack[-1].texts.append(data)


def parse(path: Path) -> Node:
    builder = _Builder()
    builder.feed(path.read_text(encoding="utf-8", errors="replace"))
    builder.close()
    return builder.root


# Symbols and dingbats that markup uses as icons. The ellipsis is kept: it is
# part of several catalog labels ("Search memories…").
GLYPH_RE = re.compile("[\u2000-\u2025\u2027-\u2BFF\U0001F000-\U0001FAFF]+")


def clean(text: str) -> str:
    """Drop icon glyphs and trailing separators from a markup label."""
    text = GLYPH_RE.sub(" ", text)
    text = collapse(text)
    return re.sub(r"[\s\-–—·|/]+$", "", text).strip()


def resolve(node: Node) -> str | None:
    """Label of an element: catalog key first, then a catalog-backed literal.

    A literal label is only accepted when the English catalog already carries
    that exact string — otherwise the markup is an untranslated leftover and the
    artwork must not reproduce it (#3276: no invented labels).
    """
    for name in ("data-i18n", "data-i18n-title", "data-i18n-aria-label", "data-i18n-placeholder"):
        value = locales.label(node.attrs.get(name))
        if value:
            return clean(value)
    # The label often sits on a child span (icon + text + badge): read the
    # first catalog-backed descendant before falling back to literal text.
    for child in node.walk():
        if child is node:
            continue
        for name in ("data-i18n", "data-i18n-title", "data-i18n-aria-label"):
            value = locales.label(child.attrs.get(name))
            if value:
                return clean(value)
    text = clean(node.text())
    if text and text in locales.label_values():
        return text
    return None


@dataclass(frozen=True)
class Structure:
    app: str
    source: tuple[str, ...]
    page_title: str
    nav: tuple[str, ...]
    columns: tuple[str, ...]
    filters: tuple[str, ...]
    actions: tuple[str, ...]
    regions: tuple[str, ...]
    has_table: bool
    has_board: bool
    has_calendar: bool


def _first_group(nodes: list[Node]) -> list[str]:
    """Shortest first-of-its-kind group of labelled siblings (>= 2 items)."""
    labels: list[str] = []
    for node in nodes:
        value = resolve(node)
        if value and value not in labels:
            labels.append(value)
    return labels


def _dedupe(values) -> tuple[str, ...]:
    seen: list[str] = []
    for value in values:
        if value and value not in seen:
            seen.append(value)
    return tuple(seen)


def _nav(root: Node) -> tuple[str, ...]:
    groups: list[list[str]] = []
    for node in root.walk():
        if not NAV_CLASS_RE.search(node.attrs.get("class", "")):
            continue
        parent = node.parent
        if parent is None:
            continue
        siblings = [c for c in parent.children if NAV_CLASS_RE.search(c.attrs.get("class", ""))]
        if len(siblings) >= 2:
            labels = _first_group(siblings)
            if len(labels) >= 2:
                groups.append(labels)
    # The longest group is the app's primary switch (tabs/folders/stages).
    groups.sort(key=len, reverse=True)
    if groups:
        return _dedupe(groups[0])[:7]
    return _sibling_modes(root)


def _sibling_modes(root: Node) -> tuple[str, ...]:
    """Mode switches of widgets: sibling buttons/options that name a state.

    A widget (timer, jukebox, terminal) has no tabs markup, but it always has
    the same switch repeated as buttons — that group is its real navigation.
    """
    groups: list[list[str]] = []
    for parent in root.walk():
        children = [c for c in parent.children if c.tag in {"button", "a", "option"}]
        labels = _dedupe(resolve(child) for child in children)
        if 3 <= len(labels) <= 7 and not all(CREATE_RE.match(label) for label in labels):
            groups.append(list(labels))
    groups.sort(key=len, reverse=True)
    return _dedupe(groups[0])[:7] if groups else ()


COLUMN_NOISE = {"select all", "actions", "action", "#", "-", "·"}


def _columns(root: Node) -> tuple[str, ...]:
    out: list[str] = []
    for node in root.walk():
        if node.tag != "th":
            continue
        classes = node.attrs.get("class", "")
        if "checkbox" in classes or "select" in classes:
            continue
        value = resolve(node)
        if value and value.strip().lower() not in COLUMN_NOISE:
            out.append(value)
    return _dedupe(out)[:7]


def _filters(root: Node) -> tuple[str, ...]:
    out: list[str] = []
    for node in root.walk():
        if node.tag != "input":
            continue
        kind = node.attrs.get("type", "text")
        placeholder = resolve(node)
        if kind in {"search", "text"} and placeholder and re.search(r"search|filter", placeholder, re.I):
            out.append(placeholder)
            break
    return _dedupe(out)


CREATE_RE = re.compile(r"^(new|add|create|compose|upload|import|start)\b", re.I)


def _actions(root: Node) -> tuple[str, ...]:
    """Primary create actions first; secondary buttons only fill the gap."""
    primary: list[str] = []
    secondary: list[str] = []
    for node in root.walk():
        if node.tag not in {"button", "a"}:
            continue
        value = resolve(node)
        if not value:
            continue
        classes = node.attrs.get("class", "")
        if CREATE_RE.match(value):
            primary.append(value)
        elif ACTION_CLASS_RE.search(classes):
            secondary.append(value)
    return _dedupe(primary + secondary)[:2]


def _regions(root: Node) -> tuple[str, ...]:
    out: list[str] = []
    for node in root.walk():
        heading = node.tag in {"h1", "h2", "h3", "legend"}
        key = node.attrs.get("data-i18n", "")
        title_like = bool(key) and re.search(r"-(title|header)$", key)
        if heading or title_like:
            value = resolve(node)
            if value:
                out.append(value)
        if len(out) >= 4:
            break
    return _dedupe(out)


@lru_cache(maxsize=None)
def structure(sources: tuple[str, ...], focus: str = "") -> Structure:
    """Structure of one app, read from its page and sibling partials."""
    paths = [ROOT / item for item in sources]
    paths = [path for path in paths if path.is_file()]
    if not paths:
        raise SystemExit("markup: no page found for the given sources")
    root = Node("#root", {})
    for path in paths:
        for child in parse(path).children:
            child.parent = root
            root.children.append(child)
    if focus:
        pattern = re.compile(focus)
        focused = Node("#root", {})
        for node in root.walk():
            if pattern.search(node.attrs.get("class", "")) or pattern.search(node.attrs.get("id", "")):
                focused.children.append(node)
        if focused.children:
            root = focused
    text = " ".join(path.read_text(encoding="utf-8", errors="replace").lower() for path in paths)
    headings = [node for node in root.walk() if node.tag in {"h1", "h2"}]
    page_title = next((value for value in (resolve(n) for n in headings) if value), "")
    app = Path(sources[0]).parent.name
    return Structure(
        app=app,
        source=tuple(rel(path) for path in paths),
        page_title=page_title,
        nav=_nav(root),
        columns=_columns(root),
        filters=_filters(root),
        actions=_actions(root),
        regions=_regions(root),
        has_table=bool(re.search(r"<table\b", text)),
        has_board=bool(re.search(r"kanban|pipeline-board|[a-z-]*-board\b", text)),
        # Only a real month grid counts: `-calendar` alone also matches the
        # taskbar's "open calendar" button and integration tabs.
        has_calendar=bool(re.search(
            r'class="[^"]*\b(calendar-grid|mini-calendar-grid|mini-calendar-days|fc-daygrid|month-grid)\b', text)),
    )
