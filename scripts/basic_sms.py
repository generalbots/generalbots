#!/usr/bin/env python3
"""SMS surface guard (issue #3561).

The catalog, the model signature and the compiler rewrite must agree on three
different things:

* a bare ``SMS`` statement, which has no registration or rewrite and is listed
  as unavailable;
* ``SEND SMS`` / ``SEND_SMS``, which the compiler rewrites to ``send_sms(...)``;
* the positional message arguments ``phone, message[, provider][, priority]``.

Comments and string literals are masked before scanning, so ``TALK "SMS"`` and
``' SEND SMS ...`` are mentions, not dispatch. Standard library only.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path
from typing import Iterable

import basic_statements as bs
from basic_parse import REPO, build_inventory

BARE = "SMS"
SEND = "SEND SMS"
SEND_UNDERSCORE = "SEND_SMS"
MIN_ARGS = 2
MAX_ARGS = 4
ARGS = ("phone", "message", "provider", "priority")
ALTERNATIVE = "SEND SMS phone, message"
REFERENCE = REPO / "botserver" / "src" / "basic" / "keywords" / "keyword_reference.rs"
TEMPLATES = REPO / "bottemplates"
BASIC_DOCS = REPO / "botbook" / "src" / "04-basic-scripting"

_SEND_RE = re.compile(r"(?<![A-Za-z0-9_])SEND[_\s]+SMS(?![A-Za-z0-9_])", re.I)
_SMS_RE = re.compile(r"(?<![A-Za-z0-9_])SMS(?![A-Za-z0-9_])", re.I)
_FENCE = re.compile(r"^\s*```\s*([A-Za-z0-9_-]*)\s*$")


def normalize(value: str) -> str:
    return " ".join(value.replace("_", " ").upper().split())


def _starts_with(statement: str, name: str) -> bool:
    if not statement.upper().startswith(name):
        return False
    rest = statement[len(name):]
    return not rest or not (rest[0].isascii() and (rest[0].isalnum() or rest[0] == "_"))


def send_arity(text: str) -> int:
    """Argument count after a SEND SMS keyword, using the original literals.

    Commas inside a quoted message stay inside the argument, and an empty slot
    (``SEND SMS phone,``) is not counted, matching ``parse_parameters`` in
    ``convert_multiword_keywords.rs``.
    """
    stripped = text.strip().rstrip(";").rstrip()
    if not stripped:
        return 0
    args, current, depth = [], [], 0
    in_quote, quote = False, ""
    for char in stripped:
        if in_quote:
            current.append(char)
            if char == quote:
                in_quote = False
        elif char in "\"'":
            in_quote, quote = True, char
            current.append(char)
        elif char in "([{":
            depth += 1
            current.append(char)
        elif char in ")]}":
            depth = max(0, depth - 1)
            current.append(char)
        elif char == "," and depth == 0:
            if "".join(current).strip():
                args.append("".join(current).strip())
            current = []
        else:
            current.append(char)
    if "".join(current).strip():
        args.append("".join(current).strip())
    return len(args)


def _code_end(line: str) -> int:
    """Character offset where a comment starts, outside quoted text."""
    in_quote, quote = False, ""
    for index, char in enumerate(line):
        if in_quote:
            if char == quote:
                in_quote = False
        elif char in "\"'":
            in_quote, quote = True, char
        elif char == "/" and line[index:index + 2] == "//":
            return index
    return len(line)


def _statement_pairs(line: str) -> list[tuple[str, str]]:
    """Executable statements as ``(masked, original)`` suffixes with equal length."""
    code = bs._masked(line)
    starts: list[int] = []
    first = bs._first_non_space(code)
    if first is not None:
        starts.append(first)
    upper = code.upper()
    for token in ("THEN", "ELSE"):
        for match in re.finditer(re.escape(token), upper):
            if not bs._word_boundary(upper, match.start(), len(token)):
                continue
            start = bs._first_non_space(code[match.start() + len(token):])
            if start is not None:
                starts.append(match.start() + len(token) + start)
    end = _code_end(line)
    return [
        (code[start:], line[start:max(start, end)])
        for start in sorted(set(starts))
    ]


def inspect(source: str) -> dict[str, list[tuple]]:
    """Classify SMS mentions in executable statements, comments and literals.

    * ``bare`` — a statement starts with ``SMS``; no handler exists.
    * ``send`` — a statement contains ``SEND SMS``/``SEND_SMS`` (anywhere, so
      ``result = SEND SMS ...`` is included).
    * ``ignored`` — a comment, a string literal or an identifier such as the
      ``sms`` record in ``WITH sms``.
    """
    found: dict[str, list[tuple]] = {"bare": [], "send": [], "ignored": []}
    for number, line in enumerate(source.splitlines(), 1):
        if bs._comment_line(line):
            if _SMS_RE.search(line):
                found["ignored"].append((number, "comment", line.strip()))
            continue
        statements = _statement_pairs(line)
        if not statements:
            if _SMS_RE.search(line):
                found["ignored"].append((number, "literal", line.strip()))
            continue
        matched = False
        for masked_statement, original_statement in statements:
            if _starts_with(masked_statement, BARE):
                found["bare"].append((number, original_statement.strip()))
                matched = True
            for match in _SEND_RE.finditer(masked_statement):
                keyword = normalize(match.group(0))
                arity = send_arity(original_statement[match.end():])
                found["send"].append(
                    (number, keyword, arity, original_statement.strip())
                )
                matched = True
        if not matched and _SMS_RE.search(line):
            found["ignored"].append((number, "identifier", line.strip()))
    return found


def _registered_arities(repo: Path, sources: Iterable[str]) -> list[int]:
    pattern = re.compile(r'register_fn\(\s*"send_sms"\s*,\s*move\s*\|([^|]*)\|')
    arities: set[int] = set()
    for source in sources:
        path = repo / source
        if not path.is_file():
            continue
        for match in pattern.finditer(path.read_text(encoding="utf-8", errors="replace")):
            params = [part for part in match.group(1).split(",") if part.strip()]
            arities.add(len(params))
    return sorted(arities)


def _fenced_basic(source: str) -> Iterable[tuple[int, str]]:
    """Lines inside ```basic (or unlabelled) fences, with their 1-based number."""
    inside, language = False, ""
    for number, line in enumerate(source.splitlines(), 1):
        fence = _FENCE.match(line)
        if fence:
            if inside:
                inside, language = False, ""
            else:
                inside, language = True, fence.group(1).lower()
            continue
        if inside and language in ("", "basic"):
            yield number, line


def _scan(source: str, label: str, problems: list[str]) -> None:
    for number, line in enumerate(source.splitlines(), 1):
        result = inspect(line)
        for _, statement in result["bare"]:
            problems.append(f"{label}:{number}: bare SMS has no handler: {statement}")
        for _, _, arity, statement in result["send"]:
            if arity < MIN_ARGS or arity > MAX_ARGS:
                problems.append(
                    f"{label}:{number}: SEND SMS arity {arity} is not "
                    f"{MIN_ARGS}..{MAX_ARGS}: {statement}"
                )


def _reference_problems(repo: Path) -> list[str]:
    problems: list[str] = []
    path = repo / REFERENCE.relative_to(REPO)
    if not path.is_file():
        return [f"missing model reference: {REFERENCE.relative_to(REPO)}"]
    text = path.read_text(encoding="utf-8", errors="replace")
    match = re.search(r'\(\s*"SEND SMS"\s*,\s*r#"(.*?)"#\s*\)', text, re.S)
    if not match:
        problems.append("model reference has no SEND SMS signature")
    else:
        form = match.group(1)
        if re.search(r"\b(TO|MESSAGE)\b", form):
            problems.append(f"SEND SMS signature uses TO/MESSAGE: {form}")
        if '"text"' not in form:
            problems.append(f"SEND SMS signature lost the message argument: {form}")
    if re.search(r"^- SMS(?:[\s\"(]|$)", text, re.M):
        problems.append("model reference advertises bare SMS as a signature")
    return problems


def _usage_problems(repo: Path) -> list[str]:
    problems: list[str] = []
    for path in sorted((repo / TEMPLATES.relative_to(REPO)).rglob("*.bas")):
        _scan(
            path.read_text(encoding="utf-8", errors="replace"),
            path.relative_to(repo).as_posix(),
            problems,
        )
    for path in sorted((repo / BASIC_DOCS.relative_to(REPO)).rglob("*.md")):
        label = path.relative_to(repo).as_posix()
        for number, line in _fenced_basic(path.read_text(encoding="utf-8", errors="replace")):
            result = inspect(line)
            for _, statement in result["bare"]:
                problems.append(f"{label}:{number}: bare SMS has no handler: {statement}")
            for _, _, arity, statement in result["send"]:
                if arity < MIN_ARGS or arity > MAX_ARGS:
                    problems.append(
                        f"{label}:{number}: SEND SMS arity {arity} is not "
                        f"{MIN_ARGS}..{MAX_ARGS}: {statement}"
                    )
    return problems


def audit(inv: dict | None = None, repo: Path = REPO) -> list[str]:
    """Return every disagreement about the SMS surface; empty means consistent."""
    problems: list[str] = []
    if inv is None:
        inv = build_inventory()
    advertised = {normalize(name) for name in inv["advertised"]}
    if BARE in advertised:
        problems.append("bare SMS is advertised by get_all_keywords()")
    if SEND not in advertised:
        problems.append(f"{SEND} is not advertised by get_all_keywords()")

    unavailable = {normalize(entry["name"]): entry for entry in inv["unavailable"]}
    if BARE not in unavailable:
        problems.append("bare SMS is not declared unavailable")
    elif normalize(unavailable[BARE].get("alternative", "")) != normalize(ALTERNATIVE):
        problems.append(
            "bare SMS alternative is not "
            f"'{ALTERNATIVE}': {unavailable[BARE].get('alternative')}"
        )
    if SEND in unavailable:
        problems.append(f"{SEND} is declared unavailable")

    aliases = {normalize(entry["name"]): entry for entry in inv["aliases"]}
    for name in (SEND, SEND_UNDERSCORE):
        entry = aliases.get(normalize(name))
        if entry is None:
            problems.append(f"no compiler rewrite for {name}")
            continue
        if (entry["min"], entry["max"]) != (MIN_ARGS, MAX_ARGS):
            problems.append(
                f"{name} rewrite arity is {entry['min']}..{entry['max']}, "
                f"expected {MIN_ARGS}..{MAX_ARGS}"
            )
        if tuple(entry["args"]) != ARGS:
            problems.append(f"{name} rewrite arguments are {entry['args']}, expected {list(ARGS)}")

    functions = {entry["name"]: entry for entry in inv["functions"]}
    function = functions.get(SEND_UNDERSCORE)
    if function is None:
        problems.append("no send_sms function registration")
    else:
        arities = _registered_arities(repo, function["sources"])
        if arities != list(range(MIN_ARGS, MAX_ARGS + 1)):
            problems.append(f"send_sms registrations cover arities {arities}, expected [2, 3, 4]")

    syntax = sorted(
        {
            entry["parts"].count("$expr$")
            for entry in inv["keywords"]
            if normalize(entry["name"]) == SEND
        }
    )
    if syntax != [3, 4]:
        problems.append(
            f"SEND_SMS custom syntax arities are {syntax}, expected [3, 4] "
            "(the two-argument form is the rewritten function)"
        )

    problems.extend(_reference_problems(repo))
    problems.extend(_usage_problems(repo))
    return problems


def main() -> int:
    problems = audit()
    for problem in problems:
        print(problem)
    if problems:
        print(f"\n{len(problems)} SMS surface problem(s).")
        return 1
    print(
        "OK: bare SMS is unavailable; SEND SMS/SEND_SMS rewrite to "
        "send_sms(phone, message[, provider][, priority])."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
