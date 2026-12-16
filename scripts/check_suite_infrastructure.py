#!/usr/bin/env python3
"""Report source coverage for the suite modernization inventory (#3655).

`--check-reference-apps` also rejects a new app-owned token lookup: every
registry app must use GBSecurity/GBSession, unless it is a reviewed
SHARED_SESSION_EXCEPTIONS entry with a named child ticket.
"""

import argparse
import json
import re
from pathlib import Path
from urllib.parse import urlsplit

from check_app_transport import ROOT, REGISTRY, load

SUITE = ROOT / "botui/ui/suite"
SERVER = ROOT / "botserver/src/apps/registry"
REFERENCE_APPS = (
    "docs", "xrm", "vibe", "slides", "calendar", "sheet", "mail", "drive", "tasks",
    "approvals", "assistant", "automations", "banking", "browser", "canvas", "events",
    "goals", "hr", "integrations", "links", "lists", "memory", "migration", "notes",
    "people", "photos", "plan", "pos", "settings", "terminal", "translation",
)
# Reviewed exceptions: apps whose own files still read a token key directly.
# Each entry names the child work that owns the remaining replacement; a new
# app must use GBSecurity/GBSession instead of growing this list.
SHARED_SESSION_EXCEPTIONS = {
    "chat": "#3670 left the chat socket path; #3680 owns the focused chat work.",
    "editor": "#3691 owns the editor session and change-review migration.",
    "meet": "#3685 owns the Meet recording/signalling credential cleanup.",
    "minutes": "#3685 owns the Minutes composer and recording credential cleanup.",
}
AUTH_STORAGE = re.compile(
    r"""(?:localStorage|sessionStorage)\s*\.\s*getItem\s*\(\s*['"]"""
    r"""(?:gb-access-token|gb-ws-token|management_token|token|id_token|gb_token)['"]"""
)
CLIENT_ENTRIES = re.compile(r'\{ id: "([^"]+)"[^\n]*?hxGet: "([^"]+)"')
SERVER_ENTRIES = re.compile(r'\bid:\s*"([^"]+)"[^}]*?\burl:\s*"([^"]+)"')


ASSET = re.compile(r"""(?:src|href)\s*=\s*['"]([^'"]+)['"]""", re.IGNORECASE)
COMMAND = re.compile(r"""data-gb-command\s*=\s*['"]([a-z][a-z0-9_.-]+)['"]""")


def suite_asset(url):
    parsed = urlsplit(url)
    if parsed.scheme or parsed.netloc or not parsed.path.startswith("/suite/"):
        return None
    path = (SUITE.parent / parsed.path.lstrip("/")).resolve()
    if not path.is_relative_to(SUITE) or "vendor" in path.relative_to(SUITE).parts:
        return None
    if path.suffix in {".js", ".css", ".html"} and path.is_file():
        return path
    return None


def source_files(app_id, routes):
    directory = SUITE / app_id if re.fullmatch(r"[a-z][a-z0-9_-]*", app_id) else None
    files = {
        path
        for suffix in ("*.js", "*.css", "*.html")
        for path in (directory.rglob(suffix) if directory else ())
        if "vendor" not in path.relative_to(directory).parts
    }
    for route in routes:
        fragment = suite_asset(route)
        if fragment is None:
            continue
        files.add(fragment)
        # A number of registry entries load an HTML fragment outside the
        # app-ID directory. Include the assets the fragment actually loads.
        for url in ASSET.findall(fragment.read_text(encoding="utf-8")):
            asset = suite_asset(url)
            if asset is not None:
                files.add(asset)
    return sorted(files)


def inventory(catalog):
    _, ids, transports, _ = load()
    registry = REGISTRY.read_text().split("const APPS_REGISTRY = [", 1)[1].split("];", 1)[0]
    client = dict(CLIENT_ENTRIES.findall(registry))
    server = {}
    for path in sorted(SERVER.glob("entries*.rs")):
        server.update(SERVER_ENTRIES.findall(path.read_text()))
    if ids != set(client):
        raise ValueError("Every static suite entry must declare an inventory launch route.")
    deployed = {app["id"]: app for app in catalog.get("apps", [])}
    for app_id in sorted(client.keys() | server.keys() | deployed.keys()):
        live = deployed.get(app_id)
        routes = [client.get(app_id), server.get(app_id), live and live.get("url")]
        sources = source_files(app_id, (route for route in routes if route))
        content = [(str(path.relative_to(ROOT)), path.read_text(encoding="utf-8")) for path in sources]
        patterns = {
            "commands": r"GBCommands|GBCommandRegistry|data-(?:gb-)?command",
            "icons": r"GBIcons|data-icon=",
            "theme": r"--id-",
            "panes": r"GBFrame|data-gb-pane",
            "requests": r"GBSession|GBSecurity|GBShared",
            "lifecycle": r"GBAppLifecycle",
            "feedback": r"GBToasts|GBAppKit",
            "chat": r"GBEntityChat",
            "local_credential_lookup": AUTH_STORAGE,
        }
        signals = {
            label: [path for path, source in content if re.search(pattern, source)]
            for label, pattern in patterns.items()
        }
        yield {
            "id": app_id,
            "embedded_route": client.get(app_id),
            "catalog_source_route": server.get(app_id),
            "transport": transports.get(app_id, "unreviewed"),
            "live_catalog": None if live is None else {
                key: live.get(key)
                for key in ("url", "launcher_visibility", "enabled", "compiled", "available", "commands")
            },
            "static_toolbar_command_ids": sorted({
                command for _, source in content for command in COMMAND.findall(source)
            }),
            "signals": signals,
            "runtime_role_and_data_scope": "requires server and UAT review (#3663)",
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-reference-apps", action="store_true")
    parser.add_argument("--catalog", type=Path, help="Authorized, sanitized catalog JSON to join by ID")
    args = parser.parse_args()
    if args.check_reference_apps:
        matches = [
            str(path.relative_to(ROOT))
            for app_id in REFERENCE_APPS
            for path in sorted((SUITE / app_id).rglob("*.js"))
            if AUTH_STORAGE.search(path.read_text(encoding="utf-8"))
        ]
        if matches:
            parser.exit(1, "Use shared session credentials in: " + ", ".join(matches) + "\n")
        _, ids, _, _ = load()
        unreviewed = []
        for app_id in sorted(ids - set(REFERENCE_APPS) - set(SHARED_SESSION_EXCEPTIONS)):
            for path, source in ((path, path.read_text(encoding="utf-8"))
                                 for path in source_files(app_id, ())
                                 if path.suffix == ".js"):
                if AUTH_STORAGE.search(source):
                    unreviewed.append(str(path.relative_to(ROOT)))
        if unreviewed:
            parser.exit(
                1,
                "New app-owned credential lookups need a reviewed #3655 exception: "
                + ", ".join(unreviewed) + "\n",
            )
        return
    catalog = json.loads(args.catalog.read_text(encoding="utf-8")) if args.catalog else {}
    print(json.dumps(list(inventory(catalog)), indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
