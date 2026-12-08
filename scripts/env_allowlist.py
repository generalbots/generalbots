#!/usr/bin/env python3
"""Environment allowlist guard (#3247, epic #3241).

The product read **345 environment variables**; almost all were legacy
fallbacks. Credentials belong in Vault, user choices in Settings, service
endpoints in the stack config the installer generates, and the rest are knobs
that should be code constants. Epic #3241 shrinks the set to the allowlist
below and this guard keeps it shrunk.

Every ``env::var`` / ``std::env::var`` / ``env::var_os`` in first-party Rust
outside tests is classified:

* **allowed** — one of the names in :data:`ALLOWED`; the reason it cannot move
  is in the table and in the BotBook page
  ``10-configuration-deployment/environment-variables.md``.
* **development-only** — one of the names in :data:`DEV_ONLY` (#3244). They are
  a *violation* wherever a production path reads them, and no baseline row can
  grandfather them: a developer or test knob is read through
  ``botlib::dev_env_value!`` / ``truthy!`` / ``present!`` (compiled out of a
  release build), a test-only value lives in the test as a constant or a
  parameter, and the rest are gone.
* **debt** — on the shrink-only baseline ``scripts/env_allowlist_baseline.txt``,
  i.e. one of the reads #3242-#3246 deletes. A row is ``path|NAME|count``: the
  count may fall, never rise, and ``--prune`` drops rows that no longer match.
* **violation** — anything else: a new name, or one more read of a name than
  the baseline recorded. This is what fails the build.

Test code is exempt as the epic requires: files under ``tests/``, names ending
``_test.rs`` / ``_tests.rs`` / ``tests.rs`` and everything behind
``#[cfg(test)]`` are not scanned; comments are stripped first, so a documented
example never counts. A file that starts with ``#![cfg(test)]`` is test code
whole — the attribute is honoured so a harness compiled into a crate (for
example the OpenBao rehearsal) needs no baseline row. A read's name is resolved
lexically — a string literal, or an identifier naming a ``const``/``static``
``&str`` in the same file (or a unique such constant tree-wide); an
unresolvable name is recorded as ``<expr>`` so the call site is still ratcheted.
``env::vars()`` / ``env::vars_os()`` are not name reads and are not counted.

Usage::

    python3 scripts/env_allowlist.py              # report only (exit 0)
    python3 scripts/env_allowlist.py --check      # exit 1 on a new/raised read
    python3 scripts/env_allowlist.py --prune      # rewrite the baseline
    python3 scripts/env_allowlist.py --self-test  # prove the guard bites

Exit codes: 0 = clean, 1 = violation, 2 = usage/baseline error.
"""
from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tempfile
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(os.environ.get("GB_ENV_ALLOWLIST_ROOT") or Path(__file__).resolve().parents[1])
BASELINE_REL = Path("scripts") / "env_allowlist_baseline.txt"

# The final contract: twelve names, grouped by the owner that keeps them. Each
# is wiring that must answer "where is the configuration?" before any
# configuration has been read.
ALLOWED: dict[str, tuple[str, str]] = {
    # — Vault: the connection to the secret store cannot itself be a secret.
    "VAULT_ADDR": ("vault", "Where Vault is; the process cannot read that from Vault."),
    "VAULT_TOKEN": ("vault", "Bootstrap credential for the first read (and CI/dev); desktop uses the file."),
    "VAULT_TOKEN_FILE": ("vault", "Generated token file path (#2498), so `.env` holds no token."),
    "VAULT_CACERT": ("vault", "CA bundle that verifies Vault; also passed to `vault` children."),
    "VAULT_SKIP_VERIFY": ("vault", "Dev-only TLS bypass; configures the connection to Vault."),
    # — Logging: the filter runs before any configuration exists.
    "RUST_LOG": ("logging", "Tracing filter, read before the stack and Vault client exist."),
    "LOG_LEVEL": ("logging", "BotModels (Python) reads it at import time; Rust does not."),
    # — Installer: the wizard/launcher supplies the stack before a config row exists.
    "BOTSERVER_STACK_PATH": ("installer", "Stack root; every other path resolves from it."),
    "GB_STACK_PATH": ("installer", "Legacy alias of the stack root, accepted for old installs."),
    "GB_SERVICES_ON": ("installer", "Which services to provision, e.g. `directory` on GB Lite."),
    "GB_DESKTOP_MODE": ("installer", "Selects product file and secret backend before either loads."),
    "GB_ROOTLESS_WEB": ("installer", "Launcher mode for the rootless web stack; bootstrap uses it before Vault is available to start Vault and seed PostgreSQL without root."),
    "AGENT_INCUS_BIN": ("installer", "Manual or installer-provided Incus wrapper used by the desktop agent runtime."),
    # — Local engine: the launcher and the process it guards must agree on the
    # same two facts before any Settings store is readable (#3279, #3284).
    "GB_LLM_LOCAL_SLOTS": ("llm-engine", "The engine's real --parallel; the admission gate and the startup guard read it back to prove they agree."),
    "GB_LLM_LOCAL_PROFILE": ("llm-engine", "Service vs desktop capacity policy for a host that may have no product file yet."),
    # — Test rig: exempt from the scan, but this read is in a release path.
    "GB_TEST_RIG": ("test", "Off-screen desktop shell switch; read outside `cfg(test)`."),
}

# Names that must never be read outside test code (#3244, #3241); a production
# read of one is a violation no baseline row can excuse. A test-only value is a
# constant or a parameter in the test, a developer knob goes through
# `botlib::dev_env_*!` (compiled out of a release build), the rest are deleted.
# Deleted names stay here so a reintroduction fails the build.
# `GB_DESKTOP_ALLOW_DOWNLOAD` is absent on purpose: it is launcher wiring, still
# a single baselined read until `conf/system/desktop-launch.json` lands (#3245).
DEV_ONLY: frozenset[str] = frozenset({
    # test-only (#3244)
    "GB_CLAUDE_LIVE_VM", "GB_CODEX_LIVE_VM", "GB_DIRECTORY_URL",
    "GB_DUPLEX_LIVE_VM",
    # dev/test/debug (#3244)
    "AGENT_ALLOW_UNREGISTERED_IDENTITIES", "ALLOW_REMOTE_SPEECH", "CI_CD_ENABLED",
    "EVAL_LLM_KEY", "EVAL_LLM_MODEL", "EVAL_LLM_URL", "GBO_SKIP_DIRECTORY_WAIT",
    "GBO_SKIP_LOCAL_DIRECTORY", "GB_ALLOW_LAN", "GB_ALLOW_SAMPLEDATA",
    "GB_FS_ALLOW_ANY", "GB_OPENBAO_REHEARSAL", "GB_OPENBAO_REHEARSAL_PORT",
    "GB_SPLASH_PREVIEW", "GB_WIZARD_DEBUG", "SKIP_LLM_SERVER",
    "VIBE_INCUS_FORCE_UNAVAILABLE", "VIDEO_PREVIEW_DIR",
})

# First-party Rust only. `bottest` is the harness (skipped wholesale); `botbook`,
# `3rdparty`, `vendor` and the generated/installed trees are not sources.
SCAN_ROOTS = ("botserver", "botui", "botapp", "botlib", "botproducts", "botschema",
              "botdevice", "botmodels")
SKIP_DIRS = {".git", "3rdparty", "__pycache__", "botbook", "botserver-installers",
             "botserver-stack", "build", "dist", "fixtures", "node_modules",
             "target", "vendor", "work"}
TEST_DIRS = {"tests", "test"}
TEST_SUFFIXES = ("_test.rs", "_tests.rs", "tests.rs", "test.rs", "test_helpers.rs")

READ_RE = re.compile(
    r'(?:\bstd::env|\benv)::var(?:_os)?\s*\(\s*(?:"([^"]*)"|([A-Za-z_]\w*(?:::[A-Za-z_]\w*)*))'
)
CONST_RE = re.compile(
    r"\b(?:const|static)\s+([A-Z_][A-Z0-9_]*)\s*:\s*&\s*(?:'static\s+)?str\s*=\s*\"([^\"]*)\""
)
BLOCK_COMMENT_RE = re.compile(r"/\*.*?\*/", re.DOTALL)

# A read whose name is an identifier, not a literal, hides the real names from
# this check: the value could be any string. Files allowed to do it are listed
# with the reason, and each must name its keys as literals in the same module.
LOOKUP_DELEGATES: dict[str, str] = {
    "botapp/src/desktop/sidecar/agent_env.rs":
        "the launcher probes four names through a closure (agent_env_for's "
        "tuple); every one is a literal there",
}
CFG_TEST_RE = re.compile(r"#\[cfg\(\s*test\s*\)\]")
CFG_TEST_FILE_RE = re.compile(r"^\s*#!\[cfg\(\s*test\s*\)\]", re.MULTILINE)
DYNAMIC = "<expr>"


@dataclass
class ScanResult:
    files: int = 0
    reads: int = 0
    allowed_reads: int = 0
    dev_only: list[tuple[str, int, str]] = field(default_factory=list)
    delegated: list[tuple[str, int]] = field(default_factory=list)
    debt: Counter = field(default_factory=Counter)
    first_line: dict[tuple[str, str], int] = field(default_factory=dict)


def _line_of(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def strip_comments(text: str) -> str:
    """Remove `//` and `/* */` comments, preserving line numbers."""
    text = BLOCK_COMMENT_RE.sub(lambda m: "\n" * m.group(0).count("\n"), text)
    return "\n".join(line.split("//", 1)[0] for line in text.split("\n"))


def strip_cfg_test(text: str) -> str:
    """Blank out `#[cfg(test)]` items, preserving line numbers."""
    pieces: list[str] = []
    pos = 0
    for match in CFG_TEST_RE.finditer(text):
        if match.start() < pos:
            continue
        brace, semi = text.find("{", match.end()), text.find(";", match.end())
        if brace == -1 or (semi != -1 and semi < brace):
            end = semi + 1 if semi != -1 else match.end()
        else:
            depth, end = 0, len(text)
            for index in range(brace, len(text)):
                if text[index] == "{":
                    depth += 1
                elif text[index] == "}":
                    depth -= 1
                    if depth == 0:
                        end = index + 1
                        break
        pieces += [text[pos:match.start()], "\n" * text[match.start():end].count("\n")]
        pos = end
    pieces.append(text[pos:])
    return "".join(pieces)


def is_test_path(rel: str) -> bool:
    parts = rel.split("/")
    if parts[-1] == "build.rs":
        return True  # compile script: CARGO_*/TAURI_CONFIG are injected by cargo
    return any(part in TEST_DIRS for part in parts[:-1]) or parts[-1].endswith(TEST_SUFFIXES)


def _read_source(full: Path) -> str:
    """Scan-ready text, or "" for test code and unreadable files."""
    try:
        raw = full.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""
    if CFG_TEST_FILE_RE.search(strip_comments(raw[:4000])):
        return ""  # `#![cfg(test)]` at the top: the whole file is a harness
    return strip_cfg_test(strip_comments(raw))


def _candidates(root: Path):
    for scan_root in SCAN_ROOTS:
        base = root / scan_root
        if not base.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(base):
            dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
            for filename in sorted(filenames):
                if filename.endswith(".rs"):
                    full = Path(dirpath) / filename
                    yield full.relative_to(root).as_posix(), full


def _resolve(literal: str | None, ident: str | None, local: dict[str, str],
             unique: dict[str, str]) -> str:
    if literal is not None:
        return literal
    name = (ident or "").split("::")[-1]
    if not name[:1].isupper():
        return DYNAMIC  # a `&str` parameter: the name is only known at runtime
    return local.get(name) or unique.get(name) or DYNAMIC


def scan(root: Path) -> ScanResult:
    files = list(_candidates(root))
    result = ScanResult()
    pending: list[tuple[tuple[str, int], str | None, str | None, dict[str, str]]] = []
    seen: dict[str, str] = {}
    ambiguous: set[str] = set()
    for rel, full in files:
        if is_test_path(rel):
            continue
        text = _read_source(full)
        if not text:
            continue
        result.files += 1
        local = {name: value for name, value in CONST_RE.findall(text)}
        for name, value in local.items():
            if seen.get(name, value) != value:
                ambiguous.add(name)
            seen[name] = value
        for match in READ_RE.finditer(text):
            result.reads += 1
            pending.append(((rel, _line_of(text, match.start())), match.group(1),
                            match.group(2), local))
    unique = {name: value for name, value in seen.items() if name not in ambiguous}
    for (rel, line), literal, ident, local in pending:
        if literal is None and rel in LOOKUP_DELEGATES:
            result.delegated.append((rel, line))
            continue
        if literal is None and ident is not None and ident in local:
            pass
        name = _resolve(literal, ident, local, unique)
        if name in ALLOWED:
            result.allowed_reads += 1
            continue
        if name in DEV_ONLY:
            result.dev_only.append((rel, line, name))
            continue
        key = (rel, name)
        result.debt[key] += 1
        result.first_line[key] = min(result.first_line.get(key, line), line)
    return result


def load_baseline(path: Path) -> dict[tuple[str, str], int]:
    """Read `path|NAME|count` rows; a missing file means an empty baseline."""
    rows: dict[tuple[str, str], int] = {}
    if not path.is_file():
        return rows
    for number, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split("|")
        if len(parts) != 3 or not parts[2].isdigit():
            raise ValueError(f"{path}:{number}: expected 'path|NAME|count', got {line!r}")
        rows[(parts[0], parts[1])] = int(parts[2])
    return rows


def write_baseline(path: Path, rows: dict[tuple[str, str], int]) -> None:
    header = [
        "# Environment allowlist debt (#3247, epic #3241) — shrink-only.",
        "#",
        "# Each row is `path|NAME|count`: a first-party Rust file that still reads",
        "# NAME outside tests, and how many times. The contract is the ALLOWED",
        "# table in scripts/env_allowlist.py; these rows are the reads that",
        "# #3242-#3246 delete. A count may fall, never rise.",
        "#",
        "# Regenerate after removing reads: python3 scripts/env_allowlist.py --prune",
    ]
    body = [f"{rel}|{name}|{count}" for (rel, name), count in sorted(rows.items())]
    path.write_text("\n".join(header + body) + "\n", encoding="utf-8")


def report(result: ScanResult, baseline: dict[tuple[str, str], int]):
    violations: list[str] = [
        f"{rel}:{line}: {name} — development-only name read in production code; "
        f"use botlib::dev_env_*! (debug builds) or delete the read (#3244)"
        for rel, line, name in result.dev_only
    ]
    stale: list[str] = []
    for key, count in sorted(result.debt.items()):
        allowed = baseline.get(key, 0)
        if count > allowed:
            rel, name = key
            detail = ("new read, not on the allowlist" if allowed == 0
                      else f"count {count} > baseline {allowed}")
            violations.append(f"{rel}:{result.first_line[key]}: {name} — {detail}")
    for key, allowed in sorted(baseline.items()):
        count = result.debt.get(key, 0)
        if count < allowed:
            stale.append(f"{key[0]}|{key[1]}: baseline {allowed}, found {count}")
    return violations, stale


def run(root: Path, baseline_path: Path, check: bool, prune: bool) -> int:
    try:
        baseline = load_baseline(baseline_path)
    except ValueError as error:
        print(f"env allowlist: {error}", file=sys.stderr)
        return 2
    result = scan(root)
    if prune:
        write_baseline(baseline_path, dict(result.debt))
        baseline = load_baseline(baseline_path)
    violations, stale = report(result, baseline)

    owners = Counter(owner for owner, _reason in ALLOWED.values())
    summary = ", ".join(f"{owner} {owners[owner]}"
                        for owner in ("vault", "logging", "installer", "llm-engine", "test") if owners[owner])
    print(f"env allowlist: {len(ALLOWED)} names allowed ({summary})")
    print(f"scanned {result.files} Rust files (tests and #[cfg(test)] excluded): "
          f"{result.reads} reads, {result.allowed_reads} allowed, "
          f"{len(result.dev_only)} development-only (forbidden)")
    print(f"development-only names refused everywhere outside tests: {len(DEV_ONLY)} "
          f"(#3244)")
    print(f"grandfathered debt: {sum(result.debt.values())} reads in "
          f"{len({key[0] for key in result.debt})} files ({baseline_path.name}, #3242-#3246)")
    if violations:
        print(f"\nviolations ({len(violations)}):")
        for line in violations:
            print(f"  {line}")
        print("\nThe environment is not a settings store: credentials go to Vault, "
              "user choices to Settings, endpoints to the installer-generated stack "
              "config, everything else to a code constant (AGENTS.md, #3241).")
    if stale:
        print(f"\nstale baseline rows ({len(stale)}) — run --prune:")
        for line in stale:
            print(f"  {line}")
    print()
    if violations:
        print(f"env allowlist: FAIL ({len(violations)} violation(s))")
        return 1
    print("env allowlist: OK" if check else "env allowlist: OK (report only)")
    return 0


def _run_child(root: Path, baseline: Path) -> tuple[int, str]:
    proc = subprocess.run(
        [sys.executable, str(Path(__file__).resolve()), "--check",
         "--root", str(root), "--baseline", str(baseline)],
        capture_output=True, text=True, timeout=120)
    return proc.returncode, proc.stdout + proc.stderr


def self_test() -> int:
    """Plant reads in a temporary tree; assert the check passes and fails."""
    checked: list[tuple[str, bool]] = []
    failures: list[str] = []

    def expect(label: str, root: Path, baseline: Path, code: int, needle: str = "") -> None:
        actual, output = _run_child(root, baseline)
        ok = actual == code and needle in output
        checked.append((label, ok))
        if not ok:
            failures.append(f"{label}: wanted exit {code} and {needle!r}, got {actual}\n{output}")

    with tempfile.TemporaryDirectory(prefix="env-allowlist-") as tmp:
        base = Path(tmp)
        (base / "botserver" / "src").mkdir(parents=True)
        (base / "botserver" / "tests").mkdir(parents=True)
        baseline = base / "scripts" / "env_allowlist_baseline.txt"
        baseline.parent.mkdir(parents=True)
        baseline.write_text("# no debt\n", encoding="utf-8")
        source = base / "botserver" / "src" / "boot.rs"

        source.write_text('pub fn a() { let _ = std::env::var("VAULT_ADDR"); }\n'
                          'pub fn b() { let _ = env::var("GB_SHOULD_FAIL"); }\n', encoding="utf-8")
        expect("new read fails", base, baseline, 1, "GB_SHOULD_FAIL")
        expect("violation names file:line", base, baseline, 1, "boot.rs:2")

        source.write_text('pub fn a() { let _ = std::env::var("VAULT_ADDR"); }\n', encoding="utf-8")
        expect("allowlisted read passes", base, baseline, 0, "env allowlist: OK")

        # A read whose name is an identifier hides the literal names from the
        # check; it must be refused unless the file is a documented delegate.
        source.write_text('pub fn a(name: &str) { let _ = std::env::var_os(name); }\n',
                          encoding="utf-8")
        expect("a non-literal read fails", base, baseline, 1, "env allowlist: FAIL")

        source.write_text('pub fn a() { let _ = std::env::var("VAULT_ADDR"); }\n'
                          '#[cfg(test)]\nmod t { fn f() { let _ = std::env::var("GB_X"); } }\n',
                          encoding="utf-8")
        expect("#[cfg(test)] is exempt", base, baseline, 0)

        (base / "botserver" / "tests" / "it.rs").write_text(
            'fn f() { let _ = std::env::var("GB_X"); }\n', encoding="utf-8")
        expect("tests/ is exempt", base, baseline, 0)

        source.write_text('const KNOB: &str = "GB_LEGACY_KNOB";\n'
                          "pub fn a() { let _ = std::env::var(KNOB); }\n", encoding="utf-8")
        baseline.write_text("botserver/src/boot.rs|GB_LEGACY_KNOB|1\n", encoding="utf-8")
        expect("baselined read passes (const resolved)", base, baseline, 0, "debt: 1 reads")

        source.write_text('const KNOB: &str = "GB_LEGACY_KNOB";\n'
                          "pub fn a() { let _ = std::env::var(KNOB); }\n"
                          "pub fn b() { let _ = std::env::var(KNOB); }\n", encoding="utf-8")
        expect("a raised count fails", base, baseline, 1, "count 2 > baseline 1")

        source.write_text('#![cfg(test)]\n'
                          'pub fn a() { let _ = std::env::var("GB_OPENBAO_REHEARSAL"); }\n',
                          encoding="utf-8")
        expect("a #![cfg(test)] file is test code", base, baseline, 0)

        source.write_text('pub fn a() { let _ = std::env::var("EVAL_LLM_URL"); }\n',
                          encoding="utf-8")
        baseline.write_text("botserver/src/boot.rs|EVAL_LLM_URL|1\n", encoding="utf-8")
        expect("a development-only read fails even when baselined", base, baseline, 1,
               "development-only name")

    for detail in failures:
        print(f"self-test FAIL: {detail}\n", file=sys.stderr)
    print(f"self-test: {sum(1 for _l, ok in checked if ok)}/{len(checked)} cases behaved as expected")
    return 1 if failures else 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Guard the environment-variable allowlist (#3247).")
    parser.add_argument("--check", action="store_true", help="exit 1 on a read outside the allowlist")
    parser.add_argument("--prune", action="store_true", help="rewrite the baseline from the tree")
    parser.add_argument("--self-test", action="store_true", help="prove the guard fails on a new read")
    parser.add_argument("--root", help="tree to scan (default: the repository)")
    parser.add_argument("--baseline", help="debt baseline (default: scripts/env_allowlist_baseline.txt)")
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    root = Path(args.root).resolve() if args.root else ROOT
    baseline = Path(args.baseline) if args.baseline else root / BASELINE_REL
    return run(root, baseline, args.check, args.prune)


if __name__ == "__main__":
    sys.exit(main())
