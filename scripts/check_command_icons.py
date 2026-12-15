#!/usr/bin/env python3
"""Check shared icon names and prevent inline glyphs in migrated command chrome."""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SUITE = ROOT / "botui/ui/suite"
CHROME = (
    "js/agent-control.js",
    "js/collab-conflict.js",
    "js/command-palette.js",
    "js/pinned-launcher.js",
    "js/sidebar-apps.js",
    "js/sidebar-enhance.js",
    "js/sidebar_a_core.js",
    "js/spotlight.js",
    "js/widget-renderer.js",
    "js/window-manager/01_registry.js",
    "js/window-manager/02_class_core.js",
    "js/window-manager/03_window_chrome.js",
    "js/window-manager/05_start_menu.js",
    "partials/apps_menu.html",
    "store/store.html",
    "store/store.js",
    "vibe/dialog-deploy/01_ui.js",
)
SVG_SHAPE = re.compile(r"<(?:path|circle|polyline|rect|line|ellipse|polygon)\b")
AD_HOC = re.compile(r"<(?:svg|path|circle|polyline)\b|[\U0001f000-\U0001faff✕⤢⤡]")


def block(source, name):
    return source.split(f"var {name} = {{", 1)[1].split("\n  };", 1)[0]


def read(path):
    return (SUITE / path).read_text(encoding="utf-8")


def main():
    source = read("js/gb-icons.js")
    errors = []
    glyphs = set()
    for group in ("PHOSPHOR", "SUITE"):
        for name, body in re.findall(r"""^    "([^"]+)": '([^']*)',$""", block(source, group), re.M):
            if name in glyphs or not SVG_SHAPE.search(body):
                errors.append(f"{group}: duplicate or blank glyph {name}")
            glyphs.add(name)

    tables = {}
    for group in ("ALIASES", "APPS", "COMMANDS"):
        pairs = re.findall(r'^    "([^"]+)": "([^"]+)",$', block(source, group), re.M)
        tables[group] = dict(pairs)
        if len(tables[group]) != len(pairs):
            errors.append(f"{group}: duplicate ID")
        for key, glyph in pairs:
            if glyph not in glyphs:
                errors.append(f"{group}: {key} points to unknown glyph {glyph}")

    for registry in (
        SUITE / "js/window-manager/01_registry.js",
        ROOT / "botserver/src/apps/registry/entries.rs",
        ROOT / "botserver/src/apps/registry/entries_extra.rs",
    ):
        for app_id in re.findall(r'\bid: "([^"]+)"', registry.read_text(encoding="utf-8")):
            if app_id not in tables["APPS"]:
                errors.append(f"{registry.name}: missing launcher glyph for {app_id}")

    xrm = read("xrm/xrm.html").split('<header class="xrm-header">', 1)[1].split("</header>", 1)[0]
    sources = [(path, read(path)) for path in CHROME] + [("xrm/xrm.html header", xrm)]
    for path, content in sources:
        for line, text in enumerate(content.splitlines(), 1):
            if AD_HOC.search(text):
                errors.append(f"{path}:{line}: use the shared icon catalog")
            commands = re.findall(
                r'(?:GBIcons\.command\("|data-command-icon="|commandButton\("[^"]+", ")([^"]+)"',
                text,
            )
            for command in commands:
                if command not in tables["COMMANDS"]:
                    errors.append(f"{path}:{line}: unknown command {command}")
            for name in re.findall(r'(?:GBIcons\.html\("|data-icon=")([^"]+)"', text):
                if name not in glyphs and name not in tables["ALIASES"]:
                    errors.append(f"{path}:{line}: unknown glyph {name}")

    if errors:
        raise SystemExit("\n".join(errors))
    print("Command icon catalog and migrated chrome OK")


if __name__ == "__main__":
    main()
