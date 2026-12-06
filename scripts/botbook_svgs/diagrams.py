"""Diagrams: flows, the launcher, the desktop layout and system hubs.

A diagram is boxes and arrows. It never borrows the app-window chrome, so a
reader can never mistake a code path for a screenshot.
"""

from __future__ import annotations

from dataclasses import dataclass
from xml.sax.saxutils import escape

from . import tokens
from .render import WIDTH, fit

MARGIN = 24
BOX_H = 74
STEP = 108


@dataclass(frozen=True)
class Step:
    label: str
    detail: str = ""


def _head(title: str, accent: str, height: int, aria: str) -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" '
        f'viewBox="0 0 {WIDTH} {height}" role="img" aria-label="{escape(aria)}">\n'
        + tokens.style_block(accent)
        + f'  <rect x="0.5" y="0.5" width="{WIDTH - 1}" height="{height - 1}" rx="6" class="frame"/>\n'
        f'  <rect x="0.5" y="0.5" width="{WIDTH - 1}" height="{height - 1}" rx="6" class="line"/>\n'
    )


def flow_svg(title: str, accent: str, steps: list[Step]) -> str:
    """Vertical pipeline: one box per real stage, arrow between stages."""
    height = 76 + len(steps) * STEP + 16
    out = _head(title, accent, height, f"{title} flow diagram")
    label, size = fit(title, WIDTH - 2 * MARGIN - 20, 18)
    out += f'  <text x="{MARGIN}" y="42" class="text-title" font-size="{size:g}">{escape(label)}</text>\n'
    out += f'  <path d="M{MARGIN} 58 H{WIDTH - MARGIN}" class="line"/>\n'
    y = 74
    for index, step in enumerate(steps):
        x = MARGIN + 40
        width = WIDTH - 2 * MARGIN - 40
        out += f'  <rect x="{x}" y="{y}" width="{width}" height="{BOX_H}" rx="6" class="bg"/>\n'
        out += f'  <rect x="{x}" y="{y}" width="{width}" height="{BOX_H}" rx="6" class="line"/>\n'
        out += f'  <rect x="{x}" y="{y}" width="3" height="{BOX_H}" rx="1.5" class="accent"/>\n'
        out += f'  <circle cx="{x - 20}" cy="{y + BOX_H / 2}" r="11" class="accent-soft"/>\n'
        out += f'  <text x="{x - 20}" y="{y + BOX_H / 2 + 4}" class="text-sm" text-anchor="middle">{index + 1}</text>\n'
        text, text_size = fit(step.label, width - 32, 14)
        out += f'  <text x="{x + 16}" y="{y + 30}" class="text-main" font-size="{text_size:g}">{escape(text)}</text>\n'
        if step.detail:
            detail, detail_size = fit(step.detail, width - 32, 11)
            out += f'  <text x="{x + 16}" y="{y + 54}" class="text-mono" font-size="{detail_size:g}">{escape(detail)}</text>\n'
        if index < len(steps) - 1:
            arrow_x = x - 20
            out += f'  <path d="M{arrow_x} {y + BOX_H} V{y + STEP - 6}" class="line"/>\n'
            out += f'  <path d="M{arrow_x - 4} {y + STEP - 12} L{arrow_x} {y + STEP - 4} L{arrow_x + 4} {y + STEP - 12} Z" class="arrow-head"/>\n'
        y += STEP
    return out + "</svg>\n"


def tiles_svg(title: str, accent: str, tiles: list[tuple[str, str]], columns: int = 4) -> str:
    """App launcher grid: every tile carries a registry title and category."""
    rows = (len(tiles) + columns - 1) // columns
    height = 70 + rows * 96 + 18
    out = _head(title, accent, height, f"{title} launcher")
    label, size = fit(title, WIDTH - 2 * MARGIN, 18)
    out += f'  <text x="{MARGIN}" y="42" class="text-title" font-size="{size:g}">{escape(label)}</text>\n'
    out += f'  <path d="M{MARGIN} 58 H{WIDTH - MARGIN}" class="line"/>\n'
    width = (WIDTH - 2 * MARGIN - (columns - 1) * 14) / columns
    for index, (name, category) in enumerate(tiles):
        column = index % columns
        row = index // columns
        x = MARGIN + column * (width + 14)
        y = 74 + row * 96
        out += f'  <rect x="{x:g}" y="{y:g}" width="{width:g}" height="82" rx="6" class="bg"/>\n'
        out += f'  <rect x="{x:g}" y="{y:g}" width="{width:g}" height="82" rx="6" class="line"/>\n'
        out += f'  <rect x="{x + 12:g}" y="{y + 14:g}" width="28" height="28" rx="6" class="accent-soft"/>\n'
        out += f'  <rect x="{x + 20:g}" y="{y + 24:g}" width="12" height="8" rx="2" class="accent"/>\n'
        text, text_size = fit(name, width - 56, 13)
        out += f'  <text x="{x + 50:g}" y="{y + 34:g}" class="text-main" font-size="{text_size:g}">{escape(text)}</text>\n'
        sub, sub_size = fit(category, width - 24, 10)
        out += f'  <text x="{x + 12:g}" y="{y + 66:g}" class="text-xs" font-size="{sub_size:g}">{escape(sub)}</text>\n'
    return out + "</svg>\n"


def layout_svg(title: str, accent: str, regions: list[tuple[str, str, str]]) -> str:
    """Nested desktop regions: (region id, label, nesting of parent ids)."""
    height = 70 + len(regions) * 46 + 18
    out = _head(title, accent, height, f"{title} diagram")
    label, size = fit(title, WIDTH - 2 * MARGIN, 18)
    out += f'  <text x="{MARGIN}" y="42" class="text-title" font-size="{size:g}">{escape(label)}</text>\n'
    out += f'  <path d="M{MARGIN} 58 H{WIDTH - MARGIN}" class="line"/>\n'
    y = 74
    for region_id, label, parent in regions:
        depth = 0 if not parent else 1
        x = MARGIN + depth * 28
        width = WIDTH - 2 * MARGIN - depth * 28
        out += f'  <rect x="{x}" y="{y}" width="{width}" height="36" rx="6" class="bg"/>\n'
        out += f'  <rect x="{x}" y="{y}" width="{width}" height="36" rx="6" class="line"/>\n'
        out += f'  <text x="{x + 14}" y="{y + 23}" class="text-sm">{escape(label)}</text>\n'
        code, code_size = fit(region_id, 220, 10)
        out += f'  <text x="{x + width - 14}" y="{y + 23}" class="text-mono" text-anchor="end" font-size="{code_size:g}">{escape(code)}</text>\n'
        y += 46
    return out + "</svg>\n"


def hub_svg(title: str, accent: str, hub: str, satellites: list[Step]) -> str:
    """System hub: the surface in the middle, its real panels around it."""
    per_row = 3
    rows = max(1, (len(satellites) + per_row - 1) // per_row)
    height = 158 + (rows - 1) * 110 + 80 + 22
    out = _head(title, accent, height, f"{title} diagram")
    label, size = fit(title, WIDTH - 2 * MARGIN, 18)
    out += f'  <text x="{MARGIN}" y="42" class="text-title" font-size="{size:g}">{escape(label)}</text>\n'
    out += f'  <path d="M{MARGIN} 58 H{WIDTH - MARGIN}" class="line"/>\n'
    hub_label, hub_size = fit(hub, 320, 16)
    out += f'  <rect x="{WIDTH / 2 - 170:g}" y="72" width="340" height="46" rx="6" class="accent-soft"/>\n'
    out += f'  <rect x="{WIDTH / 2 - 170:g}" y="72" width="340" height="46" rx="6" class="line"/>\n'
    out += f'  <text x="{WIDTH / 2:g}" y="{72 + 29:g}" class="text-title" text-anchor="middle" font-size="{hub_size:g}">{escape(hub_label)}</text>\n'
    width = (WIDTH - 2 * MARGIN - 2 * 14) / per_row
    for index, step in enumerate(satellites):
        column = index % per_row
        row = index // per_row
        x = MARGIN + column * (width + 14)
        y = 158 + row * 110
        out += f'  <path d="M{WIDTH / 2:g} 118 V{y - 10:g} H{x + width / 2:g} V{y - 2:g}" class="soft-line"/>\n'
        out += f'  <rect x="{x:g}" y="{y:g}" width="{width:g}" height="80" rx="6" class="bg"/>\n'
        out += f'  <rect x="{x:g}" y="{y:g}" width="{width:g}" height="80" rx="6" class="line"/>\n'
        text, text_size = fit(step.label, width - 24, 13)
        out += f'  <text x="{x + 12:g}" y="{y + 30:g}" class="text-main" font-size="{text_size:g}">{escape(text)}</text>\n'
        if step.detail:
            detail, detail_size = fit(step.detail, width - 24, 10)
            out += f'  <text x="{x + 12:g}" y="{y + 56:g}" class="text-mono" font-size="{detail_size:g}">{escape(detail)}</text>\n'
    return out + "</svg>\n"


def desktop_svg(title: str, accent: str, rail: list[str], start: str, search: str) -> str:
    """The desktop shell: app rail, an open window and the taskbar."""
    height = 600
    out = _head(title, accent, height, f"{title} desktop")
    out += '  <rect x="0.5" y="0.5" width="959" height="599" rx="6" class="bg"/>\n'
    # App rail (the launcher's always-visible apps).
    out += '  <rect x="0.5" y="0.5" width="72" height="556" class="frame" stroke="none"/>\n'
    out += '  <path d="M72.5 0.5 V556" class="line"/>\n'
    for index, item in enumerate(rail[:7]):
        y = 30 + index * 62
        cls = "accent-soft" if index == 0 else "pill"
        out += f'  <rect x="16" y="{y}" width="40" height="40" rx="6" class="{cls}"/>\n'
        out += f'  <rect x="24" y="{y + 14}" width="24" height="12" rx="3" class="accent" style="fill-opacity:.55"/>\n'
    # Open app window.
    out += '  <rect x="92" y="24" width="844" height="512" rx="6" class="bg"/>\n'
    out += '  <rect x="92" y="24" width="844" height="512" rx="6" class="line"/>\n'
    out += '  <path d="M92 66 H936" class="line"/>\n'
    label, size = fit(rail[0] if rail else title, 420, 14)
    out += f'  <text x="108" y="52" class="text-main" font-size="{size:g}">{escape(label)}</text>\n'
    for index in range(3):
        out += f'  <circle cx="{920 - index * 14}" cy="45" r="4" class="skeleton"/>\n'
    for row in range(9):
        y = 88 + row * 47
        width = 0.52 if row % 2 else 0.38
        out += f'  <rect x="108" y="{y}" width="{int(700 * width)}" height="9" rx="4" class="skeleton"/>\n'
        out += f'  <rect x="108" y="{y + 16}" width="{int(700 * width * 0.6)}" height="7" rx="3" class="skeleton-soft"/>\n'
    # Taskbar.
    out += '  <rect x="0.5" y="556" width="959" height="43.5" rx="6" class="chrome"/>\n'
    out += '  <path d="M0.5 556 H959.5" class="line"/>\n'
    start_label, start_size = fit(start, 60, 12)
    out += f'  <rect x="12" y="564" width="66" height="27" rx="6" class="accent"/>\n'
    out += f'  <text x="45" y="582" class="on-accent" text-anchor="middle" font-size="{start_size:g}">{escape(start_label)}</text>\n'
    search_label, search_size = fit(search, 200, 12)
    out += '  <rect x="90" y="564" width="220" height="27" rx="6" class="pill"/>\n'
    out += f'  <text x="102" y="582" class="muted" font-size="{search_size:g}">{escape(search_label)}</text>\n'
    for index in range(3):
        out += f'  <circle cx="{900 - index * 26}" cy="577" r="6" class="skeleton"/>\n'
    return out + "</svg>\n"


def redirect_svg(title: str, accent: str, source: str, target: str, detail: str) -> str:
    """A surface that now lives inside another app: one box, one arrow, one box."""
    height = 300
    out = _head(title, accent, height, f"{title} now opens {target}")
    out += f'  <text x="{MARGIN}" y="42" class="text-title" font-size="18">{escape(title)}</text>\n'
    out += f'  <path d="M{MARGIN} 58 H{WIDTH - MARGIN}" class="line"/>\n'
    out += f'  <rect x="{MARGIN}" y="92" width="330" height="72" rx="6" class="bg"/>\n'
    out += f'  <rect x="{MARGIN}" y="92" width="330" height="72" rx="6" class="line"/>\n'
    out += f'  <text x="{MARGIN + 18}" y="122" class="text-main">{escape(title)}</text>\n'
    out += f'  <text x="{MARGIN + 18}" y="146" class="text-mono">{escape(source)}</text>\n'
    out += f'  <path d="M{MARGIN + 340} 128 H{MARGIN + 520}" class="line"/>\n'
    out += f'  <path d="M{MARGIN + 512} 121 L{MARGIN + 524} 128 L{MARGIN + 512} 135 Z" class="arrow-head"/>\n'
    out += f'  <rect x="{MARGIN + 540}" y="92" width="330" height="72" rx="6" class="accent-soft"/>\n'
    out += f'  <rect x="{MARGIN + 540}" y="92" width="330" height="72" rx="6" class="line"/>\n'
    out += f'  <text x="{MARGIN + 558}" y="122" class="text-main">{escape(target)}</text>\n'
    out += f'  <text x="{MARGIN + 558}" y="146" class="text-mono">{escape(detail)}</text>\n'
    return out + "</svg>\n"
