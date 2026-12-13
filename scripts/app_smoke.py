#!/usr/bin/env python3
"""Per-app smoke harness (#3462).

Every app the shipped ``.product*`` profiles advertise (``apps=`` and
``preview_apps=``) must serve a real fragment with a stable root element. This
harness derives the app list and URLs from the registry, reads one selector per
app from ``issues/app-contracts/app-smoke.toml``, fetches every fragment over
HTTP and fails on a non-200, an empty body, a JSON/error shell or a missing
selector.

The default mode starts a throwaway static server over ``botui/ui`` so the
gate is fast and deterministic in CI (no botserver, no browser, no model
calls). ``--live BASE`` uses an already-running botserver instead, which is how
the ``app-surfaces`` job re-checks the real profile.

Usage:
    python3 scripts/app_smoke.py
    python3 scripts/app_smoke.py --live http://127.0.0.1:8080
    python3 scripts/app_smoke.py --self-test
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import urllib.error
import urllib.request
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(os.environ.get("GB_APP_SMOKE_ROOT") or Path(__file__).resolve().parents[1])
sys.path.insert(0, str(Path(__file__).resolve().parent))
from product_matrix import CORE_APPS, PRODUCT_FILES, parse_product  # noqa: E402

REGISTRY = ROOT / "botserver" / "src" / "apps" / "registry"
UI = ROOT / "botui" / "ui"
MANIFEST = ROOT / "issues" / "app-contracts" / "app-smoke.toml"
ENTRY_RE = re.compile(r'\b(id|url):\s*"([^"]+)"')
MIN_BODY = 200
TIMEOUT = 10
ERROR_MARKERS = (
    "page not found",
    "404 not found",
    "internal server error",
    "error loading app",
)
CSS_LINK_RE = re.compile(r"<link\b[^>]*>", re.IGNORECASE)
IMPORT_RE = re.compile(
    r"@import\s+(?:url\(\s*)?([\"']?)([^\"')]+)\1\s*\)?[^;]*;",
    re.IGNORECASE,
)
TOKEN_FILES = (
    "css/identity-tokens.css",
    "identity/tokens.css",
    "css/palette-tokens.css",
    "css/palette-tokens-part2.css",
)


class SmokeError(Exception):
    """One app failed the smoke contract."""


def registry_surfaces() -> dict[str, str]:
    """app id -> registry URL, pairing id/url in declaration order."""
    surfaces: dict[str, str] = {}
    for path in sorted(REGISTRY.glob("*.rs")):
        pairs = ENTRY_RE.findall(path.read_text(encoding="utf-8"))
        if len(pairs) % 2 != 0:
            raise SystemExit(
                f"app_smoke: {path.name} has an unpaired id/url; the registry "
                "layout changed and the surface list cannot be derived"
            )
        for (first, app_id), (second, url) in zip(pairs[::2], pairs[1::2]):
            if first != "id" or second != "url":
                raise SystemExit(
                    f"app_smoke: {path.name} declares `{first}: {app_id}` before "
                    f"`{second}: {url}`; expected id then url"
                )
            surfaces.setdefault(app_id, url)
    if not surfaces:
        raise SystemExit(f"app_smoke: no registry surfaces in {REGISTRY}")
    return surfaces


def advertised_apps() -> set[str]:
    """Union of apps/preview_apps across shipped profiles plus core surfaces."""
    apps: set[str] = set(CORE_APPS)
    for path in PRODUCT_FILES:
        profile = parse_product(path)
        apps.update(profile["apps"])
        apps.update(profile["preview_apps"])
    return apps


def load_manifest() -> dict[str, str]:
    try:
        import tomllib
    except ModuleNotFoundError as error:  # pragma: no cover - Python < 3.11
        raise SystemExit(f"app_smoke: Python 3.11+ (tomllib) is required: {error}")
    if not MANIFEST.is_file():
        raise SystemExit(f"app_smoke: missing manifest {MANIFEST}")
    with MANIFEST.open("rb") as handle:
        data = tomllib.load(handle)
    entries = data.get("app", {})
    selectors: dict[str, str] = {}
    for app, entry in entries.items():
        selector = str(entry.get("selector", "")).strip()
        if not selector:
            raise SystemExit(f"app_smoke: [app.{app}] has an empty selector")
        selectors[app] = selector
    return selectors


def path_for(url: str) -> str:
    return url.split("?", 1)[0] or "/"


def selector_matches(selector: str, body: str) -> bool:
    if selector.startswith("#"):
        return re.search(rf'id\s*=\s*["\']{re.escape(selector[1:])}["\']', body) is not None
    if selector.startswith("."):
        return (
            re.search(
                rf'class\s*=\s*["\'][^"\']*\b{re.escape(selector[1:])}\b',
                body,
            )
            is not None
        )
    if selector.startswith("[") and selector.endswith("]"):
        inner = selector[1:-1]
        if "=" in inner:
            name, value = inner.split("=", 1)
            value = value.strip().strip("\"'")
            return (
                re.search(
                    rf'{re.escape(name)}\s*=\s*["\']{re.escape(value)}["\']',
                    body,
                )
                is not None
            )
        return re.search(rf'\b{re.escape(inner)}\b', body) is not None
    raise SmokeError(f"unsupported selector syntax {selector!r}")


def stylesheet_hrefs(body: str) -> list[str]:
    hrefs: list[str] = []
    for tag in CSS_LINK_RE.findall(body):
        if not re.search(r'\brel\s*=\s*["\']stylesheet["\']', tag, re.IGNORECASE):
            continue
        match = re.search(r'\bhref\s*=\s*["\']([^"\']+)["\']', tag, re.IGNORECASE)
        if match:
            hrefs.append(match.group(1))
    return hrefs


def resolve_css(href: str, base: Path | None = None) -> Path:
    path = href.split("?", 1)[0].split("#", 1)[0]
    if path.startswith(("http://", "https://", "//")):
        raise SmokeError(f"external stylesheet {href!r} (local assets only)")
    if path.startswith("/suite/"):
        target = UI / path.lstrip("/")
    elif path.startswith("/"):
        raise SmokeError(f"stylesheet {href!r} leaves the suite root")
    elif base is not None:
        target = base / path
    else:
        raise SmokeError(f"stylesheet {href!r} is not absolute")
    if target.suffix.lower() != ".css":
        raise SmokeError(f"stylesheet {href!r} resolves to {target.suffix or 'no extension'} (expected .css)")
    return target.resolve()


def css_graph(entry: Path, seen: set[Path], depth: int = 0) -> list[Path]:
    if entry in seen:
        return []
    seen.add(entry)
    if not entry.is_file():
        raise SmokeError(f"missing stylesheet {entry.relative_to(UI)}")
    files = [entry]
    if depth >= 6:
        raise SmokeError(f"stylesheet import depth exceeds 6 at {entry.relative_to(UI)}")
    text = re.sub(r"/\*.*?\*/", "", entry.read_text(encoding="utf-8", errors="replace"), flags=re.S)
    for match in IMPORT_RE.finditer(text):
        files.extend(css_graph(resolve_css(match.group(2).strip(), entry.parent), seen, depth + 1))
    return files


def check_styles(app: str, route: str) -> None:
    fragment = (UI / route.lstrip("/")).resolve()
    if not fragment.is_file():
        raise SmokeError(f"missing fragment {fragment.relative_to(UI)}")
    body = fragment.read_text(encoding="utf-8", errors="replace")
    hrefs = stylesheet_hrefs(body)
    if not hrefs:
        if "<style" in body.lower():
            return
        raise SmokeError(f"GET {route} -> no stylesheet link and no inline style")
    keys = [href.split("?", 1)[0].split("#", 1)[0] for href in hrefs]
    duplicates = sorted({key for key in keys if keys.count(key) > 1})
    if duplicates:
        raise SmokeError(f"GET {route} -> stylesheet loaded twice: {', '.join(duplicates)}")

    seen: set[Path] = set()
    files: list[Path] = []
    for href in hrefs:
        files.extend(css_graph(resolve_css(href), seen))
    definitions: set[str] = set()
    for name in TOKEN_FILES:
        token_file = (UI / "suite" / name).resolve()
        if token_file.is_file():
            definitions.update(re.findall(r"(--id-[a-z0-9-]+)\s*:", token_file.read_text(encoding="utf-8")))
    for css in files:
        text = re.sub(r"/\*.*?\*/", "", css.read_text(encoding="utf-8", errors="replace"), flags=re.S)
        definitions.update(re.findall(r"(--id-[a-z0-9-]+)\s*:", text))
    missing: set[str] = set()
    for css in files:
        text = re.sub(r"/\*.*?\*/", "", css.read_text(encoding="utf-8", errors="replace"), flags=re.S)
        for token in re.findall(r"var\(\s*(--id-[a-z0-9-]+)\s*\)", text):
            if token not in definitions:
                missing.add(token)
    if missing:
        raise SmokeError(
            f"GET {route} -> unresolved design token(s): {', '.join(sorted(missing))}"
        )


def fetch(base: str, path: str) -> tuple[int, str, str]:
    request = urllib.request.Request(
        f"{base.rstrip('/')}{path}", headers={"Accept": "text/html,*/*"}
    )
    try:
        with urllib.request.urlopen(request, timeout=TIMEOUT) as response:
            return (
                response.status,
                response.headers.get("content-type", ""),
                response.read().decode("utf-8", "replace"),
            )
    except urllib.error.HTTPError as error:
        return (
            error.code,
            error.headers.get("content-type", ""),
            error.read().decode("utf-8", "replace"),
        )
    except urllib.error.URLError as error:
        raise SmokeError(f"GET {path} did not answer ({error.reason})") from error


def check_fragment(base: str, app: str, path: str, selector: str) -> None:
    status, content_type, body = fetch(base, path)
    if status != 200:
        raise SmokeError(f"GET {path} -> {status} (expected 200)")
    if "text/html" not in content_type:
        raise SmokeError(f"GET {path} -> content-type {content_type!r} (expected text/html)")
    text = body.strip()
    if len(text) < MIN_BODY:
        raise SmokeError(f"GET {path} -> empty/tiny shell ({len(text)} bytes)")
    lowered = text.lower()
    marker = next((item for item in ERROR_MARKERS if item in lowered), None)
    if marker:
        raise SmokeError(f"GET {path} -> error shell contains {marker!r}")
    if text.startswith("{") and "error" in lowered[:200]:
        raise SmokeError(f"GET {path} -> JSON error payload instead of an app fragment")
    if not selector_matches(selector, body):
        raise SmokeError(f"GET {path} -> missing root selector {selector!r} for {app}")


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *_args) -> None:  # noqa: ANN002 - stdlib signature
        return


def start_static() -> tuple[ThreadingHTTPServer, str]:
    handler = lambda *args, **kwargs: QuietHandler(  # noqa: E731
        *args, directory=str(UI), **kwargs
    )
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, f"http://127.0.0.1:{server.server_address[1]}"


def run_check(base: str | None) -> int:
    surfaces = registry_surfaces()
    manifest = load_manifest()
    advertised = advertised_apps()

    missing = sorted(advertised - set(manifest))
    extra = sorted(set(manifest) - set(surfaces))
    unknown = sorted(set(manifest) - set(surfaces) - advertised)
    errors: list[str] = []
    if missing:
        errors.append(
            "manifest misses advertised app(s): " + ", ".join(missing)
        )
    if extra or unknown:
        errors.append(
            "manifest names app(s) the registry does not serve: "
            + ", ".join(sorted(set(extra) | set(unknown)))
        )
    if errors:
        for error in errors:
            print(f"FAIL {error}", file=sys.stderr)
        return 1

    targets = sorted(advertised)
    for path in sorted({path_for(surfaces[app]) for app in targets}):
        if not (UI / path.lstrip("/")).is_file():
            errors.append(f"missing fragment file botui/ui{path}")

    server = None
    if base is None:
        server, base = start_static()
    try:
        for app in targets:
            path = path_for(surfaces[app])
            try:
                check_fragment(base, app, path, manifest[app])
                check_styles(app, path)
                print(f"ok   {app:<16} {path}")
            except SmokeError as error:
                errors.append(f"{app}: {error}")
    finally:
        if server is not None:
            server.shutdown()
            server.server_close()

    if errors:
        for error in errors:
            print(f"FAIL {error}", file=sys.stderr)
        print(f"app_smoke: {len(errors)} failure(s) across {len(targets)} apps", file=sys.stderr)
        return 1
    print(f"app_smoke: {len(targets)} advertised apps answered 200 with a root selector")
    return 0


def self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "botserver" / "src" / "apps" / "registry").mkdir(parents=True)
        (root / "botui" / "ui" / "suite" / "demo").mkdir(parents=True)
        (root / "issues" / "app-contracts").mkdir(parents=True)
        (root / "botserver" / ".product").write_text(
            "apps=demo\npreview_apps=settings\nhidden_apps=\n", encoding="utf-8"
        )
        fragment = (
            '<link rel="stylesheet" href="/suite/demo/demo.css" />'
            '<div class="gb-app" data-gb-app="demo">'
            + ("<p>demo body</p>" * 40)
            + "</div>"
        )
        (root / "botui" / "ui" / "suite" / "demo" / "demo.html").write_text(
            fragment, encoding="utf-8"
        )
        demo_css = root / "botui" / "ui" / "suite" / "demo" / "demo.css"
        demo_css.write_text(".gb-app { color: var(--id-ink); }\n", encoding="utf-8")
        (root / "botui" / "ui" / "suite" / "settings").mkdir(parents=True)
        (root / "botui" / "ui" / "suite" / "settings" / "settings.css").write_text(
            '[data-gb-app="settings"] { color: var(--id-ink); }\n', encoding="utf-8"
        )
        (root / "botui" / "ui" / "suite" / "settings" / "index.html").write_text(
            '<link rel="stylesheet" href="/suite/settings/settings.css" />'
            '<div data-gb-app="settings">' + ("<p>settings</p>" * 40) + "</div>",
            encoding="utf-8",
        )
        (root / "botui" / "ui" / "suite" / "about").mkdir(parents=True)
        (root / "botui" / "ui" / "suite" / "about" / "about.css").write_text(
            ".about-container { color: var(--id-ink); }\n", encoding="utf-8"
        )
        (root / "botui" / "ui" / "suite" / "about" / "about.html").write_text(
            '<link rel="stylesheet" href="/suite/about/about.css" />'
            '<div class="about-container">' + ("<p>about</p>" * 40) + "</div>",
            encoding="utf-8",
        )
        token_file = root / "botui" / "ui" / "suite" / "css" / "identity-tokens.css"
        token_file.parent.mkdir(parents=True, exist_ok=True)
        token_file.write_text(":root { --id-ink: #2c2c2c; }\n", encoding="utf-8")
        (root / "botserver" / "src" / "apps" / "registry" / "entries.rs").write_text(
            'app(AppSpec { id: "demo", url: "/suite/demo/demo.html" });\n'
            'app(AppSpec { id: "settings", url: "/suite/settings/index.html" });\n'
            'app(AppSpec { id: "about", url: "/suite/about/about.html" });\n',
            encoding="utf-8",
        )
        manifest = (
            "[app.demo]\nselector = '[data-gb-app=\"demo\"]'\n\n"
            "[app.settings]\nselector = '[data-gb-app=\"settings\"]'\n\n"
            "[app.about]\nselector = '.about-container'\n"
        )
        manifest_path = root / "issues" / "app-contracts" / "app-smoke.toml"
        manifest_path.write_text(manifest, encoding="utf-8")

        env = {**os.environ, "GB_APP_SMOKE_ROOT": str(root), "GB_PRODUCT_ROOT": str(root)}
        script = Path(__file__).resolve()
        clean = subprocess.run(
            [sys.executable, str(script)], env=env, capture_output=True, text=True
        )
        if clean.returncode != 0:
            print(f"self-test: clean fixture failed:\n{clean.stdout}\n{clean.stderr}")
            return 1

        demo_css.write_text(
            '@import url("missing.css");\n.gb-app { color: var(--id-ink); }\n',
            encoding="utf-8",
        )
        broken_style = subprocess.run(
            [sys.executable, str(script)], env=env, capture_output=True, text=True
        )
        if broken_style.returncode == 0:
            print("self-test: missing CSS import did not fail")
            return 1
        demo_css.write_text(".gb-app { color: var(--id-ink); }\n", encoding="utf-8")

        (root / "botui" / "ui" / "suite" / "demo" / "demo.html").write_text(
            '<div class="gb-state gb-state-error">' + ("<p>error</p>" * 40) + "</div>",
            encoding="utf-8",
        )
        broken = subprocess.run(
            [sys.executable, str(script)], env=env, capture_output=True, text=True
        )
        if broken.returncode == 0:
            print("self-test: missing selector did not fail")
            return 1

        (root / "botui" / "ui" / "suite" / "demo" / "demo.html").write_text(
            fragment, encoding="utf-8"
        )
        manifest_path.write_text(
            "[app.settings]\nselector = '[data-gb-app=\"settings\"]'\n\n"
            "[app.about]\nselector = '.about-container'\n",
            encoding="utf-8",
        )
        uncovered = subprocess.run(
            [sys.executable, str(script)], env=env, capture_output=True, text=True
        )
        if uncovered.returncode == 0:
            print("self-test: missing manifest entry did not fail")
            return 1
        print("SELFTEST PASS: selector, error-shell and manifest coverage gates fail closed")
        return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="#3462 per-app smoke harness")
    parser.add_argument("--live", metavar="BASE", help="probe an already-running server")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--report", help="write a JSON report to this path")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    code = run_check(args.live)
    if args.report:
        Path(args.report).write_text(
            json.dumps({"ok": code == 0, "live": args.live, "apps": sorted(advertised_apps())}),
            encoding="utf-8",
        )
    return code


if __name__ == "__main__":
    raise SystemExit(main())
