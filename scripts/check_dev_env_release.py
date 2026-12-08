#!/usr/bin/env python3
"""Static release-proof check for #3244 development environment macros.

This is intentionally narrow: it does not expand the allowlist or infer Rust
semantics. It verifies the source contract that every macro in botlib's
development-only reader has a debug-only environment read and a release branch
that supplies no environment value.
"""
from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "botlib" / "src" / "dev_env.rs"
MACROS = ("dev_env_value", "dev_env_truthy", "dev_env_present")
DEV_ONLY = (
    "AGENT_ALLOW_UNREGISTERED_IDENTITIES", "ALLOW_REMOTE_SPEECH", "CI_CD_ENABLED",
    "EVAL_LLM_KEY", "EVAL_LLM_MODEL", "EVAL_LLM_URL", "GBO_SKIP_DIRECTORY_WAIT",
    "GBO_SKIP_LOCAL_DIRECTORY", "GB_ALLOW_LAN", "GB_ALLOW_SAMPLEDATA", "GB_FS_ALLOW_ANY",
    "GB_OPENBAO_REHEARSAL", "GB_OPENBAO_REHEARSAL_PORT", "GB_SPLASH_PREVIEW",
    "GB_WIZARD_DEBUG", "SKIP_LLM_SERVER", "VIBE_INCUS_FORCE_UNAVAILABLE", "VIDEO_PREVIEW_DIR",
    "GB_CLAUDE_LIVE_VM", "GB_CODEX_LIVE_VM", "GB_DIRECTORY_URL", "GB_DUPLEX_LIVE_VM",
)
RAW_READ = re.compile(r"\b(?:std::env|env)::var(?:_os)?\s*\(\s*\"([^\"]+)\"")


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
                if match.group(1) in DEV_ONLY:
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
