#!/usr/bin/env python3
"""Static release-proof check for #3244 development environment macros.

This is intentionally narrow: it does not expand the allowlist or infer Rust
semantics. It verifies the source contract that every macro in botlib's
development-only reader has a debug-only environment read and a release branch
that supplies no environment value.
"""
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "botlib" / "src" / "dev_env.rs"
MACROS = ("dev_env_value", "dev_env_truthy", "dev_env_present")


def main() -> int:
    text = SOURCE.read_text(encoding="utf-8")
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
    if problems:
        for problem in problems:
            print(f"dev-env release proof: {problem}")
        return 1
    print("dev-env release proof: 3 macros retain debug-only reads and release-disabled branches")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
