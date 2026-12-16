#!/usr/bin/env python3
"""#3327 — legacy XRM → GB capability parity contract.

Static only: no server, no cargo and no database. The checks pin the three
places that describe the migration so they cannot drift apart:

* `migration/xrm/map.rs` — legacy table → GB target, plus its shipped/gap
  declaration;
* `botxrm/src/compat/capabilities.rs` — capability → owner route table;
* `issues/app-contracts/apps.toml` — the app contract the launcher is checked
  against.

The pre-#3329 `/api/crm/*` surface must survive only as a 410 tombstone with a
canonical `/api/xrm/*` hint.

Run::

    python3 -m unittest scripts.tests.test_xrm_parity -v
"""

from __future__ import annotations

import re
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
XRM = ROOT / "botserver" / "src" / "main_module" / "migration" / "xrm"
BOTXRM = ROOT / "botserver" / "crates" / "botxrm" / "src"
CONTRACTS = ROOT / "issues" / "app-contracts" / "apps.toml"
SOURCE_ROOTS = (ROOT / "botserver" / "src", ROOT / "botserver" / "crates")

TUPLE_RE = re.compile(
    r'\(\s*"([a-z_]+)"\s*,\s*"([a-z_.]+)"\s*,\s*(?:Some\("([a-z_]+)"\)|None)\s*\)'
)
PAIR_RE = re.compile(r'\(\s*"([a-z_.]+)"\s*,\s*"(/api/[^"]+)"\s*\)')
GAP_RE = re.compile(r'\(\s*"([a-z_.]+)"\s*,\s*"([^"]+)"\s*,?\s*\)')
ROUTE_RE = re.compile(r'"(/api/[A-Za-z0-9_/{}\.\-]+)"')
ROUTE_CALL_RE = re.compile(r'\.route\(\s*"(/api/[^"]+)"')
INVENTORY_RE = re.compile(r'path:\s*"(/api/[^"]+)"')
INVENTORY_ROOT = ROOT / "botserver" / "src" / "core" / "bot"
PUBLIC_ROUTES = (
    ROOT / "botserver" / "crates" / "botsecurity-auth" / "src" / "auth_api"
    / "public_routes.rs"
)


def inventory_paths() -> set[str]:
    """Every path advertised by the endpoint inventory (tests excluded)."""
    paths: set[str] = set()
    for file in INVENTORY_ROOT.rglob("*.rs"):
        if "endpoint_inventory" not in file.as_posix() or file.name.endswith("_tests.rs"):
            continue
        paths.update(INVENTORY_RE.findall(file.read_text(encoding="utf-8", errors="ignore")))
    return paths


def block(text: str, marker: str) -> str:
    """The slice from `marker` to its first closing `];`."""
    start = text.index(marker)
    return text[start:].split("];", 1)[0]


def reviewed(path: Path) -> dict[str, str]:
    text = (path / "map.rs").read_text(encoding="utf-8")
    rows = TUPLE_RE.findall(
        block(text, "const REVIEWED: &[(&str, &str, Option<&str>)] = &[")
    )
    return {row[0]: row[1] for row in rows}


def shipped_targets(path: Path) -> dict[str, str]:
    text = (path / "map.rs").read_text(encoding="utf-8")
    rows = PAIR_RE.findall(block(text, "const SHIPPED_TARGETS: &[(&str, &str)] = &["))
    return dict(rows)


def known_gaps(path: Path) -> dict[str, str]:
    text = (path / "map.rs").read_text(encoding="utf-8")
    rows = GAP_RE.findall(block(text, "const KNOWN_GAPS: &[(&str, &str)] = &["))
    return dict(rows)


def botxrm_routes(path: Path) -> set[str]:
    text = (path / "compat" / "capabilities.rs").read_text(encoding="utf-8")
    return set(
        ROUTE_RE.findall(block(text, "pub const SHIPPED_ROUTES: &[&str] = &["))
    )


def source_route_literals() -> set[str]:
    literals: set[str] = set()
    for root in SOURCE_ROOTS:
        for file in root.rglob("*.rs"):
            literals.update(ROUTE_RE.findall(file.read_text(encoding="utf-8", errors="ignore")))
    return literals


def registered_route_calls() -> set[str]:
    """Literal paths passed straight to `.route(...)`, excluding the shim dir."""
    routes: set[str] = set()
    for root in SOURCE_ROOTS:
        for file in root.rglob("*.rs"):
            if "botxrm/src/compat" in file.as_posix():
                continue
            routes.update(
                ROUTE_CALL_RE.findall(file.read_text(encoding="utf-8", errors="ignore"))
            )
    return routes


class CapabilityParityTest(unittest.TestCase):
    def test_every_reviewed_table_has_a_shipped_home_or_a_declared_gap(self) -> None:
        shipped = shipped_targets(XRM)
        gaps = known_gaps(XRM)
        for table, target in reviewed(XRM).items():
            self.assertTrue(
                target in shipped or target in gaps,
                f"{table} maps to {target}, which is neither shipped nor a declared gap",
            )
            self.assertFalse(
                target in shipped and target in gaps,
                f"{target} cannot be shipped and a gap at the same time",
            )

    def test_the_only_declared_gap_is_client_local_notes(self) -> None:
        unshipped = {
            target
            for target in reviewed(XRM).values()
            if target not in shipped_targets(XRM)
        }
        self.assertEqual(unshipped, {"workspace.notes"})
        self.assertEqual(set(known_gaps(XRM)), {"workspace.notes"})

    def test_shipped_targets_name_routes_that_exist(self) -> None:
        literals = source_route_literals()
        for target, route in shipped_targets(XRM).items():
            self.assertTrue(route.startswith("/api/"), f"{target} names {route}")
            self.assertIn(
                route,
                literals,
                f"{target} names {route}, which no botserver source mentions",
            )

    def test_botxrm_capability_table_carries_every_migration_route(self) -> None:
        table = botxrm_routes(BOTXRM)
        for target, route in shipped_targets(XRM).items():
            self.assertIn(
                route,
                table,
                f"botxrm::compat does not list {route} for {target}",
            )

    def test_reviewed_targets_no_longer_name_missing_crates(self) -> None:
        targets = set(reviewed(XRM).values())
        for stale in ("people.contacts", "people.companies", "campaigns.leads"):
            self.assertNotIn(stale, targets)
        self.assertNotIn("sales.price_books", targets)
        self.assertIn("products.price_lists", targets)


class LegacyApiShimTest(unittest.TestCase):
    def test_retired_crm_prefix_is_mounted_as_a_tombstone(self) -> None:
        text = (BOTXRM / "compat" / "mod.rs").read_text(encoding="utf-8")
        self.assertIn('LEGACY_PREFIX: &str = "/api/crm"', text)
        self.assertIn('CANONICAL_PREFIX: &str = "/api/xrm"', text)
        self.assertIn('"/api/crm/*path"', text)
        self.assertIn("StatusCode::GONE", text)
        self.assertIn("configure_legacy_routes", text)

    def test_root_crm_deep_link_redirects_in_both_servers(self) -> None:
        servers = (
            ROOT / "botui" / "src" / "ui_server" / "mod.rs",
            ROOT / "botserver" / "src" / "main_module" / "server" / "run_axum_server.rs",
        )
        for path in servers:
            text = path.read_text(encoding="utf-8")
            self.assertIn('"/crm"', text, f"{path.name} has no root /crm route")
            self.assertIn('"/crm/*', text, f"{path.name} has no /crm child route")
            self.assertIn("legacy_crm_redirect", text)
            self.assertIn("/suite/xrm/xrm.html", text)

    def test_no_live_crm_route_survives_the_rename(self) -> None:
        live = {
            route
            for route in registered_route_calls()
            if route == "/api/crm" or route.startswith("/api/crm/")
        }
        self.assertEqual(live, set(), "the retired /api/crm surface must be a tombstone only")


class InventoryManifestTest(unittest.TestCase):
    """#3329 — the inventory is the LLM's callable-route manifest."""

    def test_no_retired_crm_path_is_advertised(self) -> None:
        retired = sorted(
            path
            for path in inventory_paths()
            if path == "/api/crm" or path.startswith("/api/crm/")
        )
        self.assertEqual(
            retired,
            [],
            "the endpoint inventory must not advertise retired /api/crm paths",
        )

    def test_campaign_list_and_ticket_surfaces_use_their_canonical_paths(self) -> None:
        paths = inventory_paths()
        self.assertIn("/api/xrm/campaigns", paths)
        self.assertIn("/api/xrm/lists", paths)
        # Tickets is its own app, not an XRM child; the retired prefix never
        # carried it after the rename.
        self.assertIn("/api/tickets", paths)
        self.assertNotIn("/api/xrm/tickets", paths)

    def test_retired_and_canonical_xrm_routes_are_not_anonymous(self) -> None:
        text = PUBLIC_ROUTES.read_text(encoding="utf-8")
        self.assertNotIn('"/api/crm', text)
        self.assertNotIn('"/api/xrm', text)
        self.assertIn("platform_public_routes", text)


class AppContractParityTest(unittest.TestCase):
    def setUp(self) -> None:
        self.payload = tomllib.loads(CONTRACTS.read_text(encoding="utf-8"))
        self.apps = self.payload["app"]

    def test_xrm_replaces_crm_in_the_contract(self) -> None:
        self.assertIn("xrm", self.apps)
        self.assertNotIn("crm", self.apps)

    def test_contract_never_documents_the_retired_prefix(self) -> None:
        for app_id, entry in self.apps.items():
            for route in entry.get("routes", []):
                self.assertFalse(
                    route.startswith("/api/crm"),
                    f"{app_id} still documents {route}",
                )

    def test_campaign_and_list_contracts_use_the_canonical_xrm_paths(self) -> None:
        self.assertIn("/api/xrm/campaigns", self.apps["campaigns"]["routes"])
        self.assertIn("/api/xrm/lists", self.apps["lists"]["routes"])


if __name__ == "__main__":
    unittest.main()
