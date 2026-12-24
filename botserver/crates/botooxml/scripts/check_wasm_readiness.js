#!/usr/bin/env node
"use strict";

/*
 * Static WASM compile-readiness checks for botooxml (R07 #4711).
 *
 * This script intentionally needs only Node's standard library and never runs
 * cargo or rustc. It verifies the dependency feature contract, lib-only
 * manifest shape, target gating of the WASM ABI module and normal crate-root
 * exports, and production source hygiene that can be checked before CI has a
 * wasm32 target.
 */

const fs = require("node:fs");
const path = require("node:path");

const SCRIPT = fs.realpathSync(__filename);
const CRATE = path.dirname(path.dirname(SCRIPT));
const ROOT = findRepoRoot(CRATE);
const SRC = path.join(CRATE, "src");

function findRepoRoot(start) {
  let current = start;
  while (true) {
    if (
      isFile(path.join(current, "Cargo.toml")) &&
      isFile(path.join(current, "Cargo.lock"))
    ) {
      return current;
    }
    const parent = path.dirname(current);
    if (parent === current) {
      throw new Error(`cannot locate repository root above ${start}`);
    }
    current = parent;
  }
}

function fail(message) {
  process.stderr.write(`wasm-readiness: FAIL: ${message}\n`);
  process.exit(1);
}

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function isFile(filePath) {
  try {
    return fs.statSync(filePath).isFile();
  } catch (_) {
    return false;
  }
}

function relativePath(base, target) {
  return path.relative(base, target).split(path.sep).join("/");
}

function splitLines(text) {
  if (text.length === 0) return [];
  const lines = text.split(/\r\n|\r|\n/);
  if (lines[lines.length - 1] === "") lines.pop();
  return lines;
}

function arraysEqual(left, right) {
  return (
    Array.isArray(left) &&
    Array.isArray(right) &&
    left.length === right.length &&
    left.every((value, index) => value === right[index])
  );
}

function parseToml(text) {
  let index = 0;
  const length = text.length;
  const root = {};
  let current = root;

  if (text.charCodeAt(0) === 0xfeff) index = 1;

  function parseError(message) {
    throw new Error(`TOML parse error at offset ${index}: ${message}`);
  }

  function startsWith(token) {
    return text.startsWith(token, index);
  }

  function skipInlineWhitespace() {
    while (index < length && (text[index] === " " || text[index] === "\t")) {
      index += 1;
    }
  }

  function skipComment() {
    if (text[index] === "#") {
      while (index < length && text[index] !== "\n") index += 1;
    }
  }

  function skipWhitespaceAndComments() {
    while (index < length) {
      const ch = text[index];
      if (ch === " " || ch === "\t" || ch === "\r" || ch === "\n") {
        index += 1;
        continue;
      }
      if (ch === "#") {
        skipComment();
        continue;
      }
      break;
    }
  }

  function expectLineEnd() {
    skipInlineWhitespace();
    skipComment();
    if (index >= length) return;
    if (text[index] === "\r") {
      if (text[index + 1] !== "\n") parseError("bare carriage return");
      index += 1;
    }
    if (text[index] === "\n") {
      index += 1;
      return;
    }
    parseError(`unexpected character ${JSON.stringify(text[index])}`);
  }

  function parseUnicodeEscape(width) {
    const hex = text.slice(index, index + width);
    if (hex.length !== width || !/^[0-9A-Fa-f]+$/.test(hex)) {
      parseError("invalid unicode escape");
    }
    index += width;
    const codePoint = Number.parseInt(hex, 16);
    try {
      return String.fromCodePoint(codePoint);
    } catch (_) {
      parseError("invalid unicode code point");
    }
  }

  function parseBasicString() {
    if (text[index] !== '"') parseError("expected basic string");
    index += 1;
    let out = "";
    while (index < length) {
      const ch = text[index];
      if (ch === '"') {
        index += 1;
        return out;
      }
      if (ch === "\n" || ch === "\r") parseError("newline in basic string");
      if (ch === "\\") {
        index += 1;
        if (index >= length) parseError("unterminated escape");
        const escape = text[index];
        index += 1;
        switch (escape) {
          case "b": out += "\b"; break;
          case "t": out += "\t"; break;
          case "n": out += "\n"; break;
          case "f": out += "\f"; break;
          case "r": out += "\r"; break;
          case '"': out += '"'; break;
          case "\\": out += "\\"; break;
          case "u": out += parseUnicodeEscape(4); break;
          case "U": out += parseUnicodeEscape(8); break;
          default: parseError(`invalid escape \\${escape}`);
        }
        continue;
      }
      out += ch;
      index += 1;
    }
    parseError("unterminated basic string");
  }

  function parseLiteralString() {
    if (text[index] !== "'") parseError("expected literal string");
    index += 1;
    const start = index;
    while (index < length && text[index] !== "'") {
      if (text[index] === "\n" || text[index] === "\r") {
        parseError("newline in literal string");
      }
      index += 1;
    }
    if (index >= length) parseError("unterminated literal string");
    const value = text.slice(start, index);
    index += 1;
    return value;
  }

  function parseMultilineBasicString() {
    index += 3;
    if (text[index] === "\r" && text[index + 1] === "\n") index += 2;
    else if (text[index] === "\n") index += 1;
    let out = "";
    while (index < length) {
      if (startsWith('"""')) {
        index += 3;
        return out;
      }
      const ch = text[index];
      if (ch === "\\") {
        index += 1;
        if (index >= length) parseError("unterminated escape");
        const escape = text[index];
        index += 1;
        switch (escape) {
          case "b": out += "\b"; break;
          case "t": out += "\t"; break;
          case "n": out += "\n"; break;
          case "f": out += "\f"; break;
          case "r": out += "\r"; break;
          case '"': out += '"'; break;
          case "\\": out += "\\"; break;
          case "u": out += parseUnicodeEscape(4); break;
          case "U": out += parseUnicodeEscape(8); break;
          case "\r":
            if (text[index] === "\n") index += 1;
            while (index < length && (text[index] === " " || text[index] === "\t" ||
              text[index] === "\r" || text[index] === "\n")) {
              index += 1;
            }
            break;
          case "\n":
            while (index < length && (text[index] === " " || text[index] === "\t" ||
              text[index] === "\r" || text[index] === "\n")) {
              index += 1;
            }
            break;
          default: parseError(`invalid escape \\${escape}`);
        }
        continue;
      }
      out += ch;
      index += 1;
    }
    parseError("unterminated multiline basic string");
  }

  function parseMultilineLiteralString() {
    index += 3;
    if (text[index] === "\r" && text[index + 1] === "\n") index += 2;
    else if (text[index] === "\n") index += 1;
    const start = index;
    while (index < length) {
      if (startsWith("'''")) {
        const value = text.slice(start, index);
        index += 3;
        return value;
      }
      index += 1;
    }
    parseError("unterminated multiline literal string");
  }

  function parseKeySegment() {
    skipInlineWhitespace();
    if (index >= length) parseError("expected key");
    const ch = text[index];
    if (ch === '"') {
      if (startsWith('"""')) parseError("multiline key");
      return parseBasicString();
    }
    if (ch === "'") {
      if (startsWith("'''")) parseError("multiline key");
      return parseLiteralString();
    }
    const start = index;
    while (index < length && /[A-Za-z0-9_-]/.test(text[index])) index += 1;
    if (index === start) parseError("expected key");
    return text.slice(start, index);
  }

  function parseKeyPath() {
    const parts = [parseKeySegment()];
    while (true) {
      skipInlineWhitespace();
      if (text[index] !== ".") break;
      index += 1;
      parts.push(parseKeySegment());
    }
    return parts;
  }

  function assign(target, keyPath, value) {
    let node = target;
    for (let part = 0; part < keyPath.length - 1; part += 1) {
      const key = keyPath[part];
      if (!Object.prototype.hasOwnProperty.call(node, key)) {
        node[key] = {};
      } else if (!isObject(node[key])) {
        parseError(`cannot extend inline key ${keyPath.join(".")}`);
      }
      node = node[key];
    }
    const last = keyPath[keyPath.length - 1];
    if (Object.prototype.hasOwnProperty.call(node, last)) {
      parseError(`duplicate key ${keyPath.join(".")}`);
    }
    node[last] = value;
  }

  function resolveParent(keyPath) {
    let node = root;
    for (const key of keyPath) {
      if (!Object.prototype.hasOwnProperty.call(node, key)) node[key] = {};
      const next = node[key];
      if (Array.isArray(next)) {
        if (next.length === 0) parseError(`empty table array ${key}`);
        node = next[next.length - 1];
      } else if (isObject(next)) {
        node = next;
      } else {
        parseError(`cannot descend into ${key}`);
      }
    }
    return node;
  }

  function openTable(keyPath, isArray) {
    const parent = resolveParent(keyPath.slice(0, -1));
    const last = keyPath[keyPath.length - 1];
    if (isArray) {
      if (!Object.prototype.hasOwnProperty.call(parent, last)) parent[last] = [];
      if (!Array.isArray(parent[last])) parseError(`table ${last} is not an array`);
      const entry = {};
      parent[last].push(entry);
      return entry;
    }
    if (!Object.prototype.hasOwnProperty.call(parent, last)) parent[last] = {};
    if (!isObject(parent[last])) parseError(`table ${last} is not a table`);
    return parent[last];
  }

  function parseValue() {
    skipInlineWhitespace();
    if (index >= length) parseError("expected value");
    const ch = text[index];
    if (ch === '"') {
      if (startsWith('"""')) return parseMultilineBasicString();
      return parseBasicString();
    }
    if (ch === "'") {
      if (startsWith("'''")) return parseMultilineLiteralString();
      return parseLiteralString();
    }
    if (ch === "[") return parseArray();
    if (ch === "{") return parseInlineTable();

    const start = index;
    while (index < length && !/[ \t\r\n,\]\}#]/.test(text[index])) index += 1;
    const token = text.slice(start, index);
    if (token === "true") return true;
    if (token === "false") return false;
    if (token.length === 0) parseError("expected value");

    if (/^[+-]?(?:\d[\d_]*)(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?$/.test(token) ||
        /^0x[0-9A-Fa-f_]+$/.test(token) || /^0o[0-7_]+$/.test(token) ||
        /^0b[01_]+$/.test(token)) {
      const cleaned = token.replace(/_/g, "");
      if (/^0x/i.test(cleaned)) return Number.parseInt(cleaned.slice(2), 16);
      if (/^0o/i.test(cleaned)) return Number.parseInt(cleaned.slice(2), 8);
      if (/^0b/i.test(cleaned)) return Number.parseInt(cleaned.slice(2), 2);
      if (!/[.eE]/.test(cleaned)) return Number.parseInt(cleaned, 10);
      return Number(cleaned);
    }
    if (/^\d{4}-\d{2}-\d{2}/.test(token)) return token;
    parseError(`unsupported value ${JSON.stringify(token)}`);
  }

  function parseArray() {
    index += 1;
    const values = [];
    while (true) {
      skipWhitespaceAndComments();
      if (index >= length) parseError("unterminated array");
      if (text[index] === "]") {
        index += 1;
        return values;
      }
      values.push(parseValue());
      skipWhitespaceAndComments();
      if (index >= length) parseError("unterminated array");
      if (text[index] === ",") {
        index += 1;
        continue;
      }
      if (text[index] === "]") {
        index += 1;
        return values;
      }
      parseError("expected ',' or ']' in array");
    }
  }

  function parseInlineTable() {
    index += 1;
    const table = {};
    skipInlineWhitespace();
    if (text[index] === "}") {
      index += 1;
      return table;
    }
    while (true) {
      skipInlineWhitespace();
      const keyPath = parseKeyPath();
      skipInlineWhitespace();
      if (text[index] !== "=") parseError("expected '=' in inline table");
      index += 1;
      skipInlineWhitespace();
      assign(table, keyPath, parseValue());
      skipInlineWhitespace();
      if (text[index] === ",") {
        index += 1;
        continue;
      }
      if (text[index] === "}") {
        index += 1;
        return table;
      }
      parseError("expected ',' or '}' in inline table");
    }
  }

  while (true) {
    skipWhitespaceAndComments();
    if (index >= length) break;
    if (text[index] === "[") {
      if (text[index + 1] === "[") {
        index += 2;
        const keyPath = parseKeyPath();
        skipInlineWhitespace();
        if (!startsWith("]]")) parseError("expected ']]'");
        index += 2;
        expectLineEnd();
        current = openTable(keyPath, true);
      } else {
        index += 1;
        const keyPath = parseKeyPath();
        skipInlineWhitespace();
        if (text[index] !== "]") parseError("expected ']'");
        index += 1;
        expectLineEnd();
        current = openTable(keyPath, false);
      }
      continue;
    }
    const keyPath = parseKeyPath();
    skipInlineWhitespace();
    if (text[index] !== "=") parseError("expected '=' after key");
    index += 1;
    skipInlineWhitespace();
    assign(current, keyPath, parseValue());
    expectLineEnd();
  }
  return root;
}

function loadToml(filePath) {
  let text;
  try {
    text = fs.readFileSync(filePath, "utf8");
  } catch (error) {
    fail(`cannot parse ${filePath}: ${error.message}`);
  }
  try {
    return parseToml(text);
  } catch (error) {
    fail(`cannot parse ${filePath}: ${error.message}`);
  }
}

function resolveLockPackage(packages, spec) {
  const parts = spec.trim().split(/\s+/);
  const name = parts[0];
  const version = parts.length > 1 ? parts[1] : null;
  let candidates = packages.get(name) || [];
  if (version !== null) {
    candidates = candidates.filter((entry) => entry.version === version);
  }
  if (candidates.length !== 1) {
    fail(`cannot resolve locked dependency ${JSON.stringify(spec)} (${candidates.length} matches)`);
  }
  return candidates[0];
}

const REQUIRED_WASM_EXPORTS = [
  "gb_bridge_protocol_version",
  "gb_alloc",
  "gb_free",
  "gb_process",
  "gb_display_list_digest",
  "gb_reset",
];
const OPTIONAL_WASM_EXPORTS = [];

function checkManifestContract() {
  const rootManifest = loadToml(path.join(ROOT, "Cargo.toml"));
  const crateManifest = loadToml(path.join(CRATE, "Cargo.toml"));

  const workspace = isObject(rootManifest.workspace) ? rootManifest.workspace : {};
  const workspaceDeps = isObject(workspace.dependencies) ? workspace.dependencies : {};
  const workspaceFlate2 = workspaceDeps.flate2;
  if (!isObject(workspaceFlate2)) {
    fail("workspace.dependencies.flate2 must be a pinned table, not a version string");
  }
  if (workspaceFlate2.version !== "1.0") {
    fail("workspace flate2 must keep the 1.0 requirement pinned by Cargo.lock");
  }
  if (workspaceFlate2["default-features"] !== false) {
    fail("workspace flate2 must set default-features = false");
  }
  if (!arraysEqual(workspaceFlate2.features, ["miniz_oxide"])) {
    fail(
      "workspace flate2 must enable only the explicit pure-Rust " +
      "`miniz_oxide` backend",
    );
  }

  const crateDeps = isObject(crateManifest.dependencies) ? crateManifest.dependencies : {};
  const crateDepNames = Object.keys(crateDeps);
  if (!(crateDepNames.length === 1 && crateDepNames[0] === "flate2")) {
    fail(
      "botooxml production dependencies must be only flate2, found " +
      `[${crateDepNames.sort().map((name) => `'${name}'`).join(", ")}]`,
    );
  }
  const crateFlate2 = crateDeps.flate2;
  if (!isObject(crateFlate2) || crateFlate2.workspace !== true) {
    fail("botooxml flate2 must inherit the workspace pure-Rust pin");
  }
  if (!arraysEqual(crateFlate2.features, ["miniz_oxide"])) {
    fail("botooxml flate2 must explicitly request the miniz_oxide feature");
  }
  if (Object.keys(crateManifest).some((key) => key === "target" || key.startsWith("target."))) {
    fail("botooxml must not have target-specific dependency tables");
  }
  const crateFeatures = isObject(crateManifest.features) ? crateManifest.features : {};
  const defaultFeatures = Object.prototype.hasOwnProperty.call(crateFeatures, "default")
    ? crateFeatures.default
    : [];
  if (!arraysEqual(defaultFeatures, [])) {
    fail("botooxml default feature set must stay empty for the lib-only wasm build");
  }
  const crateLib = isObject(crateManifest.lib) ? crateManifest.lib : {};
  const crateTypes = Object.prototype.hasOwnProperty.call(crateLib, "crate-type")
    ? crateLib["crate-type"]
    : ["rlib"];
  if (!arraysEqual(crateTypes, ["rlib", "cdylib"])) {
    fail("botooxml lib crate-type must be exactly ['rlib', 'cdylib'] for normal lib + wasm ABI");
  }
  if (!isFile(path.join(SRC, "wasm.rs"))) {
    fail("cdylib crate type requires the target-gated src/wasm.rs ABI module");
  }

  const lock = loadToml(path.join(ROOT, "Cargo.lock"));
  const packageList = Array.isArray(lock.package) ? lock.package : [];
  const byName = new Map();
  for (const pkg of packageList) {
    if (!isObject(pkg)) continue;
    const name = typeof pkg.name === "string" ? pkg.name : "";
    if (!byName.has(name)) byName.set(name, []);
    byName.get(name).push(pkg);
  }

  const botooxml = byName.get("botooxml") || [];
  if (botooxml.length !== 1) {
    fail(`expected one locked botooxml package, found ${botooxml.length}`);
  }
  const botooxmlDeps = Array.isArray(botooxml[0].dependencies)
    ? botooxml[0].dependencies
    : [];
  if (!arraysEqual(botooxmlDeps, ["flate2"])) {
    fail(
      "locked botooxml dependencies must be exactly ['flate2'], " +
      `found [${botooxmlDeps.map((dep) => `'${dep}'`).join(", ")}]`,
    );
  }

  const reachable = new Map();
  const pending = [botooxml[0]];
  while (pending.length > 0) {
    const pkg = pending.pop();
    const key = `${pkg.name} ${pkg.version}`;
    if (reachable.has(key)) continue;
    reachable.set(key, pkg);
    const deps = Array.isArray(pkg.dependencies) ? pkg.dependencies : [];
    for (const spec of deps) {
      pending.push(resolveLockPackage(byName, spec));
    }
  }

  const reachableNames = new Set(
    Array.from(reachable.values(), (pkg) => (typeof pkg.name === "string" ? pkg.name : "")),
  );
  for (const required of ["botooxml", "flate2", "crc32fast", "miniz_oxide"]) {
    if (!reachableNames.has(required)) {
      fail(`locked botooxml graph is missing required pure-Rust package ${required}`);
    }
  }
  const forbiddenPrefixes = [
    "libz-sys",
    "libz-ng-sys",
    "libz-rs-sys",
    "wasm-bindgen",
    "zlib-sys",
  ];
  for (const name of Array.from(reachableNames).sort()) {
    if (forbiddenPrefixes.some((prefix) => name.startsWith(prefix))) {
      fail(`locked botooxml graph reaches forbidden native/bridge package ${name}`);
    }
  }

  return [relativePath(ROOT, CRATE), Array.from(reachableNames).sort()];
}

function isProductionSource(filePath) {
  const name = path.basename(filePath);
  return name !== "tests.rs" && !name.endsWith("_tests.rs");
}

function findRustFiles(dir) {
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

function checkSources() {
  const allRs = findRustFiles(SRC);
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
  const production = allRs.filter(isProductionSource);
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
      const exportRegex = /pub extern "C" fn (gb_[a-z_]+)/g;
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

function checkCiWorkflow() {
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

function main() {
  const [cratePath, graph] = checkManifestContract();
  const [wasmCfgCount, wasmExports] = checkSources();
  checkCiWorkflow();
  console.log("wasm-readiness: OK");
  console.log(`- crate: ${cratePath}`);
  console.log("- workspace flate2: default-features = false, features = [\"miniz_oxide\"]");
  console.log("- botooxml dependencies: flate2 only; default features: []; lib rlib+cdylib");
  console.log(`- locked package candidates from botooxml (pure Rust only): ${graph.join(", ")}`);
  console.log("- root lib exports: normal modules ungated; only wasm module is cfg-gated");
  console.log(`- wasm cfg item gates: ${wasmCfgCount}; ABI exports: ${wasmExports.join(", ")}`);
  console.log("- CI workflow: botooxml-wasm installs wasm32-unknown-unknown, checks and builds the release cdylib, runs native bridge + offline bridge/worker tests and the Node plus headless-Chrome Worker and real Docs app-shell smoke proofs");
  console.log("- unsafe/native linkage confined to gated src/wasm.rs; no host-only std APIs");
  console.log("- all crate .rs files are <= 450 lines");
  return 0;
}

if (require.main === module) {
  process.exitCode = main();
}
