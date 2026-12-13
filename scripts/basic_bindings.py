#!/usr/bin/env python3
"""Bind every advertised BASIC spelling to the registration that handles it.

The generated reference used to answer "is this name listed?", which is not the
same question as "can the model write this line and have it compile?". This
module answers the second one for each supported build profile:

* the exact form (literals plus placeholders) and its arity;
* the owning registration (`register_custom_syntax`/`register_fn`), rewrite
  alias, compiler directive or Rhai builtin;
* the feature gate from `botserver/src/basic/keywords/mod.rs` and the profile
  that enables it;
* a minimal fixture, so the Rust adapter test can compile and execute it.

The status vocabulary is deliberately narrow:

    verified            parser acceptance and a dispatch target exist
    disabled-feature    a binding exists, the profile does not compile it
    compile-time-directive  consumed by `preprocess_basic.rs`
    engine-builtin      provided by Rhai itself
    unsupported-syntax  advertised and listed in `get_unavailable_keywords()`
    missing-binding     no registration, alias, directive or builtin
    prefix-only         only a longer registration starts with this name
    extra-word          the advertised name is longer than its registration
    argument-count      the fixture does not match the registration arity

`build_bindings()` is used by `scripts/gen_basic_reference.py` and
`scripts/check_basic_surface.py`; it only reads source, never the network.
"""

from __future__ import annotations

import json
import re
from pathlib import Path

from basic_parse import CRATES, REPO, LOCAL_KEYWORDS, KEYWORDS_MOD, build_inventory, read

CARGOSERVER = REPO / "botserver" / "Cargo.toml"
REFERENCE = REPO / "botserver" / "src" / "basic" / "keywords" / "keyword_reference.rs"
RUST_BINDINGS = REPO / "botserver" / "src" / "basic" / "keywords" / "basic_bindings.rs"
RUST_FIXTURES = REPO / "botserver" / "src" / "basic" / "keywords" / "basic_binding_fixtures.json"
PLACEHOLDER = re.compile(r"^\$[a-z_]+\$$")
SAMPLE = {
    "$expr$": "1",
    "$ident$": "probe",
    "$string$": '"probe"',
    "$int$": "1",
    "$bool$": "true",
    "$block$": "let __binding_probe = 1;",
}
FN = re.compile(r'register_fn\(\s*"([^"]+)"\s*,\s*(?:move\s+)?\|([^|]*)\|')
MODULE = re.compile(
    r"^\s*pub\s+(?:use\s+[A-Za-z0-9_:]*::keywords::|mod\s+)([A-Za-z_][A-Za-z0-9_]*)"
)
CFG = re.compile(r"^\s*#\[cfg\((.*)\)\]\s*$")
REPLACE = re.compile(r'\.replace\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*\)')


def normalize(value: str) -> str:
    return " ".join(value.replace("_", " ").upper().split())


def words(value: str) -> list[str]:
    return [word for word in re.split(r"([(),=:;])", value) if word.strip()]


def maximal_prefix(parts: list[str]) -> str:
    """Literal tokens before the first placeholder (`GET FROM $x$` -> GET FROM)."""
    literal: list[str] = []
    for part in parts:
        if PLACEHOLDER.match(part):
            break
        literal.extend(word.upper() for word in part.split() if word)
    return " ".join(literal)


def fixture(parts: list[str]) -> str:
    out: list[str] = []
    for part in parts:
        out.append(SAMPLE.get(part, part))
    return " ".join(out)


def function_arity(params: str) -> int:
    """Argument count in a `register_fn` closure parameter list."""
    params = params.strip()
    if not params:
        return 0
    depth = 0
    count = 1
    for char in params:
        if char in "(<[":
            depth += 1
        elif char in ")>]":
            depth -= 1
        elif char == "," and depth == 0:
            count += 1
    return count


def function_meta() -> dict[str, dict]:
    """Every `register_fn` occurrence with its owner, arity and source line."""
    found: dict[str, dict] = {}
    for path in _source_files():
        text = read(path)
        lines = text.splitlines()
        for match in FN.finditer(text):
            name = match.group(1)
            index = text[:match.start()].count("\n")
            entry = found.setdefault(normalize(name), {
                "names": set(), "arities": set(), "source": path.relative_to(REPO).as_posix(),
                "line": index + 1, "owner": enclosing_fn(lines, index),
            })
            entry["names"].add(name)
            entry["arities"].add(function_arity(match.group(2)))
    for entry in found.values():
        entry["names"] = sorted(entry["names"])
        entry["arity"] = min(entry["arities"]) if entry["arities"] else 0
        entry["arity_text"] = (
            str(entry["arity"]) if len(entry["arities"]) == 1
            else "-".join(str(a) for a in sorted(entry["arities"]))
        )
    return found


def _source_files() -> list[Path]:
    files: list[Path] = []
    for crate in sorted(CRATES.glob("botbasic_*")):
        for path in sorted((crate / "src").rglob("*.rs")):
            if path.name.endswith("_tests.rs") or path.name == "tests.rs":
                continue
            files.append(path)
    for path in sorted(LOCAL_KEYWORDS.rglob("*.rs")):
        if not path.name.endswith("_tests.rs"):
            files.append(path)
    return files


def enclosing_fn(lines: list[str], index: int) -> str:
    declaration = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)")
    for line in reversed(lines[:index + 1]):
        match = declaration.match(line)
        if match:
            return match.group(1)
    return ""


def module_gates() -> dict[str, str | None]:
    """Module -> `#[cfg(...)]` expression from the runtime re-export list."""
    gates: dict[str, str | None] = {}
    pending: str | None = None
    for line in read(KEYWORDS_MOD).splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("//"):
            continue
        cfg = CFG.match(line)
        if cfg:
            pending = _clean_cfg(cfg.group(1))
            continue
        match = MODULE.match(line)
        if match:
            gates.setdefault(match.group(1), pending)
            pending = None
        elif not stripped.startswith("#"):
            pending = None
    return gates


def _clean_cfg(expression: str) -> str:
    return re.sub(r"\s+", " ", expression.strip())


def source_module(path: Path) -> str:
    parts = list(path.parts)
    if "keywords" not in parts:
        return path.stem
    index = parts.index("keywords")
    rest = parts[index + 1:]
    if rest and rest[0].endswith(".rs"):
        return rest[0][:-3]
    return rest[0] if rest else path.stem


def module_gate(path: Path, gates: dict[str, str | None]) -> str | None:
    module = source_module(path)
    return gates.get(module)


def feature_sets() -> dict[str, set[str]]:
    """Resolve the botserver feature graph for the supported build profiles."""
    try:
        import tomllib
    except ModuleNotFoundError:  # pragma: no cover - Python < 3.11
        return {}
    data = tomllib.loads(read(CARGOSERVER))
    features = data.get("features", {})
    if not isinstance(features, dict):
        return {}

    def expand(selected: list[str]) -> set[str]:
        active: set[str] = set()
        pending = list(selected)
        while pending:
            name = pending.pop()
            if name in active:
                continue
            active.add(name)
            for value in features.get(name, []):
                if isinstance(value, str) and "/" not in value and not value.startswith("dep:"):
                    pending.append(value)
        return active

    profiles = {
        "default": expand(features.get("default", [])),
        "chat-drive": expand(["chat-drive"]),
        "gblite": expand(["gblite"]),
        "desktop-local": expand(["desktop-local"]),
        "none": set(),
    }
    return profiles


def feature_enabled(expression: str | None, active: set[str]) -> bool:
    if not expression:
        return True
    if expression.startswith("all("):
        return all(feature_enabled(part, active) for part in _split_args(expression[4:-1]))
    if expression.startswith("any("):
        return any(feature_enabled(part, active) for part in _split_args(expression[4:-1]))
    if expression.startswith("not("):
        return not feature_enabled(expression[4:-1], active)
    match = re.search(r'feature\s*=\s*"([^"]+)"', expression)
    return bool(match and match.group(1) in active)


def _split_args(expression: str) -> list[str]:
    parts: list[str] = []
    depth, start = 0, 0
    for index, char in enumerate(expression):
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append(expression[start:index].strip())
            start = index + 1
    tail = expression[start:].strip()
    if tail:
        parts.append(tail)
    return parts


def preprocess_aliases() -> dict[str, str]:
    """Literal `.replace("A", "B")` rewrites in `preprocess_basic.rs`."""
    text = read(CRATES / "botbasic_compiler" / "src" / "preprocess_basic.rs")
    return {normalize(a): normalize(b) for a, b in REPLACE.findall(text) if a.strip()}


def match_parts(parts: list[str], source: str) -> bool:
    """Full-token match of one fixture against a syntax array."""
    tokens = [token.upper() for token in words(source) if token.strip()]
    expected: list[str] = []
    for part in parts:
        if PLACEHOLDER.match(part):
            expected.append("$")
        else:
            expected.extend(token.upper() for token in words(part) if token.strip())
    memo: dict[tuple[int, int], bool] = {}

    def walk(i: int, j: int) -> bool:
        key = (i, j)
        if key in memo:
            return memo[key]
        if i == len(expected):
            answer = j == len(tokens)
        elif expected[i] == "$":
            answer = j < len(tokens) and walk(i + 1, j + 1)
        else:
            answer = j < len(tokens) and expected[i] == tokens[j] and walk(i + 1, j + 1)
        memo[key] = answer
        return answer

    return walk(0, 0)


def _arg_fixture(args: list[str], count: int) -> str:
    values = ['"probe"'] * max(1, count)
    return ", ".join(values[:count]) if count else ""


def build_bindings(inv: dict | None = None) -> dict:
    inv = inv or build_inventory()
    gates = module_gates()
    functions = function_meta()
    aliases = {normalize(a["name"]): a for a in inv["aliases"]}
    rewrites = preprocess_aliases()
    directives = {normalize(d["name"]): d for d in inv["directives"]}
    builtins = {normalize(b): b for b in inv["builtins"]}
    unavailable = {normalize(u["name"]): u for u in inv["unavailable"]}
    profiles = feature_sets()
    syntax = [k for k in inv["keywords"] if k["status"] != "directive"]
    syntax_by_prefix: dict[str, list[dict]] = {}
    for entry in syntax:
        syntax_by_prefix.setdefault(maximal_prefix(entry["parts"]), []).append(entry)

    rows: list[dict] = []
    for advertised in inv["advertised"]:
        name = normalize(advertised)
        bindings: list[dict] = []
        for entry in syntax_by_prefix.get(name, []):
            bindings.append({
                "kind": "syntax", "parts": entry["parts"], "arity": sum(
                    1 for part in entry["parts"] if PLACEHOLDER.match(part)),
                "target": entry["name"], "feature": module_gate(
                    Path(entry["source"]), gates),
                "owner": f'{entry["source"]}:{entry["line"]}',
                "fixture": fixture(entry["parts"]), "source": entry["source"],
            })
        if name in aliases:
            alias = aliases[name]
            bindings.append({
                "kind": "alias", "parts": [], "arity": alias["min"],
                "target": alias["function"], "feature": None,
                "owner": "botserver/crates/botbasic_compiler/src/syntax_transforms/convert_multiword_keywords.rs",
                "fixture": f'{advertised} {_arg_fixture(alias["args"], alias["min"])}'.strip(),
                "source": "convert_multiword_keywords.rs",
            })
        elif name in rewrites:
            target = rewrites[name]
            target_bindings = syntax_by_prefix.get(target, [])
            parts = target_bindings[0]["parts"] if target_bindings else []
            bindings.append({
                "kind": "preprocess-alias", "parts": parts,
                "arity": sum(1 for part in parts if PLACEHOLDER.match(part)),
                "target": target, "feature": None,
                "owner": "botserver/crates/botbasic_compiler/src/preprocess_basic.rs",
                "fixture": fixture(parts).replace(target, advertised, 1) if parts else advertised,
                "source": "preprocess_basic.rs",
            })
        if name in functions:
            fn = functions[name]
            bindings.append({
                "kind": "function", "parts": [], "arity": fn["arity"],
                "target": fn["names"][0], "feature": module_gate(Path(fn["source"]), gates),
                "owner": f'{fn["source"]}:{fn["line"]}',
                "fixture": f'{fn["names"][0]}({_arg_fixture([], fn["arity"])})',
                "source": fn["source"],
            })
        if name in directives:
            bindings.append({
                "kind": "directive", "parts": [], "arity": 1, "target": name,
                "feature": None, "owner": directives[name]["source"],
                "fixture": f'{advertised} "probe"', "source": directives[name]["source"],
            })
        if name in builtins:
            bindings.append({
                "kind": "builtin", "parts": [], "arity": 0, "target": builtins[name],
                "feature": None, "owner": "Rhai", "fixture": builtins[name],
                "source": "convert_while_wend_syntax.rs",
            })
        row = {
            "name": advertised, "normalized": name, "bindings": bindings,
            "profiles": {}, "unavailable": unavailable.get(name),
            "prefix_only": _longer_prefix(name, syntax_by_prefix),
            "extra_word": _shorter_prefix(name, syntax_by_prefix),
        }
        for profile, active in profiles.items():
            row["profiles"][profile] = classify(row, active)
        rows.append(row)
    return {"rows": rows, "profiles": profiles, "functions": functions,
            "aliases": aliases, "rewrites": rewrites}


def _longer_prefix(name: str, by_prefix: dict[str, list[dict]]) -> str:
    for prefix in by_prefix:
        if prefix.startswith(name + " "):
            return prefix
    return ""


def _shorter_prefix(name: str, by_prefix: dict[str, list[dict]]) -> str:
    for prefix in by_prefix:
        if name.startswith(prefix + " ") and prefix:
            return prefix
    return ""


def classify(row: dict, active: set[str]) -> dict:
    name = row["normalized"]
    if row["unavailable"]:
        return {"status": "unsupported-syntax", "binding": None,
                "reason": row["unavailable"].get("alternative", "")}
    if not row["bindings"]:
        if row["prefix_only"]:
            return {"status": "prefix-only", "binding": None,
                    "reason": f'only the longer form "{row["prefix_only"]}" is registered'}
        if row["extra_word"]:
            return {"status": "extra-word", "binding": None,
                    "reason": f'advertised name is longer than "{row["extra_word"]}"'}
        return {"status": "missing-binding", "binding": None, "reason": ""}
    enabled = [b for b in row["bindings"] if feature_enabled(b["feature"], active)]
    if not enabled:
        binding = row["bindings"][0]
        return {"status": "disabled-feature", "binding": binding,
                "reason": f'feature {binding["feature"]}'}
    binding = enabled[0]
    if binding["kind"] in ("directive", "builtin", "preprocess-alias"):
        status = ("compile-time-directive" if binding["kind"] != "builtin"
                  else "engine-builtin")
        return {"status": status, "binding": binding, "reason": ""}
    if binding["kind"] == "alias":
        return {"status": "verified", "binding": binding, "reason": ""}
    if binding["kind"] == "syntax" and not match_parts(binding["parts"], binding["fixture"]):
        return {"status": "argument-count", "binding": binding,
                "reason": f'fixture "{binding["fixture"]}" does not match the syntax array'}
    if not binding["target"]:
        return {"status": "missing-binding", "binding": binding, "reason": "no target"}
    return {"status": "verified", "binding": binding, "reason": ""}


def failing(row: dict, profile: str = "default") -> bool:
    status = row["profiles"][profile]["status"]
    return status not in {
        "verified", "disabled-feature", "compile-time-directive", "engine-builtin",
    }


def binding_rows(bindings: dict, profile: str = "default") -> list[str]:
    rows = ["| Advertised | Binding | Arity | Feature | Owner | Fixture | Status |",
            "|---|---|---|---|---|---|---|"]
    for row in bindings["rows"]:
        verdict = row["profiles"][profile]
        binding = verdict["binding"]
        kind = binding["kind"] if binding else "—"
        arity = binding["arity"] if binding else "—"
        feature = (binding["feature"] if binding and binding["feature"] else "core")
        owner = binding["owner"] if binding else "—"
        fixture_text = binding["fixture"] if binding else "—"
        reason = f' ({verdict["reason"]})' if verdict["reason"] else ""
        rows.append(
            f'| `{row["name"]}` | {kind} | {arity} | `{feature}` | `{owner}` | '
            f'`{fixture_text.replace("|", "\\|")}` | {verdict["status"]}{reason} |'
        )
    return rows


def rust_bindings(bindings: dict) -> str:
    """Generated Rust catalog used by the model context and the adapter test."""
    entries: list[tuple[str, str]] = []
    for row in bindings["rows"]:
        verdict = row["profiles"]["default"]
        if verdict["status"] in {"missing-binding", "prefix-only", "extra-word",
                                 "argument-count", "unsupported-syntax"}:
            continue
        binding = verdict["binding"]
        expression = binding["feature"] if binding and binding["feature"] else ""
        entries.append((row["name"], expression))
    entries.sort()
    lines = [
        "//! Generated by `scripts/gen_basic_reference.py` — do not edit by hand.",
        "//!",
        "//! Every advertised spelling that has a parser/dispatch binding in the",
        "//! default profile, with the Cargo feature that compiles it. The adapter",
        "//! test in `binding_tests.rs` compiles the matching fixture.",
        "",
        "pub const BINDINGS: &[(&str, Option<&str>)] = &[",
    ]
    for name, expression in entries:
        value = f'Some("{expression}")' if expression else "None"
        lines.append(f'    ("{name}", {value}),')
    lines += [
        "];",
        "",
        "/// Is the Cargo feature expression compiled into this build?",
        "#[must_use]",
        "pub fn feature_enabled(feature: Option<&str>) -> bool {",
        "    match feature {",
        "        None => true,",
    ]
    expressions = sorted({expression for _, expression in entries if expression})
    for expression in expressions:
        lines.append(f'        Some("{expression}") => cfg!({expression}),')
    lines += [
        "        Some(_) => false,",
        "    }",
        "}",
        "",
        "/// Active catalog names for the running build profile.",
        "#[must_use]",
        "pub fn active() -> Vec<&'static str> {",
        "    let mut names: Vec<&'static str> = BINDINGS",
        "        .iter()",
        "        .filter(|(_, feature)| feature_enabled(*feature))",
        "        .map(|(name, _)| *name)",
        "        .collect();",
        "    names.sort_unstable();",
        "    names.dedup();",
        "    names",
        "}",
        "",
        "/// Catalog names independent of the current Cargo feature set.",
        "#[must_use]",
        "pub fn all_names() -> Vec<&'static str> {",
        "    BINDINGS.iter().map(|(name, _)| *name).collect()",
        "}",
        "",
    ]
    return "\n".join(lines)


def rust_fixtures(bindings: dict) -> str:
    """JSON consumed by `binding_tests.rs`; one fixture per advertised spelling."""
    records = []
    for row in bindings["rows"]:
        verdict = row["profiles"]["default"]
        binding = verdict["binding"]
        if not binding or binding["kind"] not in {"syntax", "alias", "function",
                                                    "preprocess-alias"}:
            continue
        records.append({
            "name": row["name"], "kind": binding["kind"],
            "parts": binding["parts"], "target": binding["target"],
            "arity": binding["arity"], "fixture": binding["fixture"],
        })
    return json.dumps(records, ensure_ascii=False, indent=0)


def check_self_test(bindings: dict) -> list[str]:
    """Inject the three regressions the guard must catch."""
    problems: list[str] = []
    rows = bindings["rows"]
    verified = next((r for r in rows if r["profiles"]["default"]["status"] == "verified"), None)
    if not verified:
        return ["self-test: no verified row to corrupt"]
    original = verified["bindings"]
    verified["bindings"] = []
    if classify(verified, bindings["profiles"]["default"])["status"] != "missing-binding":
        problems.append("self-test: injected missing binding was accepted")
    verified["bindings"] = original
    binding = verified["profiles"]["default"]["binding"]
    if binding and binding["kind"] == "syntax":
        saved = binding["fixture"]
        binding["fixture"] = saved + " extra"
        if classify(verified, bindings["profiles"]["default"])["status"] != "argument-count":
            problems.append("self-test: injected argument count was accepted")
        binding["fixture"] = saved
    multi = next((r for r in rows if r["prefix_only"]), None)
    if multi:
        row = {"normalized": multi["normalized"], "bindings": [],
               "unavailable": None, "prefix_only": multi["prefix_only"],
               "extra_word": ""}
        if classify(row, bindings["profiles"]["default"])["status"] != "prefix-only":
            problems.append("self-test: injected prefix-only match was accepted")
    return problems
