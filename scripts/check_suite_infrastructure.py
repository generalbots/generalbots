#!/usr/bin/env python3
"""Report source coverage for the suite modernization inventory (#3655)."""

import argparse
import json
import re

from check_app_transport import ROOT, REGISTRY, load

SUITE = ROOT / "botui/ui/suite"
SERVER = ROOT / "botserver/src/apps/registry"
REFERENCE_APPS = ("docs", "xrm", "vibe")
AUTH_STORAGE = re.compile(
    r"""(?:localStorage|sessionStorage)\s*\.\s*getItem\s*\(\s*['"]"""
    r"""(?:gb-access-token|gb-ws-token|management_token|token|id_token|gb_token)['"]"""
)
CLIENT_ENTRIES = re.compile(r'\{ id: "([^"]+)"[^\n]*?hxGet: "([^"]+)"')
SERVER_ENTRIES = re.compile(r'\bid:\s*"([^"]+)"[^}]*?\burl:\s*"([^"]+)"')


def source_files(app_id, route):
    fragment = SUITE.parent / route.split("?", 1)[0].lstrip("/")
    directory = SUITE / app_id
    files = {
        path
        for suffix in ("*.js", "*.css", "*.html")
        for path in directory.rglob(suffix)
        if "vendor" not in path.relative_to(directory).parts
    }
    if fragment.is_file():
        files.add(fragment)
    return sorted(files)


def inventory():
    _, ids, transports, _ = load()
    registry = REGISTRY.read_text().split("const APPS_REGISTRY = [", 1)[1].split("];", 1)[0]
    client = dict(CLIENT_ENTRIES.findall(registry))
    server = {}
    for path in sorted(SERVER.glob("entries*.rs")):
        server.update(SERVER_ENTRIES.findall(path.read_text()))
    if ids != set(client):
        raise ValueError("Every static suite entry must declare an inventory launch route.")
    for app_id in sorted(client.keys() | server.keys()):
        route = server.get(app_id, client.get(app_id, ""))
        sources = source_files(app_id, route)
        content = [(str(path.relative_to(ROOT)), path.read_text(encoding="utf-8")) for path in sources]
        patterns = {
            "commands": r"GBCommands|GBCommandRegistry|data-command",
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
            "signals": signals,
            "runtime_role_and_data_scope": "requires server and UAT review (#3663)",
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-reference-apps", action="store_true")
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
        return
    print(json.dumps(list(inventory()), indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
