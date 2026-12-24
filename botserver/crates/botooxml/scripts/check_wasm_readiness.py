#!/usr/bin/env python3
"""Static WASM compile-readiness checks for botooxml (R07 #4711).

This script intentionally needs only Python's standard library and never runs
cargo or rustc. It verifies the dependency feature contract, lib-only manifest
shape, target gating of the WASM ABI module and normal crate-root exports, and
production source hygiene that can be checked before CI has a wasm32 target.
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path


SCRIPT = Path(__file__).resolve()
CRATE = SCRIPT.parents[1]
ROOT = next(
    path
    for path in CRATE.parents
    if (path / "Cargo.toml").is_file() and (path / "Cargo.lock").is_file()
)
SRC = CRATE / "src"


def fail(message: str) -> None:
    raise SystemExit(f"wasm-readiness: FAIL: {message}")


def load_toml(path: Path) -> dict:
    try:
        return tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        fail(f"cannot parse {path}: {error}")


def resolve_lock_package(packages: dict, spec: str) -> dict:
    parts = spec.split()
    name = parts[0]
    version = parts[1] if len(parts) > 1 else None
    candidates = packages.get(name, [])
    if version is not None:
        candidates = [entry for entry in candidates if entry.get("version") == version]
    if len(candidates) != 1:
        fail(f"cannot resolve locked dependency {spec!r} ({len(candidates)} matches)")
    return candidates[0]


REQUIRED_WASM_EXPORTS = (
    "gb_bridge_protocol_version",
    "gb_alloc",
    "gb_free",
    "gb_process",
    "gb_display_list_digest",
    "gb_reset",
)
OPTIONAL_WASM_EXPORTS: tuple[str, ...] = ()


def check_manifest_contract() -> tuple[str, list[str]]:
    root_manifest = load_toml(ROOT / "Cargo.toml")
    crate_manifest = load_toml(CRATE / "Cargo.toml")

    workspace_deps = root_manifest.get("workspace", {}).get("dependencies", {})
    workspace_flate2 = workspace_deps.get("flate2")
    if not isinstance(workspace_flate2, dict):
        fail("workspace.dependencies.flate2 must be a pinned table, not a version string")
    if workspace_flate2.get("version") != "1.0":
        fail("workspace flate2 must keep the 1.0 requirement pinned by Cargo.lock")
    if workspace_flate2.get("default-features") is not False:
        fail("workspace flate2 must set default-features = false")
    if workspace_flate2.get("features") != ["miniz_oxide"]:
        fail(
            "workspace flate2 must enable only the explicit pure-Rust "
            "`miniz_oxide` backend"
        )

    crate_deps = crate_manifest.get("dependencies", {})
    if set(crate_deps) != {"flate2"}:
        fail(f"botooxml production dependencies must be only flate2, found {sorted(crate_deps)}")
    crate_flate2 = crate_deps["flate2"]
    if crate_flate2.get("workspace") is not True:
        fail("botooxml flate2 must inherit the workspace pure-Rust pin")
    if crate_flate2.get("features") != ["miniz_oxide"]:
        fail("botooxml flate2 must explicitly request the miniz_oxide feature")
    if any(key == "target" or key.startswith("target.") for key in crate_manifest):
        fail("botooxml must not have target-specific dependency tables")
    if crate_manifest.get("features", {}).get("default", []) != []:
        fail("botooxml default feature set must stay empty for the lib-only wasm build")
    crate_types = crate_manifest.get("lib", {}).get("crate-type", ["rlib"])
    if list(crate_types) != ["rlib", "cdylib"]:
        fail("botooxml lib crate-type must be exactly ['rlib', 'cdylib'] for normal lib + wasm ABI")
    if not (SRC / "wasm.rs").is_file():
        fail("cdylib crate type requires the target-gated src/wasm.rs ABI module")

    lock = load_toml(ROOT / "Cargo.lock")
    package_list = lock.get("package", [])
    by_name: dict[str, list[dict]] = {}
    for package in package_list:
        by_name.setdefault(package.get("name", ""), []).append(package)

    botooxml = by_name.get("botooxml", [])
    if len(botooxml) != 1:
        fail(f"expected one locked botooxml package, found {len(botooxml)}")
    if list(botooxml[0].get("dependencies", [])) != ["flate2"]:
        fail(
            "locked botooxml dependencies must be exactly ['flate2'], "
            f"found {botooxml[0].get('dependencies', [])}"
        )

    reachable: dict[str, dict] = {}
    pending = [botooxml[0]]
    while pending:
        package = pending.pop()
        key = f"{package.get('name')} {package.get('version')}"
        if key in reachable:
            continue
        reachable[key] = package
        for spec in package.get("dependencies", []):
            pending.append(resolve_lock_package(by_name, spec))

    reachable_names = {package.get("name", "") for package in reachable.values()}
    for required in ("botooxml", "flate2", "crc32fast", "miniz_oxide"):
        if required not in reachable_names:
            fail(f"locked botooxml graph is missing required pure-Rust package {required}")
    forbidden_prefixes = (
        "libz-sys",
        "libz-ng-sys",
        "libz-rs-sys",
        "wasm-bindgen",
        "zlib-sys",
    )
    for name in sorted(reachable_names):
        if any(name.startswith(prefix) for prefix in forbidden_prefixes):
            fail(f"locked botooxml graph reaches forbidden native/bridge package {name}")

    return str(CRATE.relative_to(ROOT)), sorted(reachable_names)


def is_production_source(path: Path) -> bool:
    name = path.name
    return name != "tests.rs" and not name.endswith("_tests.rs")


def check_sources() -> tuple[int, list[str]]:
    all_rs = sorted(SRC.rglob("*.rs"))
    if not all_rs:
        fail("no Rust sources found")
    for path in all_rs:
        lines = len(path.read_text(encoding="utf-8").splitlines())
        if lines > 450:
            fail(f"{path.relative_to(CRATE)} has {lines} lines (> 450)")

    lib_path = SRC / "lib.rs"
    lib_source = lib_path.read_text(encoding="utf-8")
    wasm_gate = "#[cfg(target_arch = \"wasm32\")]\npub mod wasm;"
    if wasm_gate not in lib_source:
        fail("lib.rs must gate the WASM ABI module with cfg(target_arch = 'wasm32')")
    if "#[cfg(not(target_arch = \"wasm32\"))]" in lib_source:
        fail("crate-root exports must not be disabled on non-wasm targets")

    pending_cfg: str | None = None
    exports: list[str] = []
    for raw in lib_source.splitlines():
        line = raw.strip()
        if not line or line.startswith("//"):
            continue
        if line.startswith("#["):
            if line.startswith("#[cfg("):
                pending_cfg = line
            continue
        if line.startswith("pub mod ") or line.startswith("pub use "):
            if pending_cfg is not None:
                if pending_cfg != "#[cfg(target_arch = \"wasm32\")]" or line != "pub mod wasm;":
                    fail(f"crate-root export has an unexpected target gate: {pending_cfg} {line}")
            exports.append(line)
        pending_cfg = None
    for required in (
        "pub mod bridge;",
        "pub mod compare;",
        "pub mod display_list;",
        "pub mod edit;",
        "pub mod error;",
        "pub mod fixture;",
        "pub mod format;",
        "pub mod gantt;",
        "pub mod input;",
        "pub mod limits;",
        "pub mod opc;",
        "pub mod pagination;",
        "pub mod report;",
        "pub mod scene;",
        "pub mod sha256;",
        "pub mod text;",
        "pub mod transaction;",
        "pub mod units;",
        "pub mod verify;",
        "pub mod viewport;",
        "pub mod xml;",
        "pub mod zip;",
    ):
        if required not in exports:
            fail(f"missing normal ungated crate-root export {required}")

    host_api = re.compile(r"\bstd::(?:fs|net|process|env|thread|os|time)\b")
    host_crate = re.compile(r"\b(?:libc|mio|socket2|winapi|windows_sys|wasm_bindgen)\b")
    unsafe_or_native = re.compile(r"\bunsafe\s*\{|\bextern\s+\"C\"|#\[link\b")
    item_start = (
        "mod ",
        "pub mod ",
        "fn ",
        "pub fn ",
        "impl",
        "use ",
        "pub use ",
        "struct ",
        "pub struct ",
        "enum ",
        "pub enum ",
        "const ",
        "pub const ",
        "type ",
        "pub type ",
    )
    wasm_cfg_count = 0
    wasm_exports: list[str] = []
    production = [path for path in all_rs if is_production_source(path)]
    for path in production:
        text = path.read_text(encoding="utf-8")
        relative = path.relative_to(CRATE)
        is_wasm_abi = path.name == "wasm.rs"
        for label, pattern in (
            ("host-only std API", host_api),
            ("native/bridge crate token", host_crate),
        ):
            match = pattern.search(text)
            if match:
                fail(f"{relative}: forbidden {label} {match.group(0)!r}")
        if is_wasm_abi:
            exports_found = re.findall(r'pub extern "C" fn (gb_[a-z_]+)', text)
            for required in REQUIRED_WASM_EXPORTS:
                if required not in exports_found:
                    fail(f"src/wasm.rs is missing bounded ABI export {required}")
            known_exports = REQUIRED_WASM_EXPORTS + OPTIONAL_WASM_EXPORTS
            unknown = sorted(export for export in exports_found if export not in known_exports)
            if unknown:
                fail(f"src/wasm.rs has unexpected bounded ABI export(s): {', '.join(unknown)}")
            if "#[link" in text:
                fail("src/wasm.rs must not declare native linker bindings")
            wasm_exports = sorted(exports_found)
        else:
            match = unsafe_or_native.search(text)
            if match:
                fail(f"{relative}: unsafe/native linkage is only allowed in gated src/wasm.rs")
        lines = text.splitlines()
        for index, line in enumerate(lines):
            if "target_arch" not in line or "wasm32" not in line:
                continue
            wasm_cfg_count += 1
            next_index = index + 1
            while next_index < len(lines):
                candidate = lines[next_index].strip()
                if candidate and not candidate.startswith("#[") and not candidate.startswith("//"):
                    break
                next_index += 1
            if next_index >= len(lines) or not lines[next_index].strip().startswith(item_start):
                fail(f"{relative}:{index + 1}: target_arch=wasm32 gate is not attached to an item")
    if wasm_cfg_count != 1:
        fail(f"expected exactly one cfg(target_arch = 'wasm32') item gate in production, found {wasm_cfg_count}")
    return wasm_cfg_count, wasm_exports


def check_ci_workflow() -> None:
    workflow = ROOT / ".github" / "workflows" / "ci.yml"
    try:
        lines = workflow.read_text(encoding="utf-8").splitlines()
    except OSError as error:
        fail(f"cannot read CI workflow {workflow}: {error}")
    for trigger in ("  push:", "  pull_request:", "  workflow_dispatch:"):
        if trigger not in lines:
            fail(f"CI workflow is missing trigger {trigger.strip()}")
    job_id = "botooxml-wasm"
    start = next((i for i, line in enumerate(lines) if line == f"  {job_id}:"), None)
    if start is None:
        fail(f"CI workflow is missing the {job_id} job")
    end = len(lines)
    job_header = re.compile(r"^  [A-Za-z0-9_-]+:\s*$")
    for index in range(start + 1, len(lines)):
        if job_header.match(lines[index]):
            end = index
            break
    block = "\n".join(lines[start:end])
    for required in (
        "if: ${{ github.server_url == 'https://github.com' }}",
        "cache-scope: botooxml-wasm",
        "rustup target add wasm32-unknown-unknown",
        "cargo check --locked -p botooxml --target wasm32-unknown-unknown --no-default-features --lib",
        "cargo build --locked -p botooxml --target wasm32-unknown-unknown --no-default-features --lib --release",
        "node botserver/crates/botooxml/scripts/wasm_runtime_smoke.mjs target/wasm32-unknown-unknown/release/botooxml.wasm",
        "node botui/ui/suite/tests/issue_4711_botooxml_bridge_offline.js",
        "node botui/ui/suite/tests/issue_4711_botooxml_worker_offline.js",
        "node botui/ui/suite/tests/issue_4711_botooxml_reset_offline.js",
        "node botserver/crates/botooxml/scripts/wasm_browser_smoke.mjs",
        "google-chrome --headless=new",
        "python3 botserver/crates/botooxml/scripts/check_wasm_readiness.py",
    ):
        if required not in block:
            fail(f"CI job {job_id!r} is missing required pattern: {required}")
    for script in ("wasm_runtime_smoke.mjs", "wasm_browser_smoke.mjs", "wasm_browser_smoke_page.js"):
        if not (CRATE / "scripts" / script).is_file():
            fail(f"missing WASM runtime proof script {script}")
    if "continue-on-error: true" in block:
        fail(f"CI job {job_id!r} must be blocking, not continue-on-error")


def main() -> int:
    crate_path, graph = check_manifest_contract()
    wasm_cfg_count, wasm_exports = check_sources()
    check_ci_workflow()
    print("wasm-readiness: OK")
    print(f"- crate: {crate_path}")
    print("- workspace flate2: default-features = false, features = [\"miniz_oxide\"]")
    print("- botooxml dependencies: flate2 only; default features: []; lib rlib+cdylib")
    print(f"- locked package candidates from botooxml (pure Rust only): {', '.join(graph)}")
    print("- root lib exports: normal modules ungated; only wasm module is cfg-gated")
    print(f"- wasm cfg item gates: {wasm_cfg_count}; ABI exports: {', '.join(wasm_exports)}")
    print("- CI workflow: botooxml-wasm installs wasm32-unknown-unknown, checks and builds the release cdylib, runs the offline bridge/worker tests and the Node plus headless-Chrome Worker runtime smoke proofs")
    print("- unsafe/native linkage confined to gated src/wasm.rs; no host-only std APIs")
    print("- all crate .rs files are <= 450 lines")
    return 0


if __name__ == "__main__":
    sys.exit(main())
