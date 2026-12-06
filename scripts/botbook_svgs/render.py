"""Deterministic SVG drawing for BotBook artwork.

Two shapes only:

``screen``   an app surface: window chrome, the app's own tabs, its filter and
             actions, and neutral skeleton records in the app's real columns.
``diagram``  boxes and arrows (a flow or a component/system diagram) — never
             dressed up as an application window.

No random values, no dates and no sample records: geometry is a function of the
labels and the skeleton pattern only, so re-running the generator produces
byte-identical files.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from xml.sax.saxutils import escape

from . import tokens

WIDTH = 960
CHROME_H = 42
RAIL_W = 184
GAP = 14
ROW_H = 42
# Skeleton widths as fractions of the available cell, cycled per cell so rows
# look like records without inventing a single character of data.
SKELETON = (0.62, 0.78, 0.45, 0.86, 0.54, 0.7, 0.38, 0.9, 0.58, 0.74)


def fit(text: str, width: float, size: float, min_size: float = 9.0) -> tuple[str, float]:
    """Shrink, then truncate, so a real label fits its cell."""
    text = text.strip()
    if not text:
        return "", size

    def advance(value: str, point: float) -> float:
        total = 0.0
        for char in value:
            total += point * (0.92 if ord(char) > 0x2000 else 0.56)
        return total

    point = size
    while point > min_size and advance(text, point) > width:
        point -= 0.5
    if advance(text, point) <= width:
        return text, point
    cut = text
    while cut and advance(cut + "…", point) > width:
        cut = cut[:-1]
    return (cut.rstrip() + "…") if cut else "", point


@dataclass
class Screen:
    app_id: str
    title: str
    category: str
    accent: str
    nav: tuple[str, ...] = ()
    columns: tuple[str, ...] = ()
    filters: tuple[str, ...] = ()
    actions: tuple[str, ...] = ()
    regions: tuple[str, ...] = ()
    skeleton_rows: int = 7
    board: bool = False
    calendar: bool = False
    caption: str = ""
    sources: tuple[str, ...] = field(default_factory=tuple)


def _text(x: float, y: float, value: str, cls: str, anchor: str = "start", size: float | None = None) -> str:
    extra = f' font-size="{size:g}"' if size is not None else ""
    return f'  <text x="{x:g}" y="{y:g}" class="{cls}" text-anchor="{anchor}"{extra}>{escape(value)}</text>\n'


def _rect(x: float, y: float, w: float, h: float, cls: str, rx: float = 6, extra: str = "") -> str:
    return f'  <rect x="{x:g}" y="{y:g}" width="{w:g}" height="{h:g}" rx="{rx:g}" class="{cls}"{extra}/>\n'


def _header(screen: Screen) -> str:
    out = _rect(0.5, 0.5, WIDTH - 1, CHROME_H, "chrome", 6)
    out += f'  <path d="M0.5 {CHROME_H} H{WIDTH - 0.5}" class="line"/>\n'
    title, size = fit(screen.title, 420, 16)
    out += _text(20, 27, title, "text-title", size=size)
    badge_w = 8 + len(screen.category) * 6.2
    out += _rect(WIDTH - 132 - badge_w, 13, badge_w, 18, "pill", 9)
    out += _text(WIDTH - 128 - badge_w, 26, screen.category, "text-xs")
    for index in range(3):
        out += f'  <circle cx="{WIDTH - 28 - index * 14:g}" cy="21" r="4" class="skeleton"/>\n'
    return out


def _rail(screen: Screen) -> str:
    if not screen.nav:
        return ""
    out = _rect(0.5, CHROME_H + 0.5, RAIL_W, 600 - CHROME_H - 1, "frame", 0, ' stroke="none"')
    out += f'  <path d="M{RAIL_W + 0.5} {CHROME_H} V600" class="line"/>\n'
    y = CHROME_H + 16
    for index, item in enumerate(screen.nav):
        if index == 0:
            out += _rect(8, y, RAIL_W - 16, 28, "accent-soft", 6)
            out += _rect(8, y, 3, 28, "accent", 1.5)
        label, size = fit(item, RAIL_W - 44, 12)
        out += _text(20, y + 19, label, "accent" if index == 0 else "text", size=size)
        y += 32
    return out


def _toolbar(screen: Screen, x0: float) -> tuple[str, float]:
    out = ""
    y = CHROME_H + 14
    width = WIDTH - x0 - GAP
    if screen.filters:
        placeholder, size = fit(screen.filters[0], 200, 12)
        out += _rect(x0, y, 240, 30, "bg", 6, ' stroke-width="1" style="stroke:var(--id-line)"')
        out += _text(x0 + 12, y + 20, placeholder, "muted", size=size)
    button_x = x0 + width
    for index, action in enumerate(reversed(screen.actions)):
        label, size = fit(action, 150, 12)
        button_w = size * 0.56 * len(label) + 26
        cls = "accent" if index == 0 else "bg"
        extra = "" if index == 0 else ' stroke-width="1" style="stroke:var(--id-line)"'
        button_x -= button_w
        out += _rect(button_x, y, button_w, 30, cls, 6, extra)
        out += _text(button_x + button_w / 2, y + 20, label, "on-accent" if index == 0 else "text", "middle", size)
        button_x -= 8
    return out, y + 30 + 14


def _skeleton(x: float, y: float, width: float, index: int, soft: bool = False) -> str:
    fraction = SKELETON[index % len(SKELETON)]
    return _rect(x, y, max(12.0, width * fraction), 8, "skeleton-soft" if soft else "skeleton", 4)


def _table(screen: Screen, x0: float, top: float) -> str:
    out = ""
    width = WIDTH - x0 - GAP
    count = min(len(screen.columns), 6) or 3
    cell = width / count
    header_y = top + 4
    if screen.columns:
        for index, column in enumerate(screen.columns[:count]):
            label, size = fit(column, cell - 16, 10)
            out += _text(x0 + index * cell + 4, header_y + 10, label, "text-xs", size=size)
    out += f'  <path d="M{x0:g} {header_y + 20:g} H{x0 + width:g}" class="line"/>\n'
    y = header_y + 20
    rows = 0
    while y + ROW_H <= 600 - GAP and rows < screen.skeleton_rows:
        if rows % 2 == 1:
            out += _rect(x0 - 4, y, width + 8, ROW_H, "frame", 0, ' stroke="none"')
        for index in range(count):
            bar_w = cell - 24
            out += _skeleton(x0 + index * cell + 4, y + ROW_H / 2 - 4, bar_w, rows * count + index)
        y += ROW_H
        rows += 1
    return out


def _cards(screen: Screen, x0: float, top: float, columns: int = 3) -> str:
    out = ""
    width = WIDTH - x0 - GAP
    card_w = (width - (columns - 1) * GAP) / columns
    rows = 0
    y = top
    index = 0
    while y + 110 <= 600 - GAP and rows < 4:
        for column in range(columns):
            x = x0 + column * (card_w + GAP)
            out += _rect(x, y, card_w, 100, "frame", 6)
            out += f'  <rect x="{x:g}" y="{y:g}" width="{card_w:g}" height="100" rx="6" class="line"/>\n'
            out += _rect(x + 12, y + 12, card_w - 24, 10, "skeleton", 4)
            out += _rect(x + 12, y + 30, card_w * 0.55, 8, "skeleton-soft", 4)
            out += _rect(x + 12, y + 48, card_w * 0.7, 8, "skeleton-soft", 4)
            out += _rect(x + 12, y + 76, 54, 12, "accent-soft", 6)
            index += 1
        y += 100 + GAP
        rows += 1
    return out


def _list(screen: Screen, x0: float, top: float) -> str:
    out = ""
    width = WIDTH - x0 - GAP
    y = top
    row = 0
    while y + 52 <= 600 - GAP and row < 8:
        out += _rect(x0, y, width, 44, "frame", 6)
        out += f'  <rect x="{x0:g}" y="{y:g}" width="{width:g}" height="44" rx="6" class="line"/>\n'
        out += _rect(x0 + 14, y + 12, width * 0.34, 8, "skeleton", 4)
        out += _rect(x0 + 14, y + 26, width * 0.22, 7, "skeleton-soft", 4)
        out += _rect(x0 + width - 92, y + 14, 62, 16, "accent-soft", 8)
        y += 52
        row += 1
    return out


def _board(screen: Screen, x0: float, top: float, columns: int = 4) -> str:
    """Kanban: stage columns with card skeletons, stage names when known."""
    out = ""
    width = WIDTH - x0 - GAP
    column_w = (width - (columns - 1) * GAP) / columns
    for index in range(columns):
        x = x0 + index * (column_w + GAP)
        out += _rect(x, top, column_w, 26, "pill", 6)
        if index < len(screen.columns):
            label, size = fit(screen.columns[index], column_w - 20, 11)
            out += _text(x + 10, top + 17, label, "text-xs", size=size)
        y = top + 34
        for card in range(3):
            if y + 66 > 600 - GAP:
                break
            out += _rect(x, y, column_w, 58, "bg", 6, ' stroke-width="1" style="stroke:var(--id-line)"')
            out += _rect(x + 10, y + 12, column_w - 40, 8, "skeleton", 4)
            out += _rect(x + 10, y + 28, column_w * 0.5, 7, "skeleton-soft", 4)
            out += _rect(x + column_w - 26, y + 40, 14, 14, "accent-soft", 7)
            y += 66
    return out


def _calendar_grid(screen: Screen, x0: float, top: float) -> str:
    """Month grid: 7 columns of day cells with neutral record bars."""
    out = ""
    width = WIDTH - x0 - GAP
    cell_w = width / 7
    rows = 5
    cell_h = (600 - GAP - top) / rows
    for column in range(7):
        for row in range(rows):
            x = x0 + column * cell_w
            y = top + row * cell_h
            out += f'  <rect x="{x:g}" y="{y:g}" width="{cell_w:g}" height="{cell_h:g}" class="frame" stroke="none"/>\n'
            out += f'  <rect x="{x:g}" y="{y:g}" width="{cell_w:g}" height="{cell_h:g}" class="line"/>\n'
            out += _rect(x + 6, y + 8, 16, 6, "skeleton", 3)
            if (column + row) % 3:
                out += _rect(x + 6, y + 22, cell_w * 0.5, 6, "accent-soft", 3)
    return out


def screen_svg(screen: Screen, height: int = 600) -> str:
    """One app surface, painted with identity tokens and skeleton records."""
    x0 = RAIL_W + GAP if screen.nav else GAP
    toolbar, content_top = _toolbar(screen, x0)
    if screen.calendar:
        body = _calendar_grid(screen, x0, content_top)
    elif screen.board:
        body = _board(screen, x0, content_top)
    elif len(screen.columns) >= 2:
        body = _table(screen, x0, content_top)
    elif screen.regions and not screen.columns:
        body = _cards(screen, x0, content_top)
    else:
        body = _list(screen, x0, content_top)
    if not screen.columns and screen.regions:
        # A detail surface: keep the region names visible above the records.
        labels = ""
        for index, region in enumerate(screen.regions[:3]):
            label, size = fit(region, 200, 12)
            labels += _text(x0 + index * 210, content_top + 4, label, "text-sm", size=size)
        body = labels + _list(screen, x0, content_top + 14)
    aria = escape(f"{screen.title} app screen")
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" '
        f'viewBox="0 0 {WIDTH} {height}" role="img" aria-label="{aria}">\n'
        + tokens.style_block(screen.accent)
        + f'  <rect x="0.5" y="0.5" width="{WIDTH - 1}" height="{height - 1}" rx="6" class="bg"/>\n'
        f'  <rect x="0.5" y="0.5" width="{WIDTH - 1}" height="{height - 1}" rx="6" class="line"/>\n'
        + _header(screen)
        + _rail(screen)
        + toolbar
        + body
        + "</svg>\n"
    )
