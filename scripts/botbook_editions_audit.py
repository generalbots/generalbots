#!/usr/bin/env python3
"""Audit the redistribution of the legacy BotBook chapters into the four editions (#3275).

``botbook/editions/absorbed.json`` is the ledger: every published narrative
chapter of the legacy book (``botbook/src``) belongs to exactly one owner page in
exactly one edition, or is explicitly scoped to the book cover. This script
checks that claim against the tree instead of trusting it:

* every published narrative chapter is assigned — exactly once;
* a chapter is never listed under two owner pages, nor under an edition and the
  book cover at the same time;
* every owner names an existing edition and a page in that edition's ``toc.json``;
* no ledger row points at a page that is no longer published (stale row), and no
  row claims a generated or BASIC-keyword Reference page as narrative.

The 196 generated pages (``*/generated/``, ``12-ecosystem-reference/schema/``)
and the 110 BASIC keyword usage pages (``04-basic-scripting/keyword*.md``) are
Reference material, not narrative, and are not part of the ledger.

Usage
-----
    python3 scripts/botbook_editions_audit.py           # report (exit 0)
    python3 scripts/botbook_editions_audit.py --check   # exit 1 on a violation
    python3 scripts/botbook_editions_audit.py --quiet   # exit code only
    python3 scripts/botbook_editions_audit.py --self-test # exercise registry guards
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
from pathlib import Path

from build_botbook_editions_i18n import (
    load as load_edition,
    stage_locale,
    validate_edition_registry,
    validate_summary_links,
)

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "botbook" / "src"
EDITIONS = ROOT / "botbook" / "editions"
LEDGER = EDITIONS / "absorbed.json"
SUMMARY = SRC / "SUMMARY.md"

REFERENCE_PREFIXES = (
    "08-rest-api-tools/generated/",
    "04-basic-scripting/generated/",
    "04-basic-scripting/keyword",
    "12-ecosystem-reference/schema/",
)
EDITION_IDS = ("lite", "standard", "ops", "dev")
CANONICAL_LEDGER_EDITIONS = ["lite", "standard", "ops", "dev"]
LINK_RE = re.compile(r"\]\(\./?([^)#\s]+?\.md)(?:#[^)]*)?\)")


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def published_chapters() -> tuple[list[str], list[str]]:
    """(published markdown paths, the reference-only subset) in SUMMARY order."""
    order: list[str] = []
    seen: set[str] = set()
    for line in read(SUMMARY).splitlines():
        for match in LINK_RE.finditer(line):
            rel = match.group(1)
            if rel not in seen:
                seen.add(rel)
                order.append(rel)
    reference_only = [rel for rel in order if rel.startswith(REFERENCE_PREFIXES)]
    return order, reference_only


def edition_pages() -> dict[str, dict[str, str]]:
    """edition -> slug -> English title, straight from each toc.json."""
    pages: dict[str, dict[str, str]] = {}
    for edition in EDITION_IDS:
        data = json.loads(read(EDITIONS / edition / "toc.json"))
        pages[edition] = {
            page["slug"]: page["titles"]["en"]
            for part in data["parts"]
            for page in part["pages"]
        }
    return pages


def audit(check: bool, quiet: bool, ledger_path: Path = LEDGER) -> int:
    if not ledger_path.is_file():
        print(f"editions_audit: {ledger_path.relative_to(ROOT)} is missing", file=sys.stderr)
        return 1
    ledger = json.loads(read(ledger_path))
    declared_editions = ledger.get("editions")
    if declared_editions != CANONICAL_LEDGER_EDITIONS:
        actual = declared_editions if isinstance(declared_editions, list) else repr(declared_editions)
        message = (
            "editions_audit: FAIL — absorbed.json editions must be exactly "
            f"{CANONICAL_LEDGER_EDITIONS}, got {actual}"
        )
        if not quiet:
            print(message)
        return 1
    owners: dict[str, list[str]] = ledger.get("owners", {})
    book_scope: dict[str, str] = ledger.get("book_scope", {})
    pages = edition_pages()

    order, reference_only = published_chapters()
    narrative = [rel for rel in order if rel not in reference_only]
    narrative_set = set(narrative)
    problems: list[str] = []

    owner_of: dict[str, str] = {}
    counts: dict[str, int] = {edition: 0 for edition in EDITION_IDS}
    for key, rels in sorted(owners.items()):
        edition, _, page = key.partition("/")
        if edition not in pages:
            problems.append(f"BAD_EDITION {key}: {edition!r} is not one of {list(EDITION_IDS)}")
            continue
        if page not in pages[edition]:
            problems.append(f"BAD_TARGET {key}: {edition} has no page {page!r}")
            continue
        counts[edition] += len(rels)
        for rel in rels:
            if rel in owner_of:
                problems.append(
                    f"DUPLICATE {rel}: listed under {owner_of[rel]} and {key}"
                )
                continue
            if rel in book_scope:
                problems.append(
                    f"DUPLICATE {rel}: listed under {key} and as book-scope"
                )
                continue
            if rel not in narrative_set:
                why = ("reference page" if rel in reference_only
                       else "not published in SUMMARY.md")
                problems.append(f"STALE {key}: {rel} is {why}")
                continue
            owner_of[rel] = key

    for rel in narrative:
        if rel not in owner_of and rel not in book_scope:
            problems.append(f"UNASSIGNED {rel}: published chapter with no owner")
    for rel in sorted(book_scope):
        if rel not in narrative_set:
            problems.append(f"STALE book_scope: {rel} is not a published narrative chapter")

    if quiet:
        return 1 if problems else 0

    print(
        f"editions_audit: {len(narrative)} narrative chapters "
        f"({len(order)} published, {len(reference_only)} reference-only), "
        f"{len(owner_of)} assigned, {len(book_scope)} book-scope, "
        f"{len(owners)} owner pages"
    )
    for edition in EDITION_IDS:
        print(f"  {edition:9s} {counts[edition]:4d} chapters -> {len(pages[edition])} edition pages")
    for problem in problems:
        print(problem)
    if problems:
        print(f"editions_audit: FAIL ({len(problems)} problem(s))")
        return 1 if check else 0
    print("editions_audit: OK — every narrative chapter has exactly one owner")
    return 0


def self_test() -> int:
    """Verify the ledger registry guard without changing repository files."""
    with tempfile.TemporaryDirectory(prefix="botbook-editions-audit-test-") as tmp:
        path = Path(tmp) / "absorbed.json"
        data = json.loads(read(LEDGER))
        failures: list[str] = []
        for label, value in (("missing", ["dev"]), ("stale", [*EDITION_IDS, "future"])):
            mutated = dict(data)
            mutated["editions"] = value
            path.write_text(json.dumps(mutated), encoding="utf-8")
            if audit(check=True, quiet=True, ledger_path=path) == 0:
                failures.append(label)
        path.write_text(json.dumps(data), encoding="utf-8")
        if audit(check=True, quiet=True, ledger_path=path) != 0:
            failures.append("valid")
    if failures:
        print(f"self-test FAIL: {', '.join(failures)}")
        return 1
    print("self-test: registry guard rejects missing/stale editions and accepts the canonical set")
    return 0


def preflight_build_inputs(quiet: bool) -> int:
    """Stage every edition/locale and validate links without invoking mdBook.

    This exercises the same input assembly used by the real builder, including
    generated placeholder pages, while remaining usable on machines that do
    not have the optional ``mdbook`` binary installed.
    """
    problems: list[str] = [f"registry: {problem}" for problem in validate_edition_registry()]
    combinations = 0
    for edition in sorted(EDITIONS.iterdir()):
        toc = edition / "toc.json"
        if not toc.is_file():
            continue
        data = load_edition(toc)
        for entry in data["locales"]:
            locale = entry["code"]
            combinations += 1
            with tempfile.TemporaryDirectory(prefix=f"botbook-preflight-{data['book']}-{locale}-") as tmp:
                stage = Path(tmp)
                try:
                    stage_locale(data, edition, locale, stage)
                    missing = validate_summary_links(stage)
                except (KeyError, OSError, json.JSONDecodeError) as exc:
                    problems.append(f"{data['book']}/{locale}: {type(exc).__name__}: {exc}")
                    continue
                if missing:
                    problems.append(
                        f"{data['book']}/{locale}: missing staged links: {', '.join(missing[:5])}"
                    )
    if not quiet:
        print(f"editions_audit: preflighted {combinations} edition/locale inputs")
        for problem in problems:
            print(problem)
        print("editions_audit: PREFLIGHT FAIL" if problems else "editions_audit: PREFLIGHT OK")
    return 1 if problems else 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--check", action="store_true", help="exit 1 on a violation")
    parser.add_argument("--quiet", action="store_true", help="exit code only")
    parser.add_argument("--self-test", action="store_true", help="exercise registry guards")
    parser.add_argument(
        "--preflight",
        action="store_true",
        help="stage all edition/locales and validate SUMMARY links without mdBook",
    )
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.preflight:
        return preflight_build_inputs(args.quiet)
    return audit(args.check, args.quiet)


if __name__ == "__main__":
    sys.exit(main())
