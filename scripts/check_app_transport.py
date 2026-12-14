#!/usr/bin/env python3
"""#2337/#3669 — every registry app has a recorded transport.

The machine-readable contract lives in botui/ui/suite/js/app-transport.js:
25 audited classifications plus an explicit `unauditedIds` list with a reason
for each registry surface audit never covered. The active app list comes from
botserver/.product. A new app without either entry fails the gate.
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PRODUCT = ROOT / "botserver/.product"
TRANSPORT = ROOT / "botui/ui/suite/js/app-transport.js"
REGISTRY = ROOT / "botui/ui/suite/js/window-manager/01_registry.js"
ALLOWED = {"htmx-first", "hybrid", "stateful-exception"}
EXPECTED_COUNTS = {"stateful-exception": 14, "hybrid": 5, "htmx-first": 6}
ENTRY = re.compile(r'"([a-z0-9-]+)"\s*:\s*"(htmx-first|hybrid|stateful-exception)"')
UNKNOWN_BLOCK = re.compile(r"var unauditedIds = \[([\s\S]*?)\];")
UNKNOWN_ID = re.compile(r'"([a-z0-9-]+)"')
REGISTRY_ENTRY = re.compile(r'\{ id: "([^"]+)"')


def load() -> tuple[set[str], set[str], dict[str, str], dict[str, str]]:
    apps: set[str] = set()
    for line in PRODUCT.read_text().splitlines():
        line = line.strip()
        if line.startswith("apps="):
            apps = {a.strip() for a in line.split("=", 1)[1].split(",") if a.strip()}
    source = TRANSPORT.read_text()
    registry = dict(ENTRY.findall(source))
    block = UNKNOWN_BLOCK.search(source)
    unknown = dict.fromkeys(UNKNOWN_ID.findall(block.group(1)) if block else [], "")
    reg_source = REGISTRY.read_text()
    start = reg_source.find("const APPS_REGISTRY = [")
    end = reg_source.find("];", start)
    registry_ids = set(REGISTRY_ENTRY.findall(reg_source[start:end])) if start >= 0 else set()
    return apps, registry_ids, registry, unknown


def check() -> int:
    apps, registry_ids, registry, unknown = load()
    classified = set(registry)
    unclassified = registry_ids - classified - set(unknown)
    orphan_unknown = set(unknown) - registry_ids
    conflicting = classified & set(unknown)
    missing_active = apps - classified - set(unknown)
    counts = {k: sum(v == k for v in registry.values()) for k in sorted(ALLOWED)}
    problems = []
    if len(registry) != 25:
        problems.append(f"classifications={len(registry)} (expected 25)")
    if counts != EXPECTED_COUNTS:
        problems.append(f"counts={counts} (expected {EXPECTED_COUNTS})")
    if unclassified:
        problems.append(f"registry apps without a transport={sorted(unclassified)}")
    if orphan_unknown:
        problems.append(f"unknown ids outside the registry={sorted(orphan_unknown)}")
    if conflicting:
        problems.append(f"classified and unknown={sorted(conflicting)}")
    if missing_active:
        problems.append(f"active apps without a transport={sorted(missing_active)}")
    if problems:
        print("app transport: FAIL (" + "; ".join(problems) + ")")
        return 1
    active_unknown = sorted(apps & set(unknown))
    print(
        f"app transport: OK ({len(registry)} classified, {len(unknown)} explicit unknown, "
        f"{len(registry_ids)} registry apps, active unknown={active_unknown})"
    )
    return 0


def self_test() -> int:
    apps, registry_ids, registry, unknown = load()
    assert apps and registry_ids and registry, "empty product, registry or transport"
    assert len(registry) == 25, f"expected 25 classifications, found {len(registry)}"
    assert all(v in ALLOWED for v in registry.values()), "invalid classification"
    counts = {k: sum(v == k for v in registry.values()) for k in ALLOWED}
    assert counts == EXPECTED_COUNTS, f"unexpected split: {counts}"
    assert not (set(registry) & set(unknown)), "an app is both classified and unknown"
    assert not (registry_ids - set(registry) - set(unknown)), "registry app has no transport entry"
    assert not (set(unknown) - registry_ids), "unknown entry outside the registry"
    assert not (apps - set(registry) - set(unknown)), "active app has no transport entry"
    print(
        f"app transport self-test: ok ({len(registry)} classified, {len(unknown)} explicit "
        f"unknown, {len(apps)} active apps)"
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    return self_test() if args.self_test else check()


if __name__ == "__main__":
    sys.exit(main())
