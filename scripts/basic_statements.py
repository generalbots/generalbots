#!/usr/bin/env python3
"""Statement-aware helpers for the generated BASIC reference (issue #3569).

Two findings motivated this module:

- the directive table was built from every ``Directive::X => "..."`` arm in
  ``basic_errors.rs``, which includes the human-readable help strings as well as
  the directive names; and
- the template column counted raw substrings, so a verb named in a comment or a
  quoted message looked used.

Both scans below read executable statements only. Standard library, no network.
"""

from __future__ import annotations

import re
from pathlib import Path


def _is_ident(c: str) -> bool:
    return c.isascii() and (c.isalnum() or c == "_")


def _comment_line(line: str) -> bool:
    stripped = line.lstrip()
    upper = stripped.upper()
    if upper.startswith("'") or upper.startswith("//"):
        return True
    return upper.startswith("REM") and (
        len(upper) == 3 or not _is_ident(upper[3])
    )


def _masked(line: str) -> str:
    """Blank comments and the contents of string literals, preserving offsets."""
    chars = list(line)
    in_string = False
    for index, char in enumerate(chars):
        if char == '"':
            in_string = not in_string
            chars[index] = " "
        elif in_string:
            chars[index] = " "
        elif char == "'":
            chars[index:] = " " * (len(chars) - index)
            break
        elif char == "/" and chars[index + 1:index + 2] == ["/"]:
            chars[index:] = " " * (len(chars) - index)
            break
    return "".join(chars)


def _first_non_space(text: str) -> int | None:
    for index, char in enumerate(text):
        if not char.isspace():
            return index
    return None


def _word_boundary(text: str, offset: int, length: int) -> bool:
    before = text[offset - 1] if offset else ""
    after = text[offset + length:offset + length + 1]
    return not (before and _is_ident(before)) and not (after and _is_ident(after))


def statements(line: str) -> list[str]:
    """Executable statements on one line (line start plus inline THEN/ELSE)."""
    if _comment_line(line):
        return []
    code = _masked(line)
    starts = []
    first = _first_non_space(code)
    if first is not None:
        starts.append(first)
    upper = code.upper()
    for token in ("THEN", "ELSE"):
        for match in re.finditer(re.escape(token), upper):
            offset = match.start()
            if not _word_boundary(upper, offset, len(token)):
                continue
            start = _first_non_space(code[offset + len(token):])
            if start is not None:
                starts.append(offset + len(token) + start)
    return [code[start:] for start in sorted(set(starts))]


def _starts_with_phrase(statement: str, phrase: str) -> bool:
    if not statement.upper().startswith(phrase):
        return False
    rest = statement[len(phrase):]
    return not rest or not _is_ident(rest[0])


def _is_broadcast_to_bots(statement: str) -> bool:
    """`BROADCAST ... TO BOTS` — destination is the removed multi-bot form."""
    if not _starts_with_phrase(statement, "BROADCAST"):
        return False
    upper = statement.upper()
    trimmed = upper.rstrip(" \t\r\n;)")
    offset = trimmed.rfind("TO BOTS")
    if offset < 0:
        return False
    before = trimmed[offset - 1] if offset else ""
    after = trimmed[offset + len("TO BOTS"):offset + len("TO BOTS") + 1]
    return not (before and _is_ident(before)) and not (after and _is_ident(after))


def _matches_statement(statement: str, phrase: str) -> bool:
    if phrase == "BROADCAST TO BOTS":
        return _is_broadcast_to_bots(statement)
    return _starts_with_phrase(statement, phrase)


def uses_statement(source: str, name: str) -> bool:
    """True when ``name`` is an executable statement in ``source``.

    Most names are a literal prefix. `BROADCAST TO BOTS` is the exception: the
    registered form puts the destination after the message, so the check runs
    on the statement's masked text (comments and quoted strings are blank).
    """
    phrase = " ".join(name.upper().split())
    for line in source.splitlines():
        for statement in statements(line):
            if _matches_statement(statement, phrase):
                return True
    return False


def template_usage(templates: Path, names: set[str]) -> dict[str, int]:
    """Files under ``templates`` with a real statement using each name."""
    counts: dict[str, int] = {}
    if not templates.is_dir():
        return counts
    for path in sorted(templates.rglob("*.bas")):
        source = path.read_text(encoding="utf-8", errors="replace")
        for name in names:
            if uses_statement(source, name):
                counts[name] = counts.get(name, 0) + 1
    return counts


def _directive_names(basic_errors: Path) -> dict[str, str]:
    """Variant -> statement name, read from `impl Directive::name` only."""
    text = basic_errors.read_text(encoding="utf-8", errors="replace")
    block = re.search(
        r"pub fn name\(&self\).*?match self \{(.*?)\n        \}",
        text,
        re.S,
    )
    if not block:
        return {}
    return dict(re.findall(r"Directive::(\w+)\s*=>\s*\"([^\"]+)\"", block.group(1)))


def parse_directives(compiler_src: Path, repo: Path) -> list[dict]:
    """Directives the preprocessor actually consumes, never their help text."""
    errors = compiler_src / "basic_errors.rs"
    preprocess = compiler_src / "preprocess_basic.rs"
    if not errors.is_file() or not preprocess.is_file():
        return []
    names = _directive_names(errors)
    handled = set(re.findall(
        r"Directive::(\w+)",
        preprocess.read_text(encoding="utf-8", errors="replace"),
    ))
    source = preprocess.relative_to(repo).as_posix()
    return [
        {"name": names[variant], "source": source}
        for variant in sorted(handled)
        if variant in names
    ]
