"use strict";

function isProductionSource(pathModule, filePath) {
  const name = pathModule.basename(filePath);
  return name !== "tests.rs" && !name.endsWith("_tests.rs");
}

function findRustFiles(ctx, dir) {
  const { fs, path } = ctx;
  const results = [];
  function walk(current) {
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) {
        walk(full);
      } else if (entry.isFile() && entry.name.endsWith(".rs")) {
        results.push(full);
      }
    }
  }
  walk(dir);
  return results.sort();
}

function checkSources(ctx) {
  const { fs, path, CRATE, SRC, fail, relativePath, splitLines, REQUIRED_WASM_EXPORTS, OPTIONAL_WASM_EXPORTS } = ctx;
  const allRs = findRustFiles(ctx, SRC);
  if (allRs.length === 0) {
    fail("no Rust sources found");
  }
  for (const filePath of allRs) {
    const lines = splitLines(fs.readFileSync(filePath, "utf8")).length;
    if (lines > 450) {
      fail(`${relativePath(CRATE, filePath)} has ${lines} lines (> 450)`);
    }
  }

  const libPath = path.join(SRC, "lib.rs");
  let libSource;
  try {
    libSource = fs.readFileSync(libPath, "utf8");
  } catch (error) {
    fail(`cannot read ${libPath}: ${error.message}`);
  }
  const wasmGate = "#[cfg(target_arch = \"wasm32\")]\npub mod wasm;";
  if (!libSource.includes(wasmGate)) {
    fail("lib.rs must gate the WASM ABI module with cfg(target_arch = 'wasm32')");
  }
  if (libSource.includes("#[cfg(not(target_arch = \"wasm32\"))]")) {
    fail("crate-root exports must not be disabled on non-wasm targets");
  }

  let pendingCfg = null;
  const exports = [];
  for (const raw of splitLines(libSource)) {
    const line = raw.trim();
    if (!line || line.startsWith("//")) continue;
    if (line.startsWith("#[")) {
      if (line.startsWith("#[cfg(")) pendingCfg = line;
      continue;
    }
    if (line.startsWith("pub mod ") || line.startsWith("pub use ")) {
      if (pendingCfg !== null) {
        if (
          pendingCfg !== "#[cfg(target_arch = \"wasm32\")]" ||
          line !== "pub mod wasm;"
        ) {
          fail(`crate-root export has an unexpected target gate: ${pendingCfg} ${line}`);
        }
      }
      exports.push(line);
    }
    pendingCfg = null;
  }
  for (const required of [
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
  ]) {
    if (!exports.includes(required)) {
      fail(`missing normal ungated crate-root export ${required}`);
    }
  }

  const hostApi = /\bstd::(?:fs|net|process|env|thread|os|time)\b/;
  const hostCrate = /\b(?:libc|mio|socket2|winapi|windows_sys|wasm_bindgen)\b/;
  const unsafeOrNative = /\bunsafe\s*\{|\bextern\s+"C"|#\[link\b/;
  const itemStart = [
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
  ];
  let wasmCfgCount = 0;
  let wasmExports = [];
  const production = allRs.filter((filePath) => isProductionSource(path, filePath));
  for (const filePath of production) {
    const text = fs.readFileSync(filePath, "utf8");
    const relative = relativePath(CRATE, filePath);
    const isWasmAbi = path.basename(filePath) === "wasm.rs";
    for (const [label, pattern] of [
      ["host-only std API", hostApi],
      ["native/bridge crate token", hostCrate],
    ]) {
      const match = pattern.exec(text);
      if (match) {
        fail(`${relative}: forbidden ${label} '${match[0]}'`);
      }
    }
    if (isWasmAbi) {
      const exportRegex = /pub (?:unsafe )?extern "C" fn (gb_[a-z_]+)/g;
      const exportsFound = [];
      let exportMatch;
      while ((exportMatch = exportRegex.exec(text)) !== null) {
        exportsFound.push(exportMatch[1]);
      }
      for (const required of REQUIRED_WASM_EXPORTS) {
        if (!exportsFound.includes(required)) {
          fail(`src/wasm.rs is missing bounded ABI export ${required}`);
        }
      }
      const knownExports = REQUIRED_WASM_EXPORTS.concat(OPTIONAL_WASM_EXPORTS);
      const unknown = exportsFound
        .filter((entry) => !knownExports.includes(entry))
        .sort();
      if (unknown.length > 0) {
        fail(`src/wasm.rs has unexpected bounded ABI export(s): ${unknown.join(", ")}`);
      }
      if (text.includes("#[link")) {
        fail("src/wasm.rs must not declare native linker bindings");
      }
      wasmExports = exportsFound.slice().sort();
    } else if (unsafeOrNative.exec(text)) {
      fail(`${relative}: unsafe/native linkage is only allowed in gated src/wasm.rs`);
    }
    const lines = splitLines(text);
    for (let lineIndex = 0; lineIndex < lines.length; lineIndex += 1) {
      const line = lines[lineIndex];
      if (!line.includes("target_arch") || !line.includes("wasm32")) continue;
      wasmCfgCount += 1;
      let nextIndex = lineIndex + 1;
      while (nextIndex < lines.length) {
        const candidate = lines[nextIndex].trim();
        if (candidate && !candidate.startsWith("#[") && !candidate.startsWith("//")) break;
        nextIndex += 1;
      }
      if (
        nextIndex >= lines.length ||
        !itemStart.some((prefix) => lines[nextIndex].trim().startsWith(prefix))
      ) {
        fail(`${relative}:${lineIndex + 1}: target_arch=wasm32 gate is not attached to an item`);
      }
    }
  }
  if (wasmCfgCount !== 1) {
    fail(
      "expected exactly one cfg(target_arch = 'wasm32') item gate in production, " +
      `found ${wasmCfgCount}`,
    );
  }
  return [wasmCfgCount, wasmExports];
}

function checkCiWorkflow(ctx) {
  const { fs, path, ROOT, CRATE, fail, isFile, splitLines } = ctx;
  const workflow = path.join(ROOT, ".github", "workflows", "ci.yml");
  let text;
  try {
    text = fs.readFileSync(workflow, "utf8");
  } catch (error) {
    fail(`cannot read CI workflow ${workflow}: ${error.message}`);
  }
  const lines = splitLines(text);
  for (const trigger of ["  push:", "  pull_request:", "  workflow_dispatch:"]) {
    if (!lines.includes(trigger)) {
      fail(`CI workflow is missing trigger ${trigger.trim()}`);
    }
  }
  const jobId = "botooxml-wasm";
  const start = lines.findIndex((line) => line === `  ${jobId}:`);
  if (start === -1) {
    fail(`CI workflow is missing the ${jobId} job`);
  }
  let end = lines.length;
  const jobHeader = /^  [A-Za-z0-9_-]+:\s*$/;
  for (let index = start + 1; index < lines.length; index += 1) {
    if (jobHeader.test(lines[index])) {
      end = index;
      break;
    }
  }
  const block = lines.slice(start, end).join("\n");
  for (const required of [
    "if: ${{ github.server_url == 'https://github.com' }}",
    "cache-scope: botooxml-wasm",
    "rustup target add wasm32-unknown-unknown",
    "cargo check --locked -p botooxml --target wasm32-unknown-unknown --no-default-features --lib",
    "cargo build --locked -p botooxml --target wasm32-unknown-unknown --no-default-features --lib --release",
    "node botserver/crates/botooxml/scripts/wasm_runtime_smoke.js target/wasm32-unknown-unknown/release/botooxml.wasm",
    "cargo test --locked -p botooxml --lib bridge",
    "node botui/ui/suite/tests/issue_4711_botooxml_bridge_offline.js",
    "node botui/ui/suite/tests/issue_4711_botooxml_worker_offline.js",
    "node botui/ui/suite/tests/issue_4711_botooxml_reset_offline.js",
    "node botserver/crates/botooxml/scripts/wasm_browser_smoke.js",
    "google-chrome --headless=new",
    "node botserver/crates/botooxml/scripts/check_wasm_readiness.js",
  ]) {
    if (!block.includes(required)) {
      fail(`CI job ${JSON.stringify(jobId)} is missing required pattern: ${required}`);
    }
  }
  for (const script of [
    "wasm_runtime_smoke.js",
    "wasm_browser_smoke.js",
    "wasm_browser_smoke_page.js",
    "wasm_app_shell_smoke_page.js",
  ]) {
    if (!isFile(path.join(CRATE, "scripts", script))) {
      fail(`missing WASM runtime proof script ${script}`);
    }
  }
  const docsHtml = path.join(ROOT, "botui", "ui", "suite", "docs", "docs.html");
  let docsSource;
  try {
    docsSource = fs.readFileSync(docsHtml, "utf8");
  } catch (error) {
    fail(`cannot read Docs shell ${docsHtml}: ${error}`);
  }
  for (const required of [
    "office-botooxml-bridge-codec.js",
    "office-botooxml-bridge.js",
    "office-botooxml-worker-transport.js",
    "office-botooxml-docs-host.js",
  ]) {
    if (!docsSource.includes(required)) {
      fail(`Docs shell is missing botooxml host asset ${required}`);
    }
  }
  const hostJs = path.join(ROOT, "botui", "ui", "suite", "js", "office-botooxml-docs-host.js");
  let hostSource;
  try {
    hostSource = fs.readFileSync(hostJs, "utf8");
  } catch (error) {
    fail(`cannot read Docs botooxml host ${hostJs}: ${error}`);
  }
  for (const required of ["GB_BOTOOXML_WASM_URL", "gb-botooxml-wasm-url", "worker-unavailable"]) {
    if (!hostSource.includes(required)) {
      fail(`Docs botooxml host is missing feature-detect/fail-closed token ${required}`);
    }
  }
  if (block.includes("continue-on-error: true")) {
    fail(`CI job ${JSON.stringify(jobId)} must be blocking, not continue-on-error`);
  }
}

module.exports = { checkSources, checkCiWorkflow };
