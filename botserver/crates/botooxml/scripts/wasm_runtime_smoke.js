#!/usr/bin/env node
"use strict";
// Real wasm32 runtime proof for the botooxml bounded C-ABI (R01 #4709 / R07
// #4711). This runs only the built cdylib in Node's WebAssembly runtime; it
// needs no external imports, npm packages or native libraries.
const { readFileSync } = require("node:fs");
const path = require("node:path");
const SCRIPT_DIR = __dirname;
const CRATE_DIR = path.resolve(SCRIPT_DIR, "..");
const REPO_ROOT = path.resolve(CRATE_DIR, "../../..");
const MAX_BRIDGE_MESSAGE_BYTES = 1 << 20;
const MAX_GANTT_MESSAGE_BYTES = 16 * 1024;
const MAX_GANTT_RENDER_OUTPUT_BYTES = 32 * 1024;
const MAX_DISPLAY_LIST_MESSAGE_BYTES = 1 << 20;
const DISPLAY_LIST_MAGIC = "GBDLP001";
const DISPLAY_LIST_DIGEST = 0xadae4e4e22979931n;
const DISPLAY_LIST_COORDINATES = [
  1, 0, 0, 800000, 600000, 1, 0, 0, 800000, 600000, 1000,
  10, 1000, 0, 0, 1000, 12000, 24000, 11, 0, 0, 800000, 600000, 0,
  1, 12000, 24000, 120000, 20000, 16000, 40000, 1, 0, 9000, 2, 1, 8000,
  2, 12000, 60000, 88000, 1000, 3, 12000, 80000, 160000, 90000,
  1, 12000, 24000, 120000, 20000, 8000, 20000, 128000, 28000, 4000,
];
const DISPLAY_LIST_PAYLOAD_BYTES = 20 + DISPLAY_LIST_COORDINATES.length * 8;
const PARITY_REQUEST = [
  "GBR1", "version=1", "id=07070707070707070707070707070707", "revision=0",
  "sequence=1", "budget=1048576", "op=edit", "range=0:5",
  "text=46696e616c", "composition=42",
].join("\n");
const PARITY_RESPONSE =
  "GBR1|id=07070707070707070707070707070707|seq=1|rev=1|outcome=applied:true|save=not-saved|focus=9:0-5:false|text=46696e616c";
const INVALID_RANGE_REQUEST = [
  "GBR1", "version=1", "id=08080808080808080808080808080808", "revision=0",
  "sequence=1", "budget=1048576", "op=edit", "range=0:99",
  "text=46696e616c", "composition=43",
].join("\n");
const INVALID_RANGE_RESPONSE =
  "GBR1|id=08080808080808080808080808080808|seq=1|rev=0|outcome=rejected:invalid-text-range|save=not-saved|focus=9:0-5:false|text=4472616674";
const checks = [];
function check(condition, message) {
  if (!condition) throw new Error(message);
  checks.push(message);
}
function fail(message) { throw new Error(message); }
function resolveWasmPath() {
  const explicit = process.argv[2];
  if (explicit) return path.resolve(explicit);
  const targetDir = process.env.CARGO_TARGET_DIR
    ? path.resolve(process.env.CARGO_TARGET_DIR) : path.join(REPO_ROOT, "target");
  return path.join(targetDir, "wasm32-unknown-unknown", "release", "botooxml.wasm");
}
function fnv1a64(values) {
  let hash = 0xcbf29ce484222325n;
  const mask = 0xffffffffffffffffn;
  const buffer = Buffer.alloc(8);
  for (const value of values) {
    buffer.writeBigInt64LE(BigInt(value));
    for (const byte of buffer) {
      hash ^= BigInt(byte);
      hash = (hash * 0x100000001b3n) & mask;
    }
  }
  return hash;
}
async function main() {
  const wasmPath = resolveWasmPath();
  let wasmBytes;
  try { wasmBytes = readFileSync(wasmPath); } catch (error) {
    fail(`cannot read WASM artifact ${wasmPath}: ${error.message}`);
  }
  check(wasmBytes.length >= 8 && wasmBytes[0] === 0x00 &&
    wasmBytes[1] === 0x61 && wasmBytes[2] === 0x73 && wasmBytes[3] === 0x6d,
    `artifact has the WebAssembly binary header (${wasmPath})`);
  const module = await WebAssembly.compile(wasmBytes), imports = WebAssembly.Module.imports(module);
  if (imports.length > 0) {
    const names = imports.map(
      (entry) => `${entry.module}.${entry.name} (${entry.kind})`).join(", ");
    fail(`botooxml.wasm must have no external imports, found: ${names}`);
  }
  checks.push("module has no external imports");
  const instance = await WebAssembly.instantiate(module, {});
  const exports = instance.exports;
  const requiredFunctions = ["gb_bridge_protocol_version", "gb_alloc", "gb_free", "gb_process",
    "gb_display_list_digest", "gb_reset", "gb_plan_body_edit", "gb_resolve_text_revision",
    "gb_xlsb_preview", "gb_replace_formatted_range", "gb_gantt_preview_drag", "gb_gantt_render"];
  for (const name of requiredFunctions) {
    check(typeof exports[name] === "function", `export ${name} is a callable function`);
  }
  const memory = exports.memory;
  if (!(memory instanceof WebAssembly.Memory)) {
    fail("botooxml.wasm must export its linear memory as `memory`");
  }
  checks.push("linear memory export is available");
  const memoryBytes = () => new Uint8Array(memory.buffer);
  const writeBytes = (ptr, bytes) => {
    const memoryView = memoryBytes();
    const source = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
    if (ptr <= 0 || ptr + source.length > memoryView.length) {
      fail(`WASM memory write out of bounds: ptr=${ptr} len=${source.length}`);
    }
    memoryView.set(source, ptr);
  };
  for (const [rows, expected] of [
    ["a:0,14:0,1e:0,28:0", 3], ["a:0,14:0,1e:0,1e:0", -2], ["a:0,14:0,1e:1,28:0", -3],
  ]) {
    const bytes = new TextEncoder().encode(
      ["rev", "insert:rev:1e", ...rows.split(",")].join("\n"));
    const ptr = exports.gb_alloc(bytes.length);
    writeBytes(ptr, bytes);
    check(exports.gb_plan_body_edit(ptr, bytes.length) === expected,
      `body edit preview returns ${expected}`);
    exports.gb_free(ptr, bytes.length);
  }
  const readBytes = (ptr, len) => {
    const memoryView = memoryBytes();
    if (ptr <= 0 || len < 0 || ptr + len > memoryView.length) {
      fail(`WASM memory read out of bounds: ptr=${ptr} len=${len}`);
    }
    return Uint8Array.from(memoryView.subarray(ptr, ptr + len));
  };
  const encode = (text) => new TextEncoder().encode(text);
  const decode = (bytes) => new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  // Same six worksheet streams as Rust xlsb_native_wasm_parity. No fixtures
  // are reconstructed in JS, including malformed BIFF12 records.
  const workbook = readFileSync(path.join(SCRIPT_DIR, "fixtures/xlsb-layout.xlsb"));
  const source = exports.gb_alloc(workbook.length);
  const target = exports.gb_alloc(16384);
  try {
    writeBytes(source, workbook);
    const preview = (sheet) => {
      const size = exports.gb_xlsb_preview(source, workbook.length, sheet, target, 16384);
      return size < 0 ? size : JSON.parse(decode(readBytes(target, size)));
    };
    const first = preview(0);
    const custom = preview(1);
    check(first.sheet === 0 && first.count === 6 && new Map(first.rows).has(3) &&
      new Map(first.cols).has(3), "XLSB first worksheet retains default visibility");
    const rows = new Map(custom.rows);
    const columns = new Map(custom.cols);
    check(custom.sheet === 1 && rows.get(2) === 40 && columns.get(1) === 156 &&
      columns.get(2) === 156 && !rows.has(3) && !columns.has(3),
      "XLSB 30pt row, 20-character columns and hidden row/column match native geometry");
    for (const [sheet, expected, reason] of [
      [2, -2, "truncated"], [3, -4, "reversed span"],
      [4, -5, "out of bounds"], [5, -6, "over budget"],
    ]) {
      check(preview(sheet) === expected, "XLSB typed refusal matches native: " + reason);
    }
    // Drive the shipped host with a disabled worker, then a delayed response
    // delivered after the import's cleanup. Neither path may touch the DOM.
    let pending, stopped = false, domWrites = 0;
    const host = { window: {}, document: { createElement() { domWrites++; } } };
    const hostPath = path.join(REPO_ROOT,
      "botui/ui/suite/sheet/js/modules-sheet-advanced/21_xlsb_preview.js");
    require("node:vm").runInNewContext(readFileSync(hostPath, "utf8"), host);
    const file = Object.freeze({ name: "local.xlsb", size: workbook.length });
    const start = host.window.GBSheetPreviewLocalImport;
    check(start(file) === undefined && !domWrites, "XLSB disabled worker leaves editor untouched");
    host.Worker = host.window.Worker = class {
      postMessage({ request }) {
        pending = () => this.onmessage({ data: { request, preview: first, saved: false } });
      }
      terminate() { stopped = true; }
    };
    const stop = start(file);
    stop();
    pending();
    check(stopped && !domWrites, "XLSB late preview cannot update the editor after import");
  } finally {
    exports.gb_free(target, 16384);
    exports.gb_free(source, workbook.length);
  }
  // Same GBGP1 fixture cases as Rust gantt_preview_native_wasm_fixture_parity.
  const ganttFixture = readFileSync(
    path.join(SCRIPT_DIR, "fixtures/gantt-preview-parity.txt"), "utf8");
  const ganttLines = ganttFixture.split(/\r?\n/)
    .filter((line) => line.length > 0 && !line.startsWith("#"));
  const ganttCall = (input, capacity) => {
    const inputBytes = encode(input);
    const cap = capacity === undefined ? 2048 : capacity;
    const inputPtr = exports.gb_alloc(inputBytes.length);
    const outputPtr = exports.gb_alloc(cap);
    try {
      writeBytes(inputPtr, inputBytes);
      const written = exports.gb_gantt_preview_drag(
        inputPtr, inputBytes.length, outputPtr, cap);
      if (written < 0) return { written };
      const outputBytes = readBytes(outputPtr, written);
      const unchanged = readBytes(inputPtr, inputBytes.length)
        .every((byte, index) => byte === inputBytes[index]);
      check(unchanged, "gb_gantt_preview_drag leaves request bytes unchanged");
      return { written, text: decode(outputBytes) };
    } finally {
      exports.gb_free(inputPtr, inputBytes.length);
      exports.gb_free(outputPtr, cap);
    }
  };
  check(ganttLines.length > 0 && ganttLines.length % 2 === 0,
    "Gantt parity fixture has request/response pairs");
  for (let index = 0; index < ganttLines.length; index += 2) {
    const outcome = ganttCall(ganttLines[index]);
    check(outcome.text === ganttLines[index + 1] + "\n",
      `WASM Gantt preview matches native fixture case ${index / 2 + 1}`);
  }
  const shortGantt = ganttCall(ganttLines[0], 1);
  check(shortGantt.written === -encode(ganttLines[1] + "\n").length,
    "gb_gantt_preview_drag reports negative required capacity");
  const ganttSink = exports.gb_alloc(16);
  const oversizedInput = exports.gb_alloc(MAX_GANTT_MESSAGE_BYTES + 1);
  check(exports.gb_gantt_preview_drag(0, 1, ganttSink, 16) === -1, "gb_gantt_preview_drag refuses null input");
  check(exports.gb_gantt_preview_drag(oversizedInput, 1, 0, 16) === -1, "gb_gantt_preview_drag refuses null output");
  check(exports.gb_gantt_preview_drag(oversizedInput, 0, ganttSink, 16) === -1, "gb_gantt_preview_drag refuses zero input length");
  check(exports.gb_gantt_preview_drag(oversizedInput, 1, ganttSink, 0) === -1, "gb_gantt_preview_drag refuses zero output capacity");
  check(exports.gb_gantt_preview_drag(oversizedInput, MAX_GANTT_MESSAGE_BYTES + 1, ganttSink, 16) === -1,
    "gb_gantt_preview_drag refuses input above MAX_GANTT_MESSAGE_BYTES");
  // Same GBGR1 fixture cases as Rust gantt_render_bridge_native_wasm_fixture_parity.
  const ganttRenderFixture = readFileSync(
    path.join(SCRIPT_DIR, "fixtures/gantt-render-parity.txt"), "utf8");
  const ganttRenderLines = ganttRenderFixture.split(/\r?\n/)
    .filter((line) => line.length > 0 && !line.startsWith("#"));
  const ganttRenderCall = (input, capacity) => {
    const inputBytes = encode(input);
    const cap = capacity === undefined ? MAX_GANTT_RENDER_OUTPUT_BYTES : capacity;
    const inputPtr = exports.gb_alloc(inputBytes.length);
    const outputPtr = exports.gb_alloc(cap);
    try {
      writeBytes(inputPtr, inputBytes);
      const written = exports.gb_gantt_render(inputPtr, inputBytes.length, outputPtr, cap);
      if (written < 0) return { written };
      const outputBytes = readBytes(outputPtr, written);
      const unchanged = readBytes(inputPtr, inputBytes.length)
        .every((byte, index) => byte === inputBytes[index]);
      check(unchanged, "gb_gantt_render leaves request bytes unchanged");
      return { written, text: decode(outputBytes) };
    } finally {
      exports.gb_free(inputPtr, inputBytes.length);
      exports.gb_free(outputPtr, cap);
    }
  };
  check(ganttRenderLines.length > 0 && ganttRenderLines.length % 2 === 0,
    "Gantt render parity fixture has request/response pairs");
  for (let index = 0; index < ganttRenderLines.length; index += 2) {
    const outcome = ganttRenderCall(ganttRenderLines[index]);
    check(outcome.text === ganttRenderLines[index + 1] + "\n",
      `WASM Gantt render matches native fixture case ${index / 2 + 1}`);
  }
  const shortGanttRender = ganttRenderCall(ganttRenderLines[0], 1);
  check(shortGanttRender.written === -encode(ganttRenderLines[1] + "\n").length,
    "gb_gantt_render reports negative required capacity");
  const renderSink = exports.gb_alloc(MAX_GANTT_RENDER_OUTPUT_BYTES + 1);
  check(exports.gb_gantt_render(0, 1, renderSink, 16) === -1, "gb_gantt_render refuses null input");
  check(exports.gb_gantt_render(oversizedInput, 1, 0, 16) === -1, "gb_gantt_render refuses null output");
  check(exports.gb_gantt_render(oversizedInput, 0, renderSink, 16) === -1, "gb_gantt_render refuses zero input length");
  check(exports.gb_gantt_render(oversizedInput, 1, renderSink, 0) === -1, "gb_gantt_render refuses zero output capacity");
  check(exports.gb_gantt_render(oversizedInput, MAX_GANTT_MESSAGE_BYTES + 1, renderSink, 16) === -1,
    "gb_gantt_render refuses input above MAX_GANTT_MESSAGE_BYTES");
  check(exports.gb_gantt_render(oversizedInput, 1, renderSink, MAX_GANTT_RENDER_OUTPUT_BYTES + 1) === -1,
    "gb_gantt_render refuses capacity above MAX_GANTT_RENDER_OUTPUT_BYTES");
  exports.gb_free(renderSink, MAX_GANTT_RENDER_OUTPUT_BYTES + 1);
  exports.gb_free(ganttSink, 16);
  exports.gb_free(oversizedInput, MAX_GANTT_MESSAGE_BYTES + 1);
  const revisionCall = (lines) => {
    const bytes = encode(lines.join("\n") + "\n");
    const input = exports.gb_alloc(bytes.length);
    const output = exports.gb_alloc(4096);
    writeBytes(input, bytes);
    const written = exports.gb_resolve_text_revision(input, bytes.length, output, 4096);
    check(written > 0, "gb_resolve_text_revision writes a bounded GBRV1 result");
    const text = decode(readBytes(output, written));
    exports.gb_free(input, bytes.length);
    exports.gb_free(output, 4096);
    return text;
  };
  const revisionBase = ["run=1000,p,,50617920", "run=1000,d,3130,6e6f77",
    "run=1000,i,3131,6c61746572"];
  const revisionView = revisionCall(["GBRV1", "selection=4:7", "action=view",
    "view=final", ...revisionBase]);
  check(revisionView.includes("original=506179206e6f77") &&
    revisionView.includes("final=506179206c61746572") &&
    revisionView.includes("pending=3130") && revisionView.includes("pending=3131"),
    "revision view matches native Original/Final and pending IDs");
  for (const [kind, decision, id, keep, other] of [
    ["insert", "accept", "3131", "6c61746572", "pending=3130"],
    ["insert", "reject", "3131", null, "pending=3130"],
    ["delete", "accept", "3130", null, "pending=3131"],
    ["delete", "reject", "3130", "6e6f77", "pending=3131"],
  ]) {
    const out = revisionCall(["GBRV1", "selection=4:7", "action=decide", "kind=" + kind,
      "decision=" + decision, "revision=" + id, ...revisionBase]);
    check(out.includes("dropped=" + id) && out.includes(other) &&
      (keep === null || out.includes(",p,," + keep)), "WASM " + kind + " " + decision + " parity");
  }
  const protectedOut = revisionCall(["GBRV1", "selection=0:3", "action=view", "view=final",
    "run=1001,p,,50617920", "run=1000,d,3130,6e6f77", "run=1000,i,3131,6c61746572"]);
  check(protectedOut.includes("code=selection-protected-field"),
    "WASM rejects a selection crossing a protected field");
  const fr = encode(["GBFR1", "selection=0:1:2:6", "revision=7:7", "replacement=7720",
    "run=0,000,626f6c64,4e657420", "run=1,000,626c7565,73616c6573",
    "run=2,000,706c61696e,2032303236"].join("\n") + "\n");
  const fi = exports.gb_alloc(fr.length), fo = exports.gb_alloc(4096);
  writeBytes(fi, fr);
  const fw = exports.gb_replace_formatted_range(fi, fr.length, fo, 4096);
  const fout = fw > 0 ? decode(readBytes(fo, fw)) : "";
  check(fw > 0 && fout.includes("combined=4e6577206c65732032303236") &&
    fout.includes("fragment=1,626c7565,6c6573"),
    "WASM formatted-range preserves bold/blue runs and combined text");
  exports.gb_free(fi, fr.length);
  exports.gb_free(fo, 4096);
  check(exports.gb_bridge_protocol_version() === 1,
    "gb_bridge_protocol_version returns protocol version 1");
  check(exports.gb_alloc(0) === 0, "gb_alloc refuses zero length");
  check(exports.gb_alloc(MAX_BRIDGE_MESSAGE_BYTES + 1) === 0,
    "gb_alloc refuses requests above MAX_BRIDGE_MESSAGE_BYTES");
  const scratchPtr = exports.gb_alloc(16);
  check(scratchPtr !== 0, "gb_alloc returns a non-null pointer for a bounded buffer");
  writeBytes(scratchPtr, Uint8Array.from({ length: 16 }, (_, index) => index + 1));
  check(readBytes(scratchPtr, 16).every((byte, index) => byte === index + 1),
    "allocated WASM memory is readable and writable by the host");
  exports.gb_free(0, 16);
  exports.gb_free(scratchPtr, 0);
  exports.gb_free(scratchPtr, MAX_BRIDGE_MESSAGE_BYTES + 1);
  exports.gb_free(scratchPtr, 16);
  checks.push("gb_free ignores null/invalid bounds and frees allocated buffers");
  const digestSink = exports.gb_alloc(DISPLAY_LIST_PAYLOAD_BYTES);
  check(digestSink !== 0, "gb_alloc provides a display-list output buffer");
  check(exports.gb_display_list_digest(0, DISPLAY_LIST_PAYLOAD_BYTES) === -1,
    "gb_display_list_digest refuses a null output pointer");
  check(exports.gb_display_list_digest(digestSink, 0) === -1,
    "gb_display_list_digest refuses zero capacity");
  check(exports.gb_display_list_digest(
    digestSink, MAX_DISPLAY_LIST_MESSAGE_BYTES + 1) === -1,
    "gb_display_list_digest refuses capacity above MAX_DISPLAY_LIST_MESSAGE_BYTES");
  check(exports.gb_display_list_digest(
    digestSink, DISPLAY_LIST_PAYLOAD_BYTES - 1) === -DISPLAY_LIST_PAYLOAD_BYTES,
    "gb_display_list_digest reports negative required capacity");
  writeBytes(digestSink, new Uint8Array(DISPLAY_LIST_PAYLOAD_BYTES).fill(0xaa));
  const digestWritten = exports.gb_display_list_digest(digestSink, DISPLAY_LIST_PAYLOAD_BYTES);
  check(digestWritten === DISPLAY_LIST_PAYLOAD_BYTES,
    `gb_display_list_digest writes the expected ${DISPLAY_LIST_PAYLOAD_BYTES}-byte payload`);
  const digestPayload = readBytes(digestSink, digestWritten);
  check(decode(digestPayload.subarray(0, 8)) === DISPLAY_LIST_MAGIC,
    `display-list payload magic is ${DISPLAY_LIST_MAGIC}`);
  const payloadView = new DataView(
    digestPayload.buffer, digestPayload.byteOffset, digestPayload.byteLength);
  check(payloadView.getBigUint64(8, true) === DISPLAY_LIST_DIGEST,
    "display-list payload digest matches pinned host parity fixture");
  check(payloadView.getUint32(16, true) === DISPLAY_LIST_COORDINATES.length,
    "display-list payload coordinate count matches pinned host parity fixture");
  const decodedCoordinates = [];
  for (let index = 0; index < DISPLAY_LIST_COORDINATES.length; index += 1) {
    decodedCoordinates.push(Number(payloadView.getBigInt64(20 + index * 8, true)));
  }
  check(decodedCoordinates.length === DISPLAY_LIST_COORDINATES.length &&
    decodedCoordinates.every((value, index) => value === DISPLAY_LIST_COORDINATES[index]),
    "display-list payload normalized coordinates match pinned host parity fixture");
  check(fnv1a64(decodedCoordinates) === DISPLAY_LIST_DIGEST,
    "display-list payload digest is FNV-1a 64 over the decoded coordinates");
  writeBytes(digestSink, new Uint8Array(DISPLAY_LIST_PAYLOAD_BYTES).fill(0x55));
  const digestRepeat = exports.gb_display_list_digest(digestSink, DISPLAY_LIST_PAYLOAD_BYTES);
  check(digestRepeat === digestWritten &&
    readBytes(digestSink, digestRepeat).every((byte, index) => byte === digestPayload[index]),
    "display-list payload is byte-for-byte deterministic across calls");
  exports.gb_free(digestSink, DISPLAY_LIST_PAYLOAD_BYTES);
  const requestBytes = encode(PARITY_REQUEST);
  const expectedResponseBytes = encode(PARITY_RESPONSE);
  const inputPtr = exports.gb_alloc(requestBytes.length);
  const outputPtr = exports.gb_alloc(expectedResponseBytes.length);
  check(inputPtr !== 0 && outputPtr !== 0,
    "gb_alloc provides bridge input and output buffers");
  writeBytes(inputPtr, requestBytes);
  check(exports.gb_reset(0, requestBytes.length, 0, 0) === -1,
    "gb_reset refuses a null text pointer with non-zero length");
  const invalidPtr = exports.gb_alloc(2);
  check(invalidPtr !== 0, "gb_alloc provides an invalid UTF-8 test buffer");
  writeBytes(invalidPtr, Uint8Array.from([0xff, 0xfe]));
  check(exports.gb_reset(invalidPtr, 2, 0, 0) === -1, "gb_reset refuses invalid UTF-8 document bytes");
  exports.gb_free(invalidPtr, 2);
  check(exports.gb_reset(0, 0, 0, 0) === 0, "gb_reset accepts an empty document");
  const draftBytes = encode("Draft");
  const draftPtr = exports.gb_alloc(draftBytes.length);
  check(draftPtr !== 0, "gb_alloc provides the reset document buffer");
  writeBytes(draftPtr, draftBytes);
  check(exports.gb_reset(draftPtr, draftBytes.length, 0, 0) === 0,
    "gb_reset installs authoritative text and revision 0");
  check(exports.gb_process(0, requestBytes.length, outputPtr, expectedResponseBytes.length, 9, 0, 5, 0) === -1,
    "gb_process refuses a null input pointer");
  check(exports.gb_process(inputPtr, requestBytes.length, 0, expectedResponseBytes.length, 9, 0, 5, 0) === -1,
    "gb_process refuses a null output pointer");
  check(exports.gb_process(inputPtr, 0, outputPtr, expectedResponseBytes.length, 9, 0, 5, 0) === -1,
    "gb_process refuses zero-length input");
  check(exports.gb_process(inputPtr, requestBytes.length, outputPtr, 0, 9, 0, 5, 0) === -1,
    "gb_process refuses zero output capacity");
  check(exports.gb_process(inputPtr, requestBytes.length, outputPtr, expectedResponseBytes.length, 9, 5, 0, 0) === -1,
    "gb_process refuses reversed selection bounds");
  check(exports.gb_process(inputPtr, requestBytes.length, outputPtr, 1, 9, 0, 5, 0) ===
    -expectedResponseBytes.length,
    "gb_process reports negative required capacity for a short output buffer");
  check(exports.gb_reset(draftPtr, draftBytes.length, 0, 0) === 0,
    "gb_reset restores the initial state after a short-output refusal");
  writeBytes(outputPtr, new Uint8Array(expectedResponseBytes.length).fill(0xaa));
  const responseWritten = exports.gb_process(inputPtr, requestBytes.length, outputPtr,
    expectedResponseBytes.length, 9, 0, 5, 0);
  check(responseWritten === expectedResponseBytes.length,
    "gb_process applies the encoded parity edit and writes the normalized response");
  const responseBytes = readBytes(outputPtr, responseWritten);
  const responseText = decode(responseBytes);
  check(responseText === PARITY_RESPONSE,
    "gb_process normalized response matches the pinned host parity fixture");
  check(responseText.includes("outcome=applied:true") &&
    responseText.includes("save=not-saved") && responseText.includes("rev=1") &&
    responseText.includes("text=46696e616c"),
    "gb_process normalized response preserves outcome/save/revision/text invariants");
  // Start from the same reset state again and prove bit-for-bit determinism.
  check(exports.gb_reset(draftPtr, draftBytes.length, 0, 0) === 0,
    "gb_reset restores the same initial state for determinism");
  writeBytes(outputPtr, new Uint8Array(expectedResponseBytes.length).fill(0x55));
  const repeatedWritten = exports.gb_process(inputPtr, requestBytes.length, outputPtr,
    expectedResponseBytes.length, 9, 0, 5, 0);
  check(repeatedWritten === responseWritten &&
    readBytes(outputPtr, repeatedWritten).every((byte, index) => byte === responseBytes[index]),
    "gb_process response is byte-for-byte deterministic after reset");
  const invalidRequestBytes = encode(INVALID_RANGE_REQUEST);
  const invalidInputPtr = exports.gb_alloc(invalidRequestBytes.length);
  const invalidOutputPtr = exports.gb_alloc(256);
  check(invalidInputPtr !== 0 && invalidOutputPtr !== 0,
    "gb_alloc provides buffers for the untrusted byte-range refusal proof");
  check(exports.gb_reset(draftPtr, draftBytes.length, 0, 0) === 0,
    "gb_reset restores Draft before the untrusted byte-range check");
  writeBytes(invalidInputPtr, invalidRequestBytes);
  const invalidWritten = exports.gb_process(invalidInputPtr, invalidRequestBytes.length,
    invalidOutputPtr, 256, 9, 0, 5, 0);
  const invalidResponse = decode(readBytes(invalidOutputPtr, invalidWritten));
  check(invalidWritten > 0 && invalidResponse === INVALID_RANGE_RESPONSE,
    "gb_process refuses an out-of-bounds byte range without mutating text or revision");
  check(invalidResponse.includes("outcome=rejected:invalid-text-range") &&
    invalidResponse.includes("save=not-saved") && invalidResponse.includes("rev=0") &&
    invalidResponse.includes("text=4472616674"),
    "untrusted byte-range refusal preserves not-saved/source-text invariants");
  exports.gb_free(invalidInputPtr, invalidRequestBytes.length);
  exports.gb_free(invalidOutputPtr, 256);
  exports.gb_free(draftPtr, draftBytes.length);
  exports.gb_free(inputPtr, requestBytes.length);
  exports.gb_free(outputPtr, expectedResponseBytes.length);
  console.log(`wasm-runtime-smoke: OK (${checks.length} checks)`);
  for (const message of checks) console.log(`  [PASS] ${message}`);
}
main().catch((error) => {
  console.error(`wasm-runtime-smoke: FAIL: ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
});
