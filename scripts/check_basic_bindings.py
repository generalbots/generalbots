#!/usr/bin/env python3
"""Guard: every advertised BASIC spelling has a real parser/dispatch binding.

Run from the repository root:

    python3 scripts/check_basic_bindings.py            # exit 1 on drift
    python3 scripts/check_basic_bindings.py --report   # status table only
    python3 scripts/check_basic_bindings.py --self-test

The check owns three questions the generated pages cannot answer:

* is the exact spelling registered (not merely a prefix of a longer form)?
* does its fixture match the registration arity?
* is the generated Rust catalog and adapter fixture file current?

It fails on an injected missing binding, an incorrect argument count and a
prefix-only match, so a future edit cannot weaken the guard silently.
Standard library only, no network, no clock.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from basic_parse import KEYWORDS_MOD, REPO, build_inventory, read  # noqa: E402
from basic_bindings import (  # noqa: E402
    RUST_BINDINGS, RUST_FIXTURES, build_bindings, check_self_test, failing,
    normalize,
)
from basic_bindings_render import (  # noqa: E402
    binding_rows, rust_bindings, rust_fixtures,
)

REFERENCE = REPO / "botserver" / "src" / "basic" / "keywords" / "keyword_reference.rs"
DUPLICATE = re.compile(r'"([^"]+)"\.to_string\(\)')


def advertised_duplicates() -> list[str]:
    """Rows repeated inside `get_all_keywords()` (its return value is deduped)."""
    text = read(KEYWORDS_MOD)
    start = text.find("fn get_all_keywords()")
    end = text.find("\n}", start)
    if start < 0 or end < 0:
        return []
    seen: dict[str, int] = {}
    for name in DUPLICATE.findall(text[start:end]):
        key = normalize(name)
        seen[key] = seen.get(key, 0) + 1
    return sorted(name for name, count in seen.items() if count > 1)


def signature_duplicates() -> list[str]:
    """A form is taught twice (e.g. once as a signature and once as a directive)."""
    text = read(REFERENCE)
    seen: dict[str, int] = {}
    for block in ("const SIGNATURES", "const DIRECTIVES"):
        start = text.find(block)
        end = text.find("];", start)
        if start < 0 or end < 0:
            continue
        for name in __import__("re").findall(r'^\(\s*"([^"]+)"\s*,', text[start:end], __import__("re").M):
            key = normalize(name)
            seen[key] = seen.get(key, 0) + 1
    return sorted(name for name, count in seen.items() if count > 1)


def main() -> int:
    report = "--report" in sys.argv[1:]
    self_test = "--self-test" in sys.argv[1:]
    inv = build_inventory()
    bindings = build_bindings(inv)
    problems: list[str] = []

    for profile in ("default", "chat-drive", "gblite", "desktop-local"):
        for row in bindings["rows"]:
            verdict = row["profiles"][profile]
            if failing(row, profile):
                problems.append(
                    f'[{profile}] {row["name"]}: {verdict["status"]}'
                    + (f' — {verdict["reason"]}' if verdict["reason"] else "")
                )

    problems.extend(f"duplicate catalog row: {name}" for name in advertised_duplicates())
    problems.extend(f"duplicate taught form: {name}" for name in signature_duplicates())
    problems.extend(check_self_test(bindings))

    expected_rust = rust_bindings(bindings)
    expected_json = rust_fixtures(bindings)
    if not RUST_BINDINGS.is_file() or read(RUST_BINDINGS) != expected_rust:
        problems.append(f"stale: {RUST_BINDINGS.relative_to(REPO).as_posix()}")
    if not RUST_FIXTURES.is_file() or read(RUST_FIXTURES) != expected_json:
        problems.append(f"stale: {RUST_FIXTURES.relative_to(REPO).as_posix()}")

    if report or self_test:
        print("\n".join(binding_rows(bindings)))
        print()

    if not problems:
        verified = sum(1 for row in bindings["rows"]
                       if row["profiles"]["default"]["status"] == "verified")
        print(f"OK: {verified}/{len(bindings['rows'])} advertised spellings verified; "
              f"{len(bindings['rows']) - verified} compile-time/disabled by design.")
        return 0

    for problem in problems:
        print(problem)
    print(f"\n{len(problems)} BASIC binding problem(s).")
    return 1


if __name__ == "__main__":
    sys.exit(main())
