#!/usr/bin/env python3
"""Validate the declarative 2027 app-surface contract (#3697).

This is a source-only guard. It checks that a proposal names a real registry
app, a primary state, a compact action and an explicit evidence state. It never
turns `unverified` into a pass and never claims browser or authorization UAT.
"""

from __future__ import annotations

import argparse
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT = ROOT / "issues" / "app-contracts" / "2027-surface-matrix.toml"
REGISTRY = ROOT / "botui" / "ui" / "suite" / "js" / "window-manager" / "01_registry.js"
EVIDENCE = {"unverified", "offline", "browser", "staging"}
REQUIRED = {"app", "proposal", "primary_state", "compact_action", "evidence"}


def validate(path: Path = DEFAULT) -> list[str]:
    errors: list[str] = []
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
        registry = REGISTRY.read_text(encoding="utf-8")
    except (OSError, tomllib.TOMLDecodeError) as error:
        return [f"cannot load contract: {error}"]
    if data.get("version") != 1 or data.get("issue") != 3697:
        errors.append("contract must declare version=1 and issue=3697")
    surfaces = data.get("surface")
    if not isinstance(surfaces, dict) or not surfaces:
        return errors + ["surface must contain at least one app"]
    apps: set[str] = set()
    for name, row in surfaces.items():
        if not isinstance(row, dict):
            errors.append(f"surface.{name} must be a table")
            continue
        missing = REQUIRED.difference(row)
        if missing:
            errors.append(f"surface.{name} missing {', '.join(sorted(missing))}")
        app = row.get("app")
        if not isinstance(app, str) or not app:
            errors.append(f"surface.{name}.app must be non-empty")
        elif app in apps:
            errors.append(f"duplicate app {app}")
        else:
            apps.add(app)
            if f'id: "{app}"' not in registry:
                errors.append(f"surface.{name} names no window-manager app: {app}")
        if not isinstance(row.get("proposal"), int) or row["proposal"] < 1:
            errors.append(f"surface.{name}.proposal must be a positive issue number")
        for field in ("primary_state", "compact_action"):
            if not isinstance(row.get(field), str) or len(row[field].strip()) < 12:
                errors.append(f"surface.{name}.{field} must describe an observable state")
        if row.get("evidence") not in EVIDENCE:
            errors.append(f"surface.{name}.evidence must be one of {sorted(EVIDENCE)}")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--contract", type=Path, default=DEFAULT)
    args = parser.parse_args()
    errors = validate(args.contract)
    if errors:
        for error in errors:
            print(f"FAIL {error}")
        return 1
    print("PASS declarative app-surface contract is structurally valid; browser evidence remains explicit")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
