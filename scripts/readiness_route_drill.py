#!/usr/bin/env python3
"""Offline drill for the readiness route set (issue #3162).

The runbook's full drill seals a Vault and unseals it again, which needs a
maintenance window on a real host. This drill is the part that can run on every
push and on an operator's laptop: it reads the source that decides which
readiness paths the edge serves and asserts the deployed contract. It seals
nothing, opens no socket and needs no store.

What it proves
--------------
1. `GET /api/ready` is mounted in `routes/api_setup.rs`. The public hosts proxy
   only `/api/*` (and `/ws`) to botserver, so this is the path that is actually
   reachable; the unprefixed `/ready` used to answer 404 there from the static
   UI server while `/api/health` worked.
2. `GET /ready` stays mounted as the loopback alias the desktop sidecar probes
   and the runbook uses.
3. Neither readiness path is anonymous: the payload carries build metadata and
   admission telemetry (#2756, #2757), so only `/health` and `/api/health` are
   in the public route list.
4. `GET /api/ready` is in the endpoint inventory, which is what makes
   `scripts/check_route_contract.py` fail if the mount is removed while the
   catalog still promises the route.

The verdict drill (canned `/v1/sys/health` bodies -> HTTP status and `reason`)
is a Rust unit test, `the_drill_maps_every_vault_answer_to_a_status_and_reason`
in `botserver/src/main_module/readiness_tests.rs`: the mapping lives in
`vault_status::classify` + `readiness::verdict`, and re-implementing those rules
in Python would be a second copy that can silently disagree with the process.

Usage:
    python3 scripts/readiness_route_drill.py
    python3 scripts/readiness_route_drill.py --self-test

Exit codes: 0 = contract holds, 1 = drift, 2 = usage error.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
API_SETUP = Path("botserver/src/main_module/routes/api_setup.rs")
PUBLIC_ROUTES = Path("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs")
INVENTORY_GLOB = "endpoint_inventory*.rs"
INVENTORY_ROOT = Path("botserver/src/core/bot")

READY_HANDLER = "crate::main_module::health_ready"
MOUNT_READY_API = f'.route("/api/ready", get({READY_HANDLER}))'
MOUNT_READY_ALIAS = f'.route("/ready", get({READY_HANDLER}))'
PUBLIC_HEALTH = ('routes.read("/health");', 'routes.read("/api/health");')
FORBIDDEN_PUBLIC = ('routes.read("/ready");', 'routes.read("/api/ready");')
CATALOG_READY = 'path: "/api/ready"'


def read(relative: Path) -> str:
    """Source text, or empty when the file is gone (reported as drift)."""
    path = ROOT / relative
    try:
        return path.read_text(encoding="utf-8")
    except OSError as error:
        print(f"cannot read {relative}: {error}", file=sys.stderr)
        return ""


def inventory_text() -> str:
    """Every catalog chunk, concatenated: the inventory is split by path order."""
    root = ROOT / INVENTORY_ROOT
    chunks = [read(path.relative_to(ROOT)) for path in sorted(root.glob(INVENTORY_GLOB))]
    for directory in sorted(root.glob("endpoint_inventory_*")):
        if directory.is_dir():
            chunks.extend(read(path.relative_to(ROOT)) for path in sorted(directory.rglob("*.rs")))
    return "\n".join(chunks)


def check_route_set(api_setup: str, public_routes: str, catalog: str) -> list[str]:
    """Return the contract violations. Pure, so --self-test can feed mutants."""
    problems: list[str] = []
    if not api_setup:
        problems.append(f"{API_SETUP} is missing; cannot prove the mount")
    else:
        if MOUNT_READY_API not in api_setup:
            problems.append(
                "GET /api/ready is not mounted: the deployed edge only proxies "
                "/api/*, so readiness is unreachable (404 at the public host)"
            )
        if MOUNT_READY_ALIAS not in api_setup:
            problems.append(
                "GET /ready alias is gone: the desktop sidecar probe and the "
                "runbook use it on loopback"
            )
    if not public_routes:
        problems.append(f"{PUBLIC_ROUTES} is missing; cannot prove the auth posture")
    else:
        for entry in PUBLIC_HEALTH:
            if entry not in public_routes:
                problems.append(f"public liveness entry {entry} is gone")
        for entry in FORBIDDEN_PUBLIC:
            if entry in public_routes:
                problems.append(
                    f"{entry} makes the deep readiness map anonymous; its payload "
                    "carries build metadata and admission telemetry (#2756, #2757)"
                )
    if CATALOG_READY not in catalog:
        problems.append(
            'GET /api/ready is not in the endpoint inventory, so the route '
            "contract guard cannot notice the mount being removed"
        )
    return problems


def self_test() -> int:
    """Each mutation must be caught by the same checks the real run uses."""
    api_setup = f"{MOUNT_READY_API}\n{MOUNT_READY_ALIAS}\n"
    public_routes = "routes.read(\"/health\");\nroutes.read(\"/api/health\");\n"
    catalog = f'ApiEndpoint {{ method: "GET", {CATALOG_READY}, summary: "x" }},\n'
    assert check_route_set(api_setup, public_routes, catalog) == [], "clean set must pass"

    without_api = check_route_set(MOUNT_READY_ALIAS, public_routes, catalog)
    assert any("/api/ready is not mounted" in p for p in without_api), "missing mount missed"

    without_alias = check_route_set(MOUNT_READY_API, public_routes, catalog)
    assert any("alias is gone" in p for p in without_alias), "missing alias missed"

    leaked = check_route_set(
        api_setup, public_routes + FORBIDDEN_PUBLIC[1] + "\n", catalog
    )
    assert any("anonymous" in p for p in leaked), "anonymous deep route missed"

    no_health = check_route_set(api_setup, "", catalog)
    assert any("cannot prove the auth posture" in p for p in no_health), "missing source missed"

    no_catalog = check_route_set(api_setup, public_routes, "")
    assert any("endpoint inventory" in p for p in no_catalog), "missing catalog missed"
    print("self-test: all 6 checks passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--self-test", action="store_true", help="prove the checks bite")
    arguments = parser.parse_args()
    if arguments.self_test:
        return self_test()

    problems = check_route_set(
        read(API_SETUP), read(PUBLIC_ROUTES), inventory_text()
    )
    print("readiness route set:")
    print("  GET /api/ready   deployed edge (proxied /api/*)   authenticated")
    print("  GET /ready       loopback alias (sidecar, runbook) authenticated")
    print("  GET /api/health  public liveness (LB probes)       anonymous")
    for problem in problems:
        print(f"FAIL: {problem}", file=sys.stderr)
    if problems:
        print(f"readiness route drill FAILED ({len(problems)} violations)", file=sys.stderr)
        return 1
    print("readiness route drill OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
