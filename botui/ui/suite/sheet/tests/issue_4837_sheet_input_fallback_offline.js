#!/usr/bin/env node
"use strict";
/*
 * #4837 — offline contract for the shipped F4/Alt+Enter input worker fallback,
 * both editor surfaces and the shared Rust/WASM fixture values.
 * Run: node botui/ui/suite/sheet/tests/issue_4837_sheet_input_fallback_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const SHEET = path.resolve(__dirname, "..");
const ROOT = path.resolve(SHEET, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));

function workerHarness(fetchImpl) {
  const context = {
    console, Promise, RangeError, Number, String, Array, Object, Error, Boolean,
    Uint16Array, WebAssembly,
    fetch: fetchImpl || (() => Promise.reject(new Error("offline"))),
    posted: [],
  };
  context.self = context;
  context.postMessage = (message) => { context.posted.push(message); };
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/sheet/js/sheet-input-worker.js"), context,
    { filename: "sheet-input-worker.js" });
  return context;
}

async function edit(worker, text, start, end = start, command = 0) {
  const before = worker.posted.length;
  await worker.onmessage({ data: { id: 7, text, start, end, command } });
  assert.equal(worker.posted.length, before + 1, "one reply per request");
  return plain(worker.posted[worker.posted.length - 1]);
}

(async () => {
  // Missing wasm binary (or a failed fetch) must still run the same fixtures.
  for (const failure of [
    () => Promise.reject(new Error("offline")),
    () => Promise.resolve({ ok: false, arrayBuffer: () => { throw new Error("missing"); } }),
  ]) {
    const worker = workerHarness(failure);
    let text = '=SUM(B2:C5)+"B2"';
    let caret = 6;
    for (const [reference, column] of [["$B$2", 7], ["B$2", 6], ["$B2", 7], ["B2", 6]]) {
      const result = await edit(worker, text, caret);
      assert.deepEqual(result, {
        id: 7, changed: true, start: column, end: column,
        text: '=SUM(' + reference + ':C5)+"B2"',
      });
      text = result.text;
      caret = result.start;
    }
    const literal = await edit(worker, text, 14);
    assert.equal(literal.changed, false, "caret inside quoted B2 must not cycle");
    const crossing = await edit(worker, text, 5, 10);
    assert.equal(crossing.changed, false, "selection outside one reference must not cycle");
    const rangeCaret = await edit(worker, text, 9);
    assert.equal(rangeCaret.text, '=SUM(B2:$C$5)+"B2"');
    assert.equal(rangeCaret.changed, true);
    assert.equal((await edit(worker, "=LOG10(A2)", 3)).changed, false, "function name is not a reference");
    assert.equal((await edit(worker, '="oops+A1', 9)).changed, false, "unterminated string is untouched");
    assert.equal((await edit(worker, "=B2", 2, 2, 0)).changed, true);
    assert.equal((await edit(worker, "plain B2", 6)).changed, false, "non-formula text is untouched");

    const prefix = '="😀"&\'Q1\'\'s data\'!';
    const quoted = await edit(worker, prefix + "b2", prefix.length, prefix.length + 2);
    assert.deepEqual(quoted, {
      id: 7, changed: true, text: prefix + "$b$2",
      start: prefix.length, end: prefix.length + 4,
    });
    assert.equal((await edit(worker, prefix + "b2", 3)).changed, false,
      "a caret inside a surrogate pair is refused, not split");

    const line = await edit(worker, "first second", 5, 6, 1);
    assert.deepEqual(line, {
      id: 7, changed: true, text: "first\nsecond", start: 6, end: 6,
    });
    const repeatedBreak = await edit(worker, "a\nb", 1, 2, 1);
    assert.equal(repeatedBreak.changed, false, "replacing LF with LF is a no-op");
    assert.equal(repeatedBreak.start, 2);
    const oversized = await edit(worker, "=" + "A".repeat(32767), 0);
    assert.equal(oversized.changed, false, "the 32767 UTF-16 WASM budget is enforced");
  }

  const workerSource = read("botui/ui/suite/sheet/js/sheet-input-worker.js");
  assert.match(workerSource, /fetch\("\/suite\/sheet\/js\/sheet-input\.wasm"\)/);
  assert.match(workerSource, /function fallbackEdit\(/);
  assert.equal(workerSource.includes("/api/"), false, "the input worker never writes or saves");

  const input = read("botui/ui/suite/sheet/js/constants/04_cell_input.js");
  assert.match(input, /\/suite\/sheet\/js\/sheet-input-worker\.js"/);
  assert.match(input, /command: 0/);
  assert.match(input, /key !== "F4"/);
  assert.match(input, /e\.key === "Enter" && e\.altKey/);
  assert.match(input, /isComposing/);
  assert.match(input, /dispatchEvent\(new Event\("input"/);

  const keyboard = read("botui/ui/suite/sheet/js/constants/04a_grid_keyboard.js");
  assert.ok(keyboard.indexOf("D.handleCellInput(e, cell)") >= 0 &&
    keyboard.indexOf("D.handleCellInput(e, cell)") < keyboard.indexOf('key === "Enter" || key === "Tab"'),
    "Alt+Enter/F4 runs before the generic grid Enter commit");
  const boot = read("botui/ui/suite/sheet/js/constants/06_boot.js");
  assert.match(boot, /D\.handleCellInput\(e, formulaInput\)/);
  assert.match(read("botui/ui/suite/sheet/sheet.html"), /\/suite\/sheet\/js\/constants\/04_cell_input\.js/);

  // The native Rust module exposes the same command set the worker mirrors.
  const rust = read("botserver/crates/botsheet-core/src/engine/cell_input.rs");
  assert.match(rust, /pub fn edit_cell_input\(text: &str, start: usize, end: usize, command: Command\)/);
  assert.match(rust, /for \(reference, offset\) in \[\("\$B\$2", 7\), \("B\$2", 6\), \("\$B2", 7\), \("B2", 6\)\]/);
  console.log("issue_4837_sheet_input_fallback_offline: OK");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
