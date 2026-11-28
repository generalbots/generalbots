#!/usr/bin/env python3
"""Check BotBook redirects (issue #3000).

Offline mode validates the generated Caddy snippet, JSON map and fallback stubs,
and proves the graph has no redirect chains. --live additionally probes the
published site: every old URL must answer 301 with the exact final path, and
that path must answer 200 without another redirect.

Usage:
    python3 scripts/check_botbook_redirects.py --check
    python3 scripts/check_botbook_redirects.py --live
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INDEX = ROOT / "botbook" / "redirects.json"
CADDY = ROOT / "botbook" / "redirects.caddy"
STUBS = ROOT / "botbook" / "redirects"
BASE = os.environ.get("DOCS_BASE", "https://docs.generalbots.org").rstrip("/")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, request, fp, code, message, headers, newurl):
        return None


def load() -> dict[str, str]:
    if not INDEX.is_file():
        raise SystemExit("redirects: FAIL — run scripts/gen_botbook_redirects.py first")
    return json.loads(INDEX.read_text(encoding="utf-8"))


def offline(mapping: dict[str, str]) -> list[str]:
    problems: list[str] = []
    caddy = CADDY.read_text(encoding="utf-8") if CADDY.is_file() else ""
    for old, target in mapping.items():
        if old == target:
            problems.append(f"self redirect: {old}")
        if f"redir {old} {target} 301" not in caddy:
            problems.append(f"Caddy rule missing: {old} -> {target}")
        stub = STUBS / old.lstrip("/") / "index.html"
        if not stub.is_file() or f'rel="canonical" href="{BASE}{target}"' not in stub.read_text(encoding="utf-8"):
            problems.append(f"stub missing or wrong canonical: {old}")
    # A source must never be another rule's target: that would create a chain.
    chained = sorted(set(mapping.values()) & set(mapping))
    problems.extend(f"redirect chain via {path}" for path in chained)
    return problems


def status(url: str, _opener: object) -> tuple[int, str, str]:
    """Probe with curl: some hosts are reachable only through the local proxy
    that curl honours, while urllib sees 'Network is unreachable'."""
    import subprocess

    result = subprocess.run(
        ["curl", "-s", "-o", "/dev/null", "-w", "%{http_code} %{redirect_url} %{url_effective}",
         "--max-time", "20", url],
        capture_output=True,
        text=True,
        check=False,
    )
    parts = result.stdout.strip().split(" ", 2)
    if len(parts) < 3:
        return 0, ""
    code = int(parts[0]) if parts[0].isdigit() else 0
    return code, parts[1], parts[2]


def live(mapping: dict[str, str]) -> list[str]:
    problems: list[str] = []
    for old, target in mapping.items():
        probe = status(BASE + old, None)
        code, location = probe[0], probe[1]
        if code != 301:
            problems.append(f"{old}: expected 301, got {code}")
            continue
        if location.rstrip("/") not in {(BASE + target).rstrip("/"), target.rstrip("/")}:
            problems.append(f"{old}: 301 to {location}, expected {target}")
            continue
        final_probe = status(BASE + target, None)
        final_code, final_url = final_probe[0], final_probe[2]
        if final_code != 200:
            problems.append(f"{target}: expected 200, got {final_code}")
        elif final_url.rstrip("/") != (BASE + target).rstrip("/"):
            problems.append(f"{target}: final URL {final_url} differs from target")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--live", action="store_true")
    args = parser.parse_args()
    if not (args.check or args.live):
        parser.error("choose --check or --live")
    mapping = load()
    problems = offline(mapping)
    if args.live and not problems:
        problems = live(mapping)
    if problems:
        for item in problems[:30]:
            print(f"redirects: {item}")
        print(f"redirects: FAIL — {len(problems)} problem(s)")
        return 1
    mode = "offline" if args.check else "live"
    print(f"redirects: {mode} OK — {len(mapping)} rules, no chains")
    return 0


if __name__ == "__main__":
    sys.exit(main())
