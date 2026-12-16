#!/usr/bin/env python3
"""Deterministic guard: every advertised BASIC form has a handler.

`get_all_keywords()` is the closed set the model is told it may emit, and
`SIGNATURES` in `botserver/src/basic/keywords/keyword_reference.rs` teaches the
exact call form. A name or form in either place that no registration, rewrite,
directive or engine builtin reaches is a trap: the generated `.bas` cannot
compile and the failure is only found at runtime.

This check is deliberately independent from the prose pages. It reads the same
inventory the generator uses (`scripts/basic_parse.py`) and adds the questions
the page generator does not ask:

* an advertised name with no handler (`documented_only`),
* a name that is both advertised and declared unavailable,
* a name declared unavailable that is actually registered (`reactivated`),
* a `.bas` template that still uses an unavailable or phantom verb,
* a `SIGNATURES` entry whose keyword is not advertised or registered.

Usage:
    python3 scripts/check_basic_surface.py      # exit 1 on a drift
    python3 scripts/check_basic_surface.py -v   # also print the counts

Standard library only, no network, no clock.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "scripts"))

from basic_parse import build_inventory  # noqa: E402  (path set above)
import basic_sms  # noqa: E402  (path set above)

REFERENCE = REPO / "botserver" / "src" / "basic" / "keywords" / "keyword_reference.rs"
TEMPLATES = REPO / "bottemplates"

# Verbs that were removed from the catalog and replaced by a registered form.
# A template must not keep using the old spelling.
PHANTOM_STATEMENTS = {
    "ADD TOOL": "USE TOOL",
    "SMS": "SEND SMS",
    "GET HTTP": "POST/PUT/PATCH `url`, data or DELETE HTTP",
    "POST HTTP": "POST `url`, data",
    "PUT HTTP": "PUT `url`, data",
}

# The forms the five reconciled issues depend on. A future edit that drops one
# from either the catalog or the runtime must fail this guard, not the user.
# Registrations whose registration function has an empty body are source
# artefacts, not callable runtime forms. CREATE SITE's implementation is only
# reachable through the `llm`/vibe bridge (which no BASIC registration calls),
# so the catalog correctly marks it unavailable. Remove this entry when the
# runtime registration is wired.
UNWIRED_REGISTRATIONS = {"CREATE SITE"}

REQUIRED_FORMS = {
    "USE TOOL": "keyword",
    "SEND SMS": "keyword",
    "SAVE FROM UNSTRUCTURED": "keyword",
    "POST": "keyword",
    "PUT": "keyword",
}


def normalize(value: str) -> str:
    return " ".join(value.replace("_", " ").upper().split())


def handler_names(inv: dict) -> set[str]:
    names: set[str] = set()

    def add(value: str) -> None:
        names.add(normalize(value))

    for entry in inv["keywords"]:
        add(entry["name"])
        add(entry["signature"].split("$")[0].strip())
    for entry in inv["functions"]:
        add(entry["name"])
        for alias in entry["aliases"]:
            add(alias)
    for entry in inv["aliases"]:
        add(entry["name"])
        add(entry["function"])
    for entry in inv["directives"]:
        add(entry["name"])
    for builtin in inv["builtins"]:
        add(builtin)
    return names


def signature_entries() -> list[tuple[str, str]]:
    """`(keyword, form)` pairs from the `SIGNATURES` constant."""
    text = REFERENCE.read_text(encoding="utf-8", errors="replace")
    start = text.find("const SIGNATURES")
    end = text.find("];", start)
    if start < 0 or end < 0:
        return []
    entries: list[tuple[str, str]] = []
    tuple_line = re.compile(r'^\(\s*"([^"]+)"\s*,\s*(.*?)\s*\),?$')
    for raw in text[start:end].splitlines():
        match = tuple_line.match(raw.strip())
        if not match:
            continue
        form = match.group(2).strip()
        if form.startswith('r#"') and form.endswith('"#'):
            form = form[3:-2]
        elif form.startswith('r"') and form.endswith('"'):
            form = form[2:-1]
        elif form.startswith('"') and form.endswith('"'):
            form = form[1:-1]
        entries.append((match.group(1), form))
    return entries


def template_offenders() -> list[tuple[str, int, str, str]]:
    """`(path, line, statement, replacement)` for removed spellings."""
    found: list[tuple[str, int, str, str]] = []
    for path in sorted(TEMPLATES.rglob("*.bas")):
        for number, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            code = line.strip()
            if not code or code.startswith("'") or code.startswith("//"):
                continue
            upper = code.upper()
            for phantom, replacement in PHANTOM_STATEMENTS.items():
                if re.match(rf"^{re.escape(phantom)}\b", upper):
                    found.append((path.relative_to(REPO).as_posix(), number, phantom, replacement))
    return found


def main() -> int:
    verbose = "-v" in sys.argv[1:]
    inv = build_inventory()
    handlers = handler_names(inv)
    advertised = {normalize(name) for name in inv["advertised"]}
    unavailable = {
        normalize(entry["name"]): entry.get("alternative", "")
        for entry in inv.get("unavailable", [])
    }
    problems: list[str] = []

    for name in inv["documented_only"]:
        used = inv["template_usage"].get(name, 0)
        suffix = f" (used by {used} .bas template(s))" if used else ""
        problems.append(f"advertised but not registered: {name}{suffix}")
        if used:
            problems.append(f"  -> templates must use a registered form for '{name}'")

    for name in inv.get("advertised_unavailable", []):
        problems.append(f"advertised and declared unavailable at once: {name}")

    for name in inv.get("reactivated", []):
        if normalize(name) in UNWIRED_REGISTRATIONS:
            continue
        problems.append(
            f"registered but declared unavailable: {name} "
            "(move it back to get_all_keywords)"
        )

    for entry in inv.get("unavailable", []):
        used = inv["template_usage"].get(entry["name"], 0)
        if used:
            problems.append(
                f"{used} .bas template(s) use unavailable '{entry['name']}'"
                f" -> {entry.get('alternative') or 'no replacement'}"
            )

    for name in REQUIRED_FORMS:
        if normalize(name) not in advertised:
            problems.append(f"required form missing from the catalog: {name}")
        if normalize(name) not in handlers:
            problems.append(f"required form has no handler: {name}")

    for name, form in signature_entries():
        normalized = normalize(name)
        if normalized in unavailable:
            problems.append(f"signature teaches unavailable '{name}': {form}")
        elif normalized not in advertised and normalized not in handlers:
            problems.append(f"signature names a keyword the catalog does not reach: {name}")

    for path, number, phantom, replacement in template_offenders():
        problems.append(f"{path}:{number}: '{phantom}' has no handler; use {replacement}")

    # SMS has three separate facts (bare spelling, rewrite, message arguments);
    # keep them in one small module so this guard stays readable (#3561).
    problems.extend(basic_sms.audit(inv))

    if verbose:
        print(
            f"advertised: {len(advertised)} · handlers: {len(handlers)} · "
            f"unavailable: {len(unavailable)} · signatures: {len(signature_entries())}"
        )

    if not problems:
        print("OK: every advertised BASIC form has a handler.")
        return 0

    for problem in problems:
        print(problem)
    print(f"\n{len(problems)} BASIC surface problem(s).")
    return 1


if __name__ == "__main__":
    sys.exit(main())
