"""Build every referenced BotBook SVG from product sources, and check them.

    python3 scripts/gen_botbook_svgs.py --write     # rewrite the assets
    python3 scripts/gen_botbook_svgs.py --check     # fail on drift/orphans
    python3 scripts/gen_botbook_svgs.py --list      # provenance table

Checks (``--check`` exits 1):

``STALE``      the file on disk differs from what the sources produce now.
``MISSING``    a page references an asset the generator does not produce.
``ORPHAN``     an asset on disk that no page embeds.
``INVENTED``   a screen label that no English catalog entry and no registry
               field carries (an invented or stale label).
``EMBED``      a page figure that is not the generated ``gb-screen`` wrapper
               (bare image, hand-edited wrapper, or a stale size).
``CSS``        the stylesheet rule that gives the wrapper its legible minimum
               width is missing or was edited.
``FLOW``       a flow stage points at a path/literal that no longer exists.
"""

from __future__ import annotations

import argparse
import re
import sys
from xml.sax.saxutils import escape

from . import diagrams, embeds, flows, inventory, locales, registry, screens
from .paths import BOOK, ROOT, SUITE_ASSETS
from .render import Screen, screen_svg

TEXT_RE = re.compile(r'<text[^>]*class="([^"]+)"[^>]*>([^<]*)</text>')


# Surfaces that are the desktop shell itself, and apps whose page is a redirect
# stub pointing at the app that absorbed them. Both are verified below, so a
# page that starts rendering a real screen again cannot keep a diagram.
DESKTOP_SHELLS = {"desktop", "suite"}
REDIRECTS = {"admin": "settings", "sales": "xrm"}


def render_screen(asset: inventory.Asset) -> str:
    if asset.app_id in DESKTOP_SHELLS:
        return _desktop(asset)
    if asset.app_id in REDIRECTS:
        return _redirect(asset)
    model: Screen = screens.screen(asset.name)
    return screen_svg(model)


def _desktop(asset: inventory.Asset) -> str:
    shell = ROOT / "botui" / "ui" / "suite" / "desktop.html"
    markup_text = shell.read_text(encoding="utf-8")
    for key in ("taskbar-start", "taskbar-search"):
        if f'data-i18n-aria-label="{key}"' not in markup_text:
            raise SystemExit(f"desktop shell no longer carries {key}; artwork is stale")
    rail = [registry.apps()[app_id].title for app_id in _always_visible() if app_id in registry.apps()]
    start = locales.label("taskbar-start") or ""
    search = locales.label("taskbar-search") or ""
    return diagrams.desktop_svg(asset.title, "", rail, start, search)


def _redirect(asset: inventory.Asset) -> str:
    target_id = REDIRECTS[asset.app_id]
    target = registry.apps().get(target_id)
    if target is None:
        raise SystemExit(f"redirect {asset.app_id}: target app {target_id} left the registry")
    page = ROOT / asset.sources[0]
    text = page.read_text(encoding="utf-8", errors="replace")
    needle = target.url.split("?")[0]
    if needle not in text:
        raise SystemExit(f"redirect {asset.app_id}: {asset.sources[0]} no longer points at {needle}")
    source = asset.sources[0].removeprefix("botui/ui/suite/")
    detail = target.url.split("?")[0]
    return diagrams.redirect_svg(asset.title, target.color, source, target.title, detail)


def render_flow(asset: inventory.Asset) -> str:
    flow = flows.flow_for(asset.app_id)
    accent = registry.apps()[asset.app_id].color if asset.app_id in registry.apps() else ""
    return diagrams.flow_svg(flow.title, accent, list(flow.steps))


def render_launcher(asset: inventory.Asset) -> str:
    always = _always_visible()
    tiles = [(registry.apps()[app_id].title, registry.categories().get(registry.apps()[app_id].category, ""))
             for app_id in always if app_id in registry.apps()]
    return diagrams.tiles_svg("General Bots Suite", "", tiles)


def render_layout(asset: inventory.Asset) -> str:
    regions = [
        ("desktop", "Desktop shell", ""),
        ("sidebar", "Main apps", "desktop"),
        ("desktop-content", "App window", "desktop"),
        ("taskbar", "Taskbar", "desktop"),
        ("taskbar-start", "Start", "taskbar"),
        ("taskbar-search", "Search", "taskbar"),
    ]
    return diagrams.layout_svg("Suite desktop layout", "", regions)


def render_organism(asset: inventory.Asset) -> str:
    panels = _monitoring_panels()
    return diagrams.hub_svg("Live monitoring", "", "Monitoring", panels)


def _always_visible() -> list[str]:
    text = (ROOT / "botserver" / "src" / "apps" / "registry" / "mod.rs").read_text(encoding="utf-8")
    block = re.search(r"const ALWAYS_VISIBLE_7_0[^=]*=\s*&\[(.*?)\];", text, re.S)
    if block is None:
        raise SystemExit("registry: ALWAYS_VISIBLE_7_0 not found")
    return re.findall(r'"([^"]+)"', block.group(1))


def _monitoring_panels() -> list[diagrams.Step]:
    """The monitoring app's real panels, from its own sidebar markup."""
    from . import markup

    structure = markup.structure(("botui/ui/suite/monitoring/index.html",))
    return [diagrams.Step(label=name, detail="") for name in structure.nav] or [
        diagrams.Step(label="Monitoring", detail="")
    ]


RENDERERS = {
    "screen": render_screen,
    "flow": render_flow,
    "launcher": render_launcher,
    "layout": render_layout,
    "organism": render_organism,
}


def build() -> dict[str, str]:
    return {asset.name: RENDERERS[asset.kind](asset) for asset in inventory.assets()}


def _catalog_labels() -> set[str]:
    """Every real label, normalised the way the renderer normalises markup."""
    from .markup import clean

    values = {clean(item) for item in locales.label_values()}
    values.update(clean(app.title) for app in registry.apps().values())
    values.update(clean(item) for item in registry.categories().values())
    values.update(clean(app.description) for app in registry.apps().values())
    return {item for item in values if item}


def invented_labels(name: str, svg: str, asset: inventory.Asset) -> list[str]:
    """Screen labels that no catalog, registry field or existing path backs."""
    known = _catalog_labels()
    problems: list[str] = []
    for classes, raw in TEXT_RE.findall(svg):
        value = _unescape(raw).strip()
        if not value or index_is_number(value):
            continue
        if value == asset.title or "text-mono" in classes:
            continue
        if value in known:
            continue
        if value.endswith("…") and any(item.startswith(value[:-1].strip()) for item in known):
            continue
        problems.append(value)
    return problems


def _unescape(value: str) -> str:
    return value.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", '"')


def index_is_number(value: str) -> bool:
    return value.isdigit() and len(value) <= 2


def geometry_problems(name: str, svg: str) -> list[str]:
    """Nothing may be drawn outside the viewBox (catches layout regressions)."""
    import xml.etree.ElementTree as ET

    root = ET.fromstring(svg)
    width, height = float(root.get("width")), float(root.get("height"))
    problems: list[str] = []
    for element in root.iter():
        tag = element.tag.split("}")[-1]
        if tag == "rect":
            x, y = float(element.get("x", 0)), float(element.get("y", 0))
            w, h = float(element.get("width", 0)), float(element.get("height", 0))
            if w <= 0 or h <= 0 or x < 0 or y < 0 or x + w > width + 1 or y + h > height + 1:
                problems.append(f"GEOMETRY {name}: rect ({x:g},{y:g},{w:g},{h:g}) outside {width:g}x{height:g}")
        elif tag == "text":
            x, y = float(element.get("x", 0)), float(element.get("y", 0))
            if x < 0 or y < 0 or x > width or y > height:
                problems.append(f"GEOMETRY {name}: text at ({x:g},{y:g}) outside {width:g}x{height:g}")
    return problems


def _embed_sizes(built: dict[str, str]) -> dict[str, tuple[int, int]]:
    return {name: embeds.dims(svg) for name, svg in built.items()}


# The wrapper is only half of the fix: without this rule the figure shrinks
# again on a phone. The check is on the declarations, not the whole file.
CSS_RULES = (
    (".gb-screen-scroll", "overflow-x: auto"),
    ("@media (max-width: 719px)", "min-width: 720px"),
)


SCREEN_CSS = BOOK / "assets" / "suite" / "gb-screen.css"


def check_css() -> list[str]:
    text = SCREEN_CSS.read_text(encoding="utf-8") if SCREEN_CSS.is_file() else ""
    problems: list[str] = []
    for selector, declaration in CSS_RULES:
        if selector not in text or declaration not in text:
            problems.append(f"CSS botbook/src/assets/suite/gb-screen.css: missing {selector} {{ {declaration} }}")
    if ".gb-screen-scroll img" not in text:
        problems.append("CSS botbook/src/assets/suite/gb-screen.css: missing .gb-screen-scroll img rule")
    book_toml = (BOOK.parent / "book.toml").read_text(encoding="utf-8")
    if "src/assets/suite/gb-screen.css" not in book_toml:
        problems.append("CSS botbook/book.toml: additional-css does not load assets/suite/gb-screen.css")
    return problems


def check_embeds(built: dict[str, str]) -> list[str]:
    sizes = _embed_sizes(built)
    pages = sorted({page for pages in inventory.references().values() for page in pages})
    problems: list[str] = []
    for page in pages:
        text = (BOOK / page).read_text(encoding="utf-8")
        for issue in embeds.problems(text, sizes):
            problems.append(f"{issue} ({page})")
    return problems


def rewrite_embeds(built: dict[str, str]) -> int:
    """Normalise the figure wrapper in every page that embeds artwork."""
    sizes = _embed_sizes(built)
    touched = 0
    for path in sorted(BOOK.rglob("*.md")):
        text = path.read_text(encoding="utf-8")
        if "assets/suite/" not in text:
            continue
        updated, count = embeds.rewrite(text, sizes)
        if updated != text:
            path.write_text(updated, encoding="utf-8")
            touched += 1
        elif count == 0:
            continue
    return touched


def check() -> int:
    problems: list[str] = []
    built = build()
    referenced = set(inventory.references())
    for name, svg in built.items():
        path = SUITE_ASSETS / name
        if not path.is_file():
            problems.append(f"MISSING {name}: referenced by {', '.join(inventory.references()[name])}")
            continue
        if path.read_text(encoding="utf-8") != svg:
            problems.append(f"STALE {name}: regenerate with --write")
        problems.extend(geometry_problems(name, svg))
        asset = next(item for item in inventory.assets() if item.name == name)
        if asset.kind == "screen":
            for label in invented_labels(name, svg, asset):
                problems.append(f"INVENTED {name}: label {label!r} is not in any catalog")
    for name in inventory.orphans():
        problems.append(f"ORPHAN {name}: no page embeds this asset")
    for name in sorted(referenced - set(built)):
        problems.append(f"UNPRODUCED {name}: the generator has no source for this asset")
    for asset in inventory.phantoms():
        problems.append(f"PHANTOM {asset.name}: no real app page for {asset.app_id}")
    problems.extend(check_embeds(built))
    problems.extend(check_css())
    for problem in problems:
        print(problem)
    print(f"gen_botbook_svgs: {len(built)} asset(s), {len(problems)} problem(s)")
    return 1 if problems else 0


def write(only: set[str] | None = None) -> int:
    built = build()
    written = 0
    for name, svg in built.items():
        if only and name not in only:
            continue
        path = SUITE_ASSETS / name
        if path.is_file() and path.read_text(encoding="utf-8") == svg:
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(svg, encoding="utf-8")
        written += 1
    pages = rewrite_embeds(built)
    print(f"gen_botbook_svgs: {written} asset(s) written of {len(built)}, {pages} page(s) rewrapped")
    return 0


def _not_an_app(asset: inventory.Asset) -> bool:
    """Pages keep a documented reason when the surface is not a catalogue app."""
    for page in asset.referenced_by:
        text = (BOOK / page).read_text(encoding="utf-8", errors="replace")
        if "botbook:not-an-app" in text:
            return True
    return False


def phantom_ids() -> list[str]:
    """Screen ids with no registry entry and no ``not-an-app`` note."""
    return sorted(
        {
            asset.app_id
            for asset in inventory.assets()
            if asset.kind == "screen" and asset.app_id not in registry.apps() and not _not_an_app(asset)
        }
    )


def listing() -> int:
    cover = screens.coverage()
    print(f"{'asset':34s} {'kind':8s} {'registry':8s} {'nav':>3s} {'col':>3s} {'act':>3s}  sources")
    missing_registry: list[str] = []
    for asset in inventory.assets():
        app = registry.apps().get(asset.app_id)
        stats = cover.get(asset.name, {})
        if asset.kind == "screen" and app is None:
            missing_registry.append(asset.app_id)
        print(
            f"{asset.name:34s} {asset.kind:8s} {'yes' if app else 'no':8s} "
            f"{stats.get('nav', 0):3d} {stats.get('columns', 0):3d} {stats.get('actions', 0):3d}  "
            f"{asset.sources[0] if asset.sources else '-'}"
        )
    print(f"\nnot in the app catalogue ({len(missing_registry)}): {', '.join(sorted(set(missing_registry)))}")
    print(f"screens with no registry id and no `botbook:not-an-app` note ({len(phantom_ids())}): "
          f"{', '.join(phantom_ids())}")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--write", action="store_true", help="rewrite the SVG assets")
    group.add_argument("--check", action="store_true", help="fail on stale, orphaned or invented artwork")
    group.add_argument("--list", action="store_true", help="print the provenance table")
    parser.add_argument("--only", default="", help="comma-separated asset names for --write")
    args = parser.parse_args(argv)
    if args.check:
        return check()
    if args.list:
        return listing()
    only = {item.strip() for item in args.only.split(",") if item.strip()}
    return write(only or None)


if __name__ == "__main__":
    sys.exit(main())
