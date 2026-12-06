"""Flow diagrams derived from the real request path of an app.

Each stage names an artefact that exists in this repository, and the generator
refuses to draw a flow whose artefact disappeared: a rename in the server has
to be reflected in the book. The stages come from three authorities:

* the app page (registry ``url``),
* its client module (the app's directory under ``botui/ui/suite``),
* its REST prefix (``ENDPOINT_PREFIX_APPS``) and the crate that declares it.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

from . import inventory, registry
from .diagrams import Step
from .paths import CRATES, ROOT

SCAN_ROOTS = (ROOT / "botserver" / "src", CRATES)
SCHEMA_RE = re.compile(r"botschema::([a-z_]+)")
# Flows whose stages are not a REST call: the stages and the literal each stage
# must still prove in the source tree.
SPECIAL: dict[str, tuple[tuple[str, str], ...]] = {
    "chat": (
        ("Chat modules", "botui/ui/suite/chat/modules/"),
        ("WebSocket handler", "botserver/src/core/bot/ws/handler.rs"),
        ("Response stream", "botserver/src/core/bot/ws/stream.rs"),
        ("Turn pipeline", "botserver/src/core/bot/pipeline/"),
        ("LLM provider", "botserver/crates/botbasic_ai/src/"),
    ),
    "sources": (
        ("Research page", "botui/ui/suite/research/research.html"),
        ("Drive monitor", "botserver/src/main_module/drive_monitors/"),
        ("Research crate", "botserver/crates/botresearch/src/"),
        ("Search crate", "botserver/crates/botsearch/src/"),
    ),
}

# A route literal shows up in the inventory and in the catalog as well as in the
# router that serves it; the flow must point at the router.
ROUTE_PREFERENCE = (
    "/crates/",
    "main_module/routes/",
    "/src/lib.rs",
    "router",
)


@dataclass(frozen=True)
class Flow:
    app_id: str
    title: str
    steps: tuple[Step, ...]


@lru_cache(maxsize=1)
def _rust_files() -> tuple[Path, ...]:
    out: list[Path] = []
    for root in SCAN_ROOTS:
        if not root.exists():
            continue
        out.extend(sorted(root.rglob("*.rs")))
    return tuple(out)


@lru_cache(maxsize=None)
def _find_literal(needle: str) -> Path | None:
    for path in _rust_files():
        try:
            if needle in path.read_text(encoding="utf-8", errors="replace"):
                return path
        except OSError:
            continue
    return None


def _app_crate(app_id: str) -> Path | None:
    """The crate that owns an app: ``bot<id>``, else the first crate naming it."""
    suffix = app_id.replace("-", "")
    direct = CRATES / f"bot{suffix}"
    if (direct / "src").is_dir():
        return direct
    for candidate in sorted(CRATES.glob("bot*")):
        if (candidate / "src").is_dir() and suffix and suffix in candidate.name.replace("bot", "", 1):
            return candidate
    return None


def _route_score(path: Path, app_id: str) -> int:
    text = path.as_posix()
    if "_tests.rs" in path.name or "/tests/" in text:
        return 9
    if f"/bot{app_id.replace('-', '')}/" in text:
        return 0
    if "main_module/routes/" in text:
        return 1
    if "routes" in path.name or "router" in path.name:
        return 2
    if path.name == "lib.rs":
        return 3
    if "endpoint_inventory" in text or "api_catalog" in text or "commands" in text:
        return 6
    return 4


@lru_cache(maxsize=None)
def _best_route_file(prefix: str, app_id: str) -> Path | None:
    """Router file for a prefix, preferring the app's own crate and routes."""
    hits = [path for path in _rust_files() if f'"{prefix}' in path.read_text(encoding="utf-8", errors="replace")]
    hits.sort(key=lambda path: (_route_score(path, app_id), path.as_posix()))
    return hits[0] if hits else None


def _crate_of(path: Path) -> Path | None:
    for parent in path.parents:
        if parent.parent == CRATES:
            return parent
    return None


def _client_module(app_id: str) -> str | None:
    directory = ROOT / "botui" / "ui" / "suite" / app_id
    if not directory.is_dir():
        return None
    for pattern in (f"{app_id}.js", f"{app_id}-inline.js", "modules/*.js", "*.js"):
        matches = sorted(directory.glob(pattern))
        if matches:
            return matches[0].relative_to(ROOT).as_posix()
    return None


def _storage(crate: Path | None) -> str | None:
    """Most-referenced botschema table in the crate, else its external store."""
    if crate is None:
        return None
    counts: dict[str, int] = {}
    for path in sorted((crate / "src").rglob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="replace")
        for table in SCHEMA_RE.findall(text):
            counts[table] = counts.get(table, 0) + 1
    if counts:
        stem = crate.name.removeprefix("bot")
        named = [table for table in counts if stem and stem in table]
        table = max(sorted(named or counts), key=lambda name: counts[name])
        return f"botschema::{table}"
    if any("secret/gbo" in path.read_text(encoding="utf-8", errors="replace")
           for path in sorted((crate / "src").rglob("*.rs"))):
        return "Vault secret/gbo"
    return crate.name


def flow_for(app_id: str) -> Flow:
    asset = next(item for item in inventory.assets() if item.app_id == app_id and item.kind == "flow")
    app = registry.apps().get(app_id)
    steps: list[Step] = []
    if app_id in SPECIAL:
        for index, (label, relative) in enumerate(SPECIAL[app_id]):
            if not (ROOT / relative).exists():
                raise SystemExit(f"flow {app_id}: stage {index + 1} points at a missing path: {relative}")
            steps.append(Step(label=label, detail=relative))
    else:
        page = asset.sources[0] if asset.sources else ""
        if not page:
            raise SystemExit(f"flow {app_id}: no app page found")
        steps.append(Step(label="App page", detail=page))
        module = _client_module(app_id)
        if module:
            steps.append(Step(label="Client module", detail=module))
        prefix = next((key for key, owner in registry.endpoint_prefixes().items() if owner == app_id), None)
        handler = _best_route_file(prefix, app_id) if prefix else None
        crate = _app_crate(app_id)
        if handler is not None:
            steps.append(Step(label=f"{prefix}  *", detail=handler.relative_to(ROOT).as_posix()))
            crate = _crate_of(handler) or crate
        elif crate is not None:
            steps.append(Step(label=crate.name, detail=crate.relative_to(ROOT).as_posix()))
        else:
            raise SystemExit(f"flow {app_id}: no REST prefix and no owning crate")
        storage = _storage(crate)
        if storage and storage != (crate.name if crate else ""):
            steps.append(Step(label=storage, detail=crate.relative_to(ROOT).as_posix() if crate else ""))
    title = app.title if app else asset.title
    return Flow(app_id=app_id, title=f"{title} flow", steps=tuple(steps))


def flows() -> list[Flow]:
    return [flow_for(asset.app_id) for asset in inventory.assets() if asset.kind == "flow"]
