"""Which artwork BotBook references, and where each asset comes from.

The inventory is read from the book (``assets/suite/<name>.svg`` references)
and resolved against the product sources (registry, suite pages, crates). An
asset that no page references is an orphan; a page reference with no real app,
page or code path behind it is a phantom.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from functools import lru_cache

from . import registry
from .paths import BOOK, ROOT, SUITE_ASSETS, SUITE_UI
from .paths import collapse

REF_RE = re.compile(r"assets/suite/([a-z0-9-]+\.svg)")
SECTION_RE = re.compile(r"^#\s+(.+)$", re.M)
EMOJI_RE = re.compile(r"[\U0001F300-\U0001FAFF\u2600-\u27BF\uFE0F]")

# Screens whose surface is not a registry URL: core surfaces, sub-views and
# pages the book documents as "not an app". Paths are relative to botui/ui/suite.
SCREEN_SOURCES: dict[str, tuple[str, ...]] = {
    "admin": ("admin/index.html",),
    "auth": ("login.html",),
    "biometry": ("biometry/biometry.html",),
    "clock-widget": ("widgets/clock.html",),
    "desktop": ("desktop.html",),
    "sales": ("sales/sales.html",),
    "sources": ("research/research.html",),
    "suite": ("desktop.html",),
    "templates-app": ("templates/templates.html",),
    "tools": ("settings/partials/16_protection.html",),
    "vdi": ("desktop/vdi.html",),
    "vibe-db": ("vibe/db.html",),
    "vibe-deploy": ("vibe/deploy.html",),
    "vibe-graph": ("vibe/graph.html",),
    "vibe-members": ("vibe/members.html",),
    "vibe-metering": ("vibe/members.html",),
    "vibe-metrics": ("vibe/metrics.html",),
}

# Narrow the extraction to the panel that actually carries the app's name.
SCREEN_FOCUS: dict[str, str] = {
    "sources": r"sources-(panel|list)",
    "tools": r"protection",
    "vdi": r"vdi",
}

# App id -> extra sibling markup worth reading (pages split across partials).
SCREEN_EXTRA: dict[str, tuple[str, ...]] = {}


@dataclass(frozen=True)
class Asset:
    name: str
    kind: str  # screen | flow | launcher | layout | organism
    app_id: str
    sources: tuple[str, ...] = field(default_factory=tuple)
    focus: str = ""
    title: str = ""
    referenced_by: tuple[str, ...] = field(default_factory=tuple)
    note: str = ""


def asset_kind(name: str) -> str:
    if name == "app-launcher.svg":
        return "launcher"
    if name == "suite-layout.svg":
        return "layout"
    if name == "live-monitoring-organism.svg":
        return "organism"
    if name.endswith("-flow.svg"):
        return "flow"
    if name.endswith("-screen.svg"):
        return "screen"
    raise SystemExit(f"inventory: unknown artwork kind for {name}")


@lru_cache(maxsize=1)
def references() -> dict[str, tuple[str, ...]]:
    """asset file name -> sorted pages that embed it."""
    found: dict[str, list[str]] = {}
    for path in sorted(BOOK.rglob("*.md")):
        text = path.read_text(encoding="utf-8", errors="replace")
        for match in REF_RE.finditer(text):
            found.setdefault(match.group(1), []).append(path.relative_to(BOOK).as_posix())
    return {name: tuple(sorted(set(pages))) for name, pages in found.items()}


@lru_cache(maxsize=None)
def page_titles() -> dict[str, str]:
    """asset name -> H1 of the page that embeds it (for non-registry artwork)."""
    titles: dict[str, str] = {}
    for name, pages in references().items():
        for page in pages:
            text = (BOOK / page).read_text(encoding="utf-8", errors="replace")
            match = SECTION_RE.search(text)
            if not match:
                continue
            heading = EMOJI_RE.sub("", match.group(1))
            heading = re.sub(r"\b(PREVIEW|BETA|ALPHA)\b", "", heading)
            heading = heading.split(" - ")[0]
            titles.setdefault(name, collapse(heading))
    return titles


def _suite_path(relative: str) -> str | None:
    """Repo-relative path of a suite file, or None when it does not exist."""
    path = SUITE_UI / relative
    if not path.is_file():
        return None
    return path.relative_to(ROOT).as_posix()


def screen_sources(app_id: str) -> tuple[str, ...] | None:
    """Real markup for an app screen, or None when the app has no page."""
    explicit = SCREEN_SOURCES.get(app_id)
    if explicit:
        found = tuple(_suite_path(item) for item in explicit)
        resolved = tuple(item for item in found if item)
        return _with_partials(resolved) or None
    app = registry.apps().get(app_id)
    if app is not None:
        url = app.url.split("?")[0]
        if url.startswith("/suite/"):
            resolved = _suite_path(url[len("/suite/") :])
            if resolved:
                return _with_partials((resolved,))
    directory = SUITE_UI / app_id
    if not directory.is_dir():
        return None
    for candidate in (f"{app_id}.html", "index.html"):
        resolved = _suite_path(f"{app_id}/{candidate}")
        if resolved:
            return _with_partials((resolved,))
    pages = sorted(directory.glob("*.html"))
    if not pages:
        return None
    return _with_partials((pages[0].relative_to(ROOT).as_posix(),))


@lru_cache(maxsize=None)
def _with_partials(sources: tuple[str, ...]) -> tuple[str, ...]:
    """A page plus the partials and index page that build its regions."""
    out = list(sources)
    for source in sources:
        directory = (ROOT / source).parent
        if directory == SUITE_UI:
            # Top-level pages (desktop, editor, designer) share `suite/partials`
            # with every app, so only their own `<page>-partials/` is read.
            stem = (ROOT / source).stem
            for extra in sorted(directory.glob(f"{stem}-partials/*.html")):
                out.append(extra.relative_to(ROOT).as_posix())
            continue
        for pattern in ("partials/*.html", "*-partials/*.html"):
            out.extend(sorted(path.relative_to(ROOT).as_posix() for path in directory.glob(pattern)))
        # Script-built surfaces keep their markup in template literals
        # (`meet-templates.js`, `drive-*.js`); those tags are the real shell too.
        for script in sorted(directory.glob("*.js")):
            text = script.read_text(encoding="utf-8", errors="replace")
            if "data-i18n" in text:
                out.append(script.relative_to(ROOT).as_posix())
        index = directory / "index.html"
        if index.is_file():
            out.append(index.relative_to(ROOT).as_posix())
    seen: list[str] = []
    for item in out:
        if item not in seen and (ROOT / item).is_file():
            seen.append(item)
    return tuple(seen)


@lru_cache(maxsize=1)
def assets() -> tuple[Asset, ...]:
    """Every referenced asset, resolved to its source, in file-name order."""
    refs = references()
    out: list[Asset] = []
    for name in sorted(refs):
        kind = asset_kind(name)
        stem = name[: -len(".svg")]
        app_id = stem[: -len("-screen")] if kind == "screen" else stem[: -len("-flow")]
        sources: tuple[str, ...] = ()
        focus = ""
        if kind in {"screen", "flow"}:
            sources = screen_sources(app_id) or ()
            if kind == "screen":
                focus = SCREEN_FOCUS.get(app_id, "")
                sources = sources + SCREEN_EXTRA.get(app_id, ())
        title = registry.apps()[app_id].title if app_id in registry.apps() else page_titles().get(name, app_id)
        out.append(
            Asset(
                name=name,
                kind=kind,
                app_id=app_id,
                sources=sources,
                focus=focus,
                title=title,
                referenced_by=refs[name],
            )
        )
    return tuple(out)


def on_disk() -> tuple[str, ...]:
    return tuple(sorted(path.name for path in SUITE_ASSETS.glob("*.svg")))


def orphans() -> tuple[str, ...]:
    """SVG files nothing references."""
    refs = references()
    return tuple(name for name in on_disk() if name not in refs)


def phantoms() -> tuple[Asset, ...]:
    """Screens with no registry entry and no real markup behind them."""
    return tuple(asset for asset in assets() if asset.kind == "screen" and not asset.sources)
