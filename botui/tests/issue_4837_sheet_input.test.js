"use strict";

const { test } = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const path = require("node:path");
const read = name => fs.readFileSync(path.join(__dirname, "../ui/suite/sheet/js", name));

test("shipped worker and Wasm follow the native selection fixtures", async () => {
  let response;
  const self = { postMessage: data => { response = data; } };
  const fetch = async url => ({
    ok: url === "/suite/sheet/js/sheet-input.wasm",
    arrayBuffer: () => read("sheet-input.wasm")
  });
  vm.runInNewContext(read("sheet-input-worker.js"), { self, fetch });
  async function edit(text, start, end = start, command = 0) {
    await self.onmessage({ data: { id: 1, text, start, end, command } });
    return { ...response };
  }
  let text = '=SUM(B2:C5)+"B2"', caret = 6;
  for (const [ref, pos] of [["$B$2",7],["B$2",6],["$B2",7],["B2",6]]) {
    const result = await edit(text, caret);
    assert.deepEqual(result, { id: 1, changed: true, start: pos, end: pos,
      text: '=SUM(' + ref + ':C5)+"B2"' });
    ({text, start: caret} = result);
  }
  assert.equal((await edit(text, 14)).changed, false);
  assert.equal((await edit(text, 5, 10)).changed, false);
  assert.equal((await edit(text, 9)).text, '=SUM(B2:$C$5)+"B2"');
  const prefix = '="😀"&\'Q1\'\'s data\'!';
  assert.deepEqual(await edit(prefix+"b2", prefix.length, prefix.length+2), {
    id: 1, changed: true, text: prefix+"$b$2", start: prefix.length, end: prefix.length+4
  });
  assert.equal((await edit(prefix+"b2", 3)).changed, false);
  assert.deepEqual(await edit("first second", 5, 6, 1), {
    id: 1, changed: true, text: "first\nsecond", start: 6, end: 6
  });
});

function harness(Worker) {
  const writes = [];
  const editor = Object.assign(new EventTarget(), {
    tagName: "TEXTAREA", value: "", isConnected: true, selectionStart: 0, selectionEnd: 0,
    setSelectionRange(start,end) { this.selectionStart = start; this.selectionEnd = end; },
    blur() { this.dispatchEvent(new Event("blur")); }
  });
  const document = Object.assign(new EventTarget(), {
    readyState: "loading", activeElement: editor,
    getElementById: id => id === "formulaInput" ? editor : null,
    querySelectorAll: () => [], querySelector: () => null
  });
  const grid = { selectedRow: 0, selectedCol: 0, cells: new Map(), requestRange() {} };
  const D = {
    virtualGrid: grid, GridProto: {}, colName: () => "A", currentSheetId: () => "sheet",
    SheetAPI: { async updateCell(ref, text) { writes.push([ref,text]); return { success: true }; } }
  };
  const window = Object.assign(new EventTarget(), { SheetDefaults: D });
  const context = vm.createContext({ window, document, Event, setTimeout, clearTimeout, Worker });
  for (const file of ["04_cell_input", "04_grid_editing", "04a_grid_keyboard", "06_boot"]) {
    vm.runInContext(read("constants/" + file + ".js"), context);
  }
  window.initToolbar();
  editor.dispatchEvent(new Event("focus"));
  function press(key, options) {
    editor.dispatchEvent(Object.assign(new Event("keydown", { cancelable: true }), { key }, options));
  }
  return { writes, editor, press, grid, window, document };
}

test("formula bar inserts locally, ignores IME, commits once, cancels on Escape", () => {
  const { editor, writes, press } = harness();
  editor.value = "first";
  editor.setSelectionRange(5,5);
  press("Enter", { isComposing: true });
  press("Enter", { altKey: true });
  assert.equal(editor.value, "first\n");
  assert.equal(editor.selectionEnd, 6);
  assert.deepEqual(writes, []);
  editor.value += "second";
  press("Enter");
  editor.blur();
  assert.deepEqual(writes, [["A1","first\nsecond"]]);
  editor.dispatchEvent(new Event("focus"));
  press("Enter", { altKey: true });
  press("Escape");
  assert.equal(editor.value,"first\nsecond");
  assert.equal(writes.length, 1);
});

test("unavailable and late workers cannot overwrite or commit input", () => {
  let worker;
  class Delayed {
    constructor() { worker = this; }
    postMessage({id}) { this.id = id; }
  }
  for (const Worker of [undefined, Delayed]) {
    const { editor, writes, press } = harness(Worker);
    editor.value = "=B2";
    editor.setSelectionRange(2,2);
    press("F4");
    assert.equal(editor.value, "=B2");
    editor.value = "=B2+1";
    editor.dispatchEvent(new Event("input"));
    worker?.onmessage({data: { id: worker.id, changed: true, text: "=$B$2", start: 3, end: 3 }});
    assert.equal(editor.value, "=B2+1");
    assert.deepEqual(writes, []);
  }
});

test("in-cell editor defers its write, keeps Tab navigation and cancels on Escape", () => {
  const {grid, writes, window, document} = harness();
  const node = {};
  const cell = Object.assign(new EventTarget(), {
    dataset: {row:"0", col:"0", ref:"A1", origVal:""}, style: {},
    textContent:"first", firstChild:node, contains: n => n === node, appendChild() {},
    blur() { grid.onCellBlur({target:cell}); }
  });
  const cursor = { anchorNode:node, focusNode:node, anchorOffset:5, focusOffset:5, rangeCount:1,
    setBaseAndExtent(_, start, __, end) { this.anchorOffset = start; this.focusOffset = end; } };
  document.createRange = () => ({
    selectNodeContents() {}, setEnd(_, end) { this.end = end; },
    toString() { return cell.textContent.slice(0, this.end); }
  });
  document.createElement = () => ({});
  window.getSelection = () => cursor;
  grid.editingCell = cell;
  grid.totalCols = 2;
  let selected;
  grid.selectCell = (row,col) => { selected = [row,col]; };
  function press(key, options) {
    grid.handleGridKeyDown({target:cell, key, preventDefault() {}, stopPropagation() {}, ...options},grid);
  }
  press("Enter", { isComposing:true });
  press("Enter", { altKey:true });
  assert.equal(cell.textContent, "first\n");
  assert.equal(cursor.anchorOffset, 6);
  assert.equal(grid.editingCell, cell);
  assert.equal(writes.length, 0);
  cell.textContent += "second";
  press("Enter");
  assert.deepEqual(writes, [["A1","first\nsecond"]]);
  grid.editingCell = cell;
  cell.dataset.origVal = cell.textContent;
  press("Enter", { altKey:true });
  press("Escape");
  assert.equal(cell.textContent, "first\nsecond");
  grid.editingCell = cell;
  press("Tab");
  assert.deepEqual(selected, [0,1]);
  assert.equal(writes.length, 1);
});

test("default and width-aware grid renderers restore two lines and clear recycled nodes", () => {
  const document = require("./lib/mini_dom").createDocument();
  const node = document.createElement("div");
  node.className = "vg-cell";
  const grid = {
    cells:new Map(), totalRows:2, totalCols:1, colWidthOf:() => 96, colXOf:() => 48,
    visibleColRange:() => ({start:0,end:1})
  };
  const window = {
    SheetCore:{wsIndex:() => 0, getGrid:() => grid},
    SheetDefaults:{virtualGrid:grid, GridProto:{}, rTop:r => r * 24, rH:() => 24, colName:() => "A"}
  };
  const context = vm.createContext({document,window});
  vm.runInContext(read("modules-sheet-advanced/14_widths_a.js"), context);
  vm.runInContext(read("constants/03_grid_render.js"), context);
  grid.getOrCreateNode = () => node;
  const baseRender = grid.renderRow;
  for (const useWidths of [false,true]) {
    if (useWidths) window.__SheetWidths.patchRender();
    assert.equal(grid.renderRow !== baseRender, useWidths);
    grid.cells.set("0,0", {value:"first\nsecond"});
    grid.renderRow(0);
    assert.equal(node.textContent, "first\nsecond");
    assert.equal(node.classList.contains("multiline"), true);
    grid.renderRow(1);
    assert.equal(node.classList.contains("multiline"), false);
  }
});
