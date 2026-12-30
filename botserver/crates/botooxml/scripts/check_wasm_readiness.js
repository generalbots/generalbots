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
const { checkManifestContract } = require("./wasm_readiness_manifest.js");
const { checkSources, checkCiWorkflow } = require("./wasm_readiness_checks.js");

const SCRIPT = fs.realpathSync(__filename);
const CRATE = path.dirname(path.dirname(SCRIPT));
const ROOT = findRepoRoot(CRATE);
const SRC = path.join(CRATE, "src");

const REQUIRED_WASM_EXPORTS = [
  "gb_bridge_protocol_version",
  "gb_alloc",
  "gb_free",
  "gb_process",
  "gb_display_list_digest",
  "gb_reset",
  "gb_plan_body_edit",
  "gb_resolve_text_revision",
  "gb_replace_formatted_range",
  "gb_xlsb_preview",
  "gb_gantt_preview_drag",
  "gb_gantt_render",
];
const OPTIONAL_WASM_EXPORTS = [];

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

function main() {
  const ctx = {
    fs, path, ROOT, CRATE, SRC, fail, isObject, isFile, relativePath, splitLines,
    arraysEqual, REQUIRED_WASM_EXPORTS, OPTIONAL_WASM_EXPORTS,
  };
  const [cratePath, graph] = checkManifestContract(ctx);
  const [wasmCfgCount, wasmExports] = checkSources(ctx);
  checkCiWorkflow(ctx);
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
