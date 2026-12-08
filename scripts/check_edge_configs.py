#!/usr/bin/env python3
"""Validate the generated edge (HA) configuration fixtures (#3164).

The repository ships the HA shape of the three edge services as a renderer
(`botserver/crates/botcorepkg/src/edge_ha/`) plus committed fixtures under
`botserver/crates/botcorepkg/testdata/edge/`. A fixture that nothing validates
rots, so this gate:

1. runs `caddy validate --adapter caddyfile` on the Caddyfile fixture when a
   `caddy` binary is installed (the authoritative parser);
2. parses the CoreDNS zone and checks the record set — one `A` record per
   replica, a positive SOA serial, absolute `NS` targets, no duplicate line —
   and uses `named-checkzone` when BIND's tools are installed;
3. checks the LiveKit configuration for the coordination block, the key store
   and the readiness port;
4. checks the chat vhost template — the one host that serves two upstreams —
   for the API/WebSocket split **and** for `/ready` and `/health`, which live on
   botserver: a vhost that leaves them on the UI side answers `404` publicly
   while the process answers instantly (#3162);
5. fails when a fixture is orphaned: every file must be read by
   `edge_ha_tests.rs`, so the Rust tests validate the same bytes this script
   checks.

Usage::

    python3 scripts/check_edge_configs.py            # report, exit 0
    python3 scripts/check_edge_configs.py --check    # exit 1 on a violation
    python3 scripts/check_edge_configs.py --self-test

Pure Python and no network; `caddy`/`named-checkzone` are used only when they
happen to be installed, which is what makes the same gate useful on a developer
laptop and in CI.
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from edge_config_checks import (  # sibling module; the path above makes it importable
    AUTH_MATCHER,
    check_caddyfile,
    check_chat_vhost,
    check_meet,
    check_zone,
    external_available,
    external_caddy,
    external_zone,
)

REPO = Path(__file__).resolve().parent.parent
FIXTURE_DIR = REPO / "botserver" / "crates" / "botcorepkg" / "testdata" / "edge"
CADDYFILE = FIXTURE_DIR / "Caddyfile.ha"
CHAT_VHOST = FIXTURE_DIR / "chat-vhost.caddy"
ZONE = FIXTURE_DIR / "example.org.zone"
MEET = FIXTURE_DIR / "meet-config.yaml"
RUST_TESTS = REPO / "botserver" / "crates" / "botcorepkg" / "src" / "edge_ha_tests.rs"


def orphan_errors() -> list[str]:
    """A fixture no Rust test reads is dead weight: fail closed."""
    if not RUST_TESTS.is_file():
        return [f"{RUST_TESTS.relative_to(REPO)} is missing"]
    tests = RUST_TESTS.read_text(encoding="utf-8")
    errors: list[str] = []
    for fixture in (CADDYFILE, CHAT_VHOST, ZONE, MEET):
        if fixture.name not in tests:
            errors.append(f"{fixture.name} is not read by edge_ha_tests.rs")
    return errors


def scan() -> dict[str, list[str]]:
    """Validate every fixture in place; returns errors by fixture group."""
    results: dict[str, list[str]] = {}
    for fixture, checker, extra in (
        (CADDYFILE, check_caddyfile, external_caddy),
        (CHAT_VHOST, check_chat_vhost, None),
        (ZONE, check_zone, external_zone),
        (MEET, check_meet, None),
    ):
        if not fixture.is_file():
            results[fixture.name] = [f"missing fixture {fixture}"]
            continue
        text = fixture.read_text(encoding="utf-8")
        errors = checker(text)
        if extra is not None:
            errors.extend(extra(fixture))
        results[fixture.name] = errors
    results["testdata"] = orphan_errors()
    return results


def self_test() -> int:
    """Mutate each fixture and assert the matching check catches it."""
    cases: list[tuple[str, str, str]] = [
        (
            "caddy redirect removed",
            CADDYFILE.read_text(encoding="utf-8").replace(
                f"\tredir {AUTH_MATCHER} https://login.example.org{{uri}} 308\n", "", 1
            ),
            "caddy",
        ),
        (
            "caddy retry removed on two replicas",
            CADDYFILE.read_text(encoding="utf-8").replace("\t\tlb_try_duration 5s\n", ""),
            "caddy",
        ),
        (
            "chat vhost lost /ready",
            CHAT_VHOST.read_text(encoding="utf-8").replace(
                "/ws/* /ready /health", "/ws/* /health", 1
            ),
            "chat",
        ),
        (
            "chat vhost lost /health",
            CHAT_VHOST.read_text(encoding="utf-8").replace(
                "/ws/* /ready /health", "/ws/* /ready", 1
            ),
            "chat",
        ),
        (
            "chat vhost lost the botserver split",
            CHAT_VHOST.read_text(encoding="utf-8").replace(
                "@gb_chat_botserver path /api/* /ws /ws/* /ready /health",
                "@gb_chat_botserver path /api/*",
                1,
            ),
            "chat",
        ),
        (
            "chat vhost sends both sides to one upstream",
            CHAT_VHOST.read_text(encoding="utf-8").replace(
                "reverse_proxy 192.0.2.20:3000 192.0.2.21:3000 {",
                "reverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {",
                1,
            ),
            "chat",
        ),
        (
            "zone address broken",
            ZONE.read_text(encoding="utf-8").replace(
                "system\tIN\tA\t192.0.2.21", "system\tIN\tA\tnot-an-address"
            ),
            "zone",
        ),
        (
            "zone duplicate record",
            ZONE.read_text(encoding="utf-8").replace(
                "chat\tIN\tA\t192.0.2.21\n",
                "chat\tIN\tA\t192.0.2.21\nchat\tIN\tA\t192.0.2.21\n",
            ),
            "zone",
        ),
        (
            "redis address removed",
            MEET.read_text(encoding="utf-8").replace('  address: "cache:6379"\n', ""),
            "meet",
        ),
        (
            "zone lost its HA shape",
            "\n".join(
                line
                for line in ZONE.read_text(encoding="utf-8").splitlines()
                if line not in ("system\tIN\tA\t192.0.2.21", "chat\tIN\tA\t192.0.2.21")
            )
            + "\n",
            "zone",
        ),
    ]
    checks = {
        "caddy": check_caddyfile,
        "chat": check_chat_vhost,
        "zone": check_zone,
        "meet": check_meet,
    }
    failures = 0
    for name, text, kind in cases:
        errors = checks[kind](text)
        if errors:
            print(f"  OK   self-test caught: {name}")
        else:
            failures += 1
            print(f"  FAIL self-test missed: {name}")
    if failures:
        print(f"check_edge_configs --self-test: FAIL — {failures} case(s) not caught")
        return 1
    print(f"check_edge_configs --self-test: OK — {len(cases)} mutations caught")
    return 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    check = "--check" in argv
    results = scan()
    failures = 0
    for name, errors in results.items():
        if errors:
            failures += len(errors)
            for error in errors:
                print(f"FAIL {name}: {error}")
        else:
            print(f"OK   {name}")
    parser = (
        "caddy validate + named-checkzone"
        if external_available()
        else "structural parser (no caddy/named-checkzone)"
    )
    if failures:
        print(f"check_edge_configs: FAIL — {failures} violation(s) [parser: {parser}]")
        return 1 if check else 0
    print(f"check_edge_configs: OK — {len(results)} fixture group(s) [parser: {parser}]")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
