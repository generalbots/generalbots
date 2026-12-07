#!/usr/bin/env python3
"""Refuse a router that is merged twice (axum panics at boot).

axum's `Router::merge` panics with

    Overlapping method route. Handler for `GET /x` already exists

and the panic happens while the router is *built*, i.e. on the first boot of a
release. On 2026-12-07 that took production down for four minutes: #3096 merged
`translation::router()` in `feature_merge_office/api_surfaces.rs` and added a
second merge in `routes/api_setup.rs`, so the binary compiled, was deployed and
then exited with status 101 before it ever listened.

This check reads the Rust sources and fails when the same `<module>::router()`
is merged from more than one place — the cheap half of the problem. The other
half (two different modules registering the same path) is caught by the route
inventory guard, which already compares the generated table with the code.

Usage: python3 scripts/check_router_merges.py [--self-test]
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "botserver" / "src"

# `.merge(crate::main_module::translation::router())`, `.merge(run::router())`,
# `.merge(crate::main_module::routes::goal_runs::router())` — the last segment
# pair is what identifies the router.
MERGE = re.compile(r"\.merge\(\s*(?:crate::)?(?:main_module::)?([A-Za-z0-9_:]+?)::router\(\)\s*\)")


def merges(text: str) -> list[str]:
    return [m.group(1) for m in MERGE.finditer(text)]


def scan(files: list[Path]) -> dict[str, list[str]]:
    found: dict[str, list[str]] = {}
    for path in files:
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for name in merges(text):
            found.setdefault(name, []).append(str(path.relative_to(ROOT)))
    return found


def violations(found: dict[str, list[str]]) -> list[str]:
    out = []
    for name, places in sorted(found.items()):
        if len(places) > 1:
            out.append(f"{name}::router() is merged {len(places)} times: " + ", ".join(sorted(places)))
    return out


def self_test() -> int:
    cases = 0
    bad = merges(
        "let a = a.merge(crate::main_module::translation::router());\n"
        "let b = b.merge(crate::main_module::translation::router());\n"
    )
    assert violations({k: ["x", "y"] for k in bad}), "two merges of one router must be refused"
    cases += 1
    good = merges("let a = a.merge(crate::main_module::translation::router());\n")
    assert not violations({k: ["x"] for k in good}), "a single merge must pass"
    cases += 1
    # A merge written on two lines still counts.
    wrapped = merges("api_router = api_router\n    .merge(crate::main_module::migration::router());\n")
    assert wrapped == ["migration"], f"wrapped merge not recognised: {wrapped}"
    cases += 1
    print(f"self-test: {cases}/{cases} cases behaved as expected")
    return 0


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    files = sorted(SRC.rglob("*.rs"))
    found = scan(files)
    problems = violations(found)
    if problems:
        print("router merges: FAIL")
        for line in problems:
            print(f"  {line}")
        print("\nA router may be merged exactly once; a second merge panics at boot\n"
              "with 'Overlapping method route' (axum routing/path_router.rs).")
        return 1
    print(f"router merges: OK — {len(found)} router(s), each merged once in {len(files)} file(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
