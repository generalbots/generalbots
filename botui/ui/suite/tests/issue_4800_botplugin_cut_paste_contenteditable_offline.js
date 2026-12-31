#!/usr/bin/env node
"use strict";

/*
 * #4800 — BotPlugin cut/paste on contenteditable and textarea controls.
 * Reproduces the nested execCommand("cut") failure where cut reported
 * office-status-apply-failed and let the native cut overwrite clipboardData.
 * Run: node botui/ui/suite/tests/issue_4800_botplugin_cut_paste_contenteditable_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function loadOffice(extra) {
  const context = vm.createContext(Object.assign({
    URL,
    URLSearchParams,
    console,
    Date,
    location: {
      href: "https://pragmatismo.generalbots.org/suite/docs/docs.html",
      origin: "https://pragmatismo.generalbots.org",
      pathname: "/suite/docs/docs.html",
      searchParams: new URLSearchParams("")
    },
    navigator: { language: "en" },
    globalThis: null
  }, extra || {}));
  context.globalThis = context;
  for (const file of [
    "botplugin/office/00_i18n.js",
    "botplugin/office/00_shortcuts_i18n.js",
    "botplugin/office/00_core.js",
    "botplugin/office/00_selection.js",
    "botplugin/office/02_context.js",
    "botplugin/office/02_shortcuts.js"
  ]) vm.runInContext(read(file), context, { filename: file });
  return context;
}

function makeContentEditableHarness(options) {
  const opts = options || {};
  const state = {
    text: "CUT TARGET 4800",
    start: 0,
    end: 4,
    clipboard: opts.initialClipboard || "",
    events: [],
    commands: [],
    cutEvents: [],
    deleteContentsCalls: 0,
    nativeOverwrites: 0,
    prevented: false,
    nestedCutDepth: 0
  };
  const editable = {
    nodeType: 1,
    tagName: "DIV",
    isConnected: true,
    hidden: false,
    disabled: false,
    readOnly: false,
    className: "",
    id: "",
    name: "",
    style: {},
    get textContent() { return state.text; },
    set textContent(value) { state.text = String(value); },
    closest(selector) {
      return selector.indexOf("contenteditable") >= 0 ? editable : null;
    },
    getAttribute() { return null; },
    getBoundingClientRect() { return { width: 300, height: 40 }; },
    focus() { doc.activeElement = editable; },
    dispatchEvent(event) { state.events.push(event); return true; }
  };
  const textNode = { nodeType: 3, parentNode: editable, get textContent() { return state.text; } };
  const selection = {
    rangeCount: 1,
    isCollapsed: false,
    getRangeAt() { return range; },
    removeAllRanges() { selection.rangeCount = 0; },
    addRange(next) {
      range = next;
      selection.rangeCount = 1;
      selection.isCollapsed = Boolean(next.collapsed);
    }
  };
  function slice(a, b) { return state.text.slice(a, b); }
  function clonedRange() {
    return {
      commonAncestorContainer: textNode,
      get collapsed() { return state.start === state.end; },
      toString() { return slice(state.start, state.end); },
      deleteContents() {
        state.deleteContentsCalls += 1;
        state.text = slice(0, state.start) + slice(state.end);
        state.end = state.start;
        selection.isCollapsed = true;
      },
      cloneRange() { return clonedRange(); }
    };
  }
  let range = {
    commonAncestorContainer: textNode,
    get collapsed() { return state.start === state.end; },
    toString() { return slice(state.start, state.end); },
    cloneRange() { return clonedRange(); }
  };
  const listeners = {};
  const doc = {
    activeElement: editable,
    body: {},
    addEventListener(type, fn) {
      listeners[type] = listeners[type] || [];
      listeners[type].push(fn);
    },
    removeEventListener(type, fn) {
      listeners[type] = (listeners[type] || []).filter((item) => item !== fn);
    },
    querySelectorAll() { return []; },
    getElementById() { return null; },
    createTextNode(value) { return { textContent: value }; },
    execCommand(command, ui, value) {
      state.commands.push([command, ui, value]);
      if (command === "cut") {
        state.nestedCutDepth += 1;
        let prevented = false;
        const event = {
          clipboardData: {
            setData(type, data) {
              assert.strictEqual(type, "text/plain");
              state.clipboard = String(data);
            },
            getData() { return state.clipboard; }
          },
          preventDefault() { prevented = true; state.prevented = true; }
        };
        state.cutEvents.push(event);
        for (const fn of listeners.cut || []) fn(event);
        if (!prevented && opts.nativeCut !== false) {
          state.nativeOverwrites += 1;
          state.clipboard = slice(state.start, state.end);
          state.text = slice(0, state.start) + slice(state.end);
          state.end = state.start;
        }
        state.nestedCutDepth -= 1;
        return true;
      }
      if (command === "delete") {
        if (state.nestedCutDepth > 0) return false;
        state.text = slice(0, state.start) + slice(state.end);
        state.end = state.start;
        selection.isCollapsed = true;
        return true;
      }
      if (command === "insertText") {
        const inserted = String(value == null ? "" : value);
        state.text = slice(0, state.start) + inserted + slice(state.end);
        state.start += inserted.length;
        state.end = state.start;
        selection.isCollapsed = true;
        return true;
      }
      return false;
    }
  };
  doc.defaultView = {
    document: doc,
    getSelection() { return selection; },
    addEventListener() {},
    removeEventListener() {},
    InputEvent: class InputEvent {
      constructor(type, init) {
        this.type = type;
        Object.assign(this, init || {});
      }
    }
  };
  editable.ownerDocument = doc;
  return {
    doc,
    editable,
    selection,
    state,
    setSelection(start, end) {
      state.start = start;
      state.end = end;
      selection.isCollapsed = start === end;
    }
  };
}

function makeTextareaHarness() {
  const field = {
    tagName: "TEXTAREA",
    disabled: false,
    readOnly: false,
    value: "CUT TARGET 4800",
    selectionStart: 0,
    selectionEnd: 4,
    className: "",
    id: "",
    name: "",
    style: {},
    hidden: false,
    events: [],
    getAttribute() { return null; },
    getBoundingClientRect() { return { width: 300, height: 40 }; },
    focus() { doc.activeElement = field; },
    setRangeText(text, start, end) {
      const inserted = String(text);
      this.value = this.value.slice(0, start) + inserted + this.value.slice(end);
      this.selectionStart = start;
      this.selectionEnd = start + inserted.length;
    },
    dispatchEvent(event) { this.events.push(event); return true; }
  };
  const listeners = {};
  const doc = {
    activeElement: field,
    addEventListener(type, fn) {
      listeners[type] = listeners[type] || [];
      listeners[type].push(fn);
    },
    removeEventListener() {},
    querySelectorAll() { return []; },
    getElementById() { return null; },
    execCommand(command) {
      if (command === "cut") {
        const event = {
          clipboardData: {
            setData(type, data) { field.clipboard = String(data); },
            getData() { return field.clipboard || ""; }
          },
          preventDefault() { field.prevented = true; }
        };
        for (const fn of listeners.cut || []) fn(event);
        return true;
      }
      return false;
    }
  };
  doc.defaultView = {
    document: doc,
    getSelection() { return { rangeCount: 0, isCollapsed: true }; },
    InputEvent: class InputEvent {
      constructor(type, init) {
        this.type = type;
        Object.assign(this, init || {});
      }
    }
  };
  field.ownerDocument = doc;
  return { doc, field };
}

// Contenteditable: bridge cut runs inside nested execCommand("cut"); nested
// execCommand("delete") returns false, DOM range delete must still succeed.
const editableHarness = makeContentEditableHarness();
const editableContext = loadOffice({ document: editableHarness.doc, window: editableHarness.doc.defaultView });
const editableStatuses = [];
const editableController = editableContext.GBOfficeShortcuts.create({
  onStatus: (key, kind) => editableStatuses.push([key, kind])
});
editableController.attach(editableHarness.doc, editableHarness.doc.defaultView);
assert.strictEqual(editableController.legacyCut("BRIDGE CUT 4800"), true);
assert.strictEqual(editableHarness.state.text, "TARGET 4800",
  "contenteditable selection deleted");
assert.strictEqual(editableHarness.state.clipboard, "BRIDGE CUT 4800",
  "cut clipboard keeps bridge text instead of native selected text");
assert.strictEqual(editableHarness.state.prevented, true, "cut event prevented");
assert.strictEqual(editableHarness.state.nativeOverwrites, 0, "native cut did not overwrite clipboard");
assert.strictEqual(editableHarness.state.deleteContentsCalls, 1, "DOM range fallback used");
assert.deepStrictEqual(editableStatuses[editableStatuses.length - 1], ["office-status-cut", "success"]);
assert.strictEqual(editableHarness.state.events.length, 1);
assert.strictEqual(editableHarness.state.events[0].inputType, "deleteByCut");

// Contenteditable: top-level cut event prefers undo-capable execCommand("delete").
const undoHarness = makeContentEditableHarness();
const undoContext = loadOffice({ document: undoHarness.doc, window: undoHarness.doc.defaultView });
const undoStatuses = [];
const undoController = undoContext.GBOfficeShortcuts.create({
  onStatus: (key, kind) => undoStatuses.push([key, kind])
});
undoController.attach(undoHarness.doc, undoHarness.doc.defaultView);
assert.strictEqual(undoController.arm("cut", { text: "UNDO CUT" }), true);
let undoPrevented = false;
assert.strictEqual(undoController.handleCut({
  clipboardData: { setData(type, value) { undoHarness.state.clipboard = value; } },
  preventDefault() { undoPrevented = true; }
}), true);
assert.ok(undoHarness.state.commands.some((call) => call[0] === "delete"),
  "cut uses execCommand delete when not nested");
assert.strictEqual(undoHarness.state.deleteContentsCalls, 0, "DOM fallback not needed");
assert.strictEqual(undoHarness.state.text, "TARGET 4800");
assert.strictEqual(undoHarness.state.clipboard, "UNDO CUT");
assert.strictEqual(undoPrevented, true);
assert.deepStrictEqual(undoStatuses[undoStatuses.length - 1], ["office-status-cut", "success"]);

// Contenteditable paste: armed paste reads clipboard event, inserts via range,
// prevents native paste and reports pasted.
const pasteHarness = makeContentEditableHarness();
pasteHarness.setSelection(0, 4);
const pasteContext = loadOffice({ document: pasteHarness.doc, window: pasteHarness.doc.defaultView });
const pasteStatuses = [];
const pasteController = pasteContext.GBOfficeShortcuts.create({
  onStatus: (key, kind) => pasteStatuses.push([key, kind])
});
pasteController.attach(pasteHarness.doc, pasteHarness.doc.defaultView);
// Cut the selection first, then paste at the collapsed caret.
assert.strictEqual(pasteController.arm("cut", { text: "X" }), true);
let cutPrevented = false;
assert.strictEqual(pasteController.handleCut({
  clipboardData: { setData(type, value) { pasteHarness.state.clipboard = value; } },
  preventDefault() { cutPrevented = true; }
}), true);
assert.strictEqual(cutPrevented, true);
assert.strictEqual(pasteHarness.state.text, "TARGET 4800");
assert.strictEqual(pasteController.arm("paste", {}), true);
let pastePrevented = false;
assert.strictEqual(pasteController.handlePaste({
  clipboardData: { getData(type) { assert.strictEqual(type, "text/plain"); return "PASTE "; } },
  preventDefault() { pastePrevented = true; }
}), true);
assert.strictEqual(pasteHarness.state.text, "PASTE TARGET 4800");
assert.strictEqual(pastePrevented, true);
assert.strictEqual(pasteHarness.state.events[pasteHarness.state.events.length - 1].inputType, "insertText");
assert.deepStrictEqual(pasteStatuses[pasteStatuses.length - 1], ["office-status-pasted", "success"]);

// Contenteditable cut without clipboardData falls back to navigator.clipboard.writeText.
const writeHarness = makeContentEditableHarness();
const written = [];
const writeContext = loadOffice({
  document: writeHarness.doc,
  window: writeHarness.doc.defaultView,
  navigator: {
    language: "en",
    clipboard: {
      writeText(value) { written.push(String(value)); return Promise.resolve(); }
    }
  }
});
const writeStatuses = [];
const writeController = writeContext.GBOfficeShortcuts.create({
  onStatus: (key, kind) => writeStatuses.push([key, kind])
});
assert.strictEqual(writeController.arm("cut", { text: "WRITE CUT" }), true);
let writePrevented = false;
assert.strictEqual(writeController.handleCut({
  preventDefault() { writePrevented = true; }
}), true);
assert.deepStrictEqual(written, ["WRITE CUT"]);
assert.strictEqual(writeHarness.state.text, "TARGET 4800");
assert.strictEqual(writePrevented, true);
assert.deepStrictEqual(writeStatuses[writeStatuses.length - 1], ["office-status-cut", "success"]);

// Textarea cut/paste remain intact through the same bridge cut path.
const textareaHarness = makeTextareaHarness();
const textareaContext = loadOffice({ document: textareaHarness.doc, window: textareaHarness.doc.defaultView });
const textareaStatuses = [];
const textareaController = textareaContext.GBOfficeShortcuts.create({
  onStatus: (key, kind) => textareaStatuses.push([key, kind])
});
textareaController.attach(textareaHarness.doc, textareaHarness.doc.defaultView);
assert.strictEqual(textareaController.legacyCut("BRIDGE CUT 4800"), true);
assert.strictEqual(textareaHarness.field.value, "TARGET 4800");
assert.strictEqual(textareaHarness.field.clipboard, "BRIDGE CUT 4800");
assert.strictEqual(textareaHarness.field.prevented, true);
assert.deepStrictEqual(textareaStatuses[textareaStatuses.length - 1], ["office-status-cut", "success"]);
assert.strictEqual(textareaController.arm("paste", {}), true);
let textareaPastePrevented = false;
assert.strictEqual(textareaController.handlePaste({
  clipboardData: { getData() { return "[P]"; } },
  preventDefault() { textareaPastePrevented = true; }
}), true);
assert.strictEqual(textareaHarness.field.value, "[P]TARGET 4800");
assert.strictEqual(textareaPastePrevented, true);
assert.deepStrictEqual(textareaStatuses[textareaStatuses.length - 1], ["office-status-pasted", "success"]);

// Unarmed cut passes through natively; pending paste never intercepts cut.
const nativeHarness = makeContentEditableHarness({ nativeCut: true });
const nativeContext = loadOffice({ document: nativeHarness.doc, window: nativeHarness.doc.defaultView });
const nativeStatuses = [];
const nativeController = nativeContext.GBOfficeShortcuts.create({
  onStatus: (key, kind) => nativeStatuses.push([key, kind])
});
nativeController.attach(nativeHarness.doc, nativeHarness.doc.defaultView);
nativeHarness.setSelection(0, 4);
assert.strictEqual(nativeController.arm("paste", {}), true);
assert.strictEqual(nativeController.handleCut({
  clipboardData: { setData() { throw new Error("pending paste must not set clipboard"); } },
  preventDefault() { throw new Error("pending paste must not prevent cut"); }
}), false);
assert.strictEqual(nativeHarness.state.nativeOverwrites, 0);
assert.strictEqual(nativeController.pendingAction(), "paste", "paste stays armed");
// No pending paste: the cut event listener passes through natively.
nativeController.disarm();
nativeHarness.setSelection(0, 4);
assert.strictEqual(nativeHarness.doc.execCommand("cut", false, null), true);
assert.strictEqual(nativeHarness.state.prevented, false, "unarmed cut is not prevented");
assert.strictEqual(nativeHarness.state.nativeOverwrites, 1, "native cut completed");
assert.strictEqual(nativeHarness.state.clipboard, "CUT ", "native clipboard wins when unarmed");
assert.strictEqual(nativeHarness.state.text, "TARGET 4800");

console.log("issue 4800 BotPlugin cut/paste contenteditable+textarea: PASS");
