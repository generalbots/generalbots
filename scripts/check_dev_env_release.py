#!/usr/bin/env python3
"""Static release-proof check for #3244 development environment macros.

This is intentionally narrow: it does not expand the allowlist or infer Rust
semantics. It verifies the source contract that every macro in botlib's
development-only reader has a debug-only environment read and a release branch
that supplies no environment value.
"""
import ast
from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "botlib" / "src" / "dev_env.rs"
MACROS = ("dev_env_value", "dev_env_truthy", "dev_env_present")
RAW_READ = re.compile(r"\b(?:std::env|env)::var(?:_os)?\s*\(\s*\"([^\"]+)\"")


def canonical_dev_only() -> set[str]:
    """Load DEV_ONLY from the canonical allowlist, avoiding list drift."""
    allowlist = ast.parse((ROOT / "scripts" / "env_allowlist.py").read_text(encoding="utf-8"))
    for node in ast.walk(allowlist):
        targets = node.targets if isinstance(node, ast.Assign) else [node.target] if isinstance(node, ast.AnnAssign) else []
        if targets and any(isinstance(target, ast.Name) and target.id == "DEV_ONLY" for target in targets):
            call = node.value
            if isinstance(call, ast.Call) and isinstance(call.args[0], ast.Set):
                return {value.value for value in call.args[0].elts if isinstance(value, ast.Constant)}
    raise RuntimeError("could not load DEV_ONLY from scripts/env_allowlist.py")


def main() -> int:
    text = SOURCE.read_text(encoding="utf-8")
    dev_only = canonical_dev_only()
    problems: list[str] = []
    for macro in MACROS:
        start = text.find(f"macro_rules! {macro}")
        if start < 0:
            problems.append(f"missing macro_rules! {macro}")
            continue
        end = text.find("macro_rules!", start + 1)
        body = text[start:] if end < 0 else text[start:end]
        if "#[cfg(debug_assertions)]" not in body:
            problems.append(f"{macro}: missing debug-only branch")
        if "std::env::var" not in body:
            problems.append(f"{macro}: missing environment read in debug branch")
        if "#[cfg(not(debug_assertions))]" not in body:
            problems.append(f"{macro}: missing release branch")
        if "Option::None" not in body:
            problems.append(f"{macro}: release branch does not supply None")
    for base in (ROOT / "botlib", ROOT / "botserver", ROOT / "botapp"):
        for path in base.rglob("*.rs"):
            if path == SOURCE or any(part in {"tests", "test"} for part in path.parts):
                continue
            if path.name.endswith(("_test.rs", "_tests.rs", "tests.rs")):
                continue
            source = path.read_text(encoding="utf-8", errors="replace")
            if re.search(r"^\s*#!\[cfg\(\s*test\s*\)\]", source, re.MULTILINE):
                continue
            for match in RAW_READ.finditer(source):
                if match.group(1) in dev_only:
                    problems.append(
                        f"raw production read of {match.group(1)} in {path.relative_to(ROOT)}"
                    )
    if problems:
        for problem in problems:
            print(f"dev-env release proof: {problem}")
        return 1
    print("dev-env release proof: 3 macros retain debug-only reads and release-disabled branches")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
