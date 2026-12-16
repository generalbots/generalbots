#!/usr/bin/env node
"use strict";

/*
 * #4028 — Notepad had no way to export the live note or a selection as UTF-8.
 *
 * Boots the shipped notepad.js and 26_export.js in a tiny DOM with local
 * storage, Blob/object-URL and download-anchor fixtures. Verifies:
 *   - selected excerpt and whole note encode exactly (newlines, accents, emoji,
 *     trailing spaces) as text/plain;charset=utf-8;
 *   - the snapshot, scope and filename are captured before naming and stay
 *     immutable while the note is edited or switched;
 *   - an empty selection never silently falls back to a whole-note export;
 *   - Cancel restores focus, scroll, selection and content;
 *   - a failed local save remains reported after export;
 *   - a missing download API exposes the manual copy alternative;
 *   - object URLs are released after the handoff, with zero network requests.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4028_notepad_export_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
let passed = 0;

function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

class El {
  constructor(id) {
    this.id = id || "";
    this.value = "";
    this.textContent = "";
    this._html = "";
    this.hidden = false;
    this.disabled = false;
    this.checked = false;
    this.dataset = {};
    this.style = {};
    this.children = [];
    this.parentNode = null;
    this.listeners = {};
    this.selectionStart = 0;
    this.selectionEnd = 0;
    this.scrollTop = 0;
    this.scrollHeight = 400;
  }
  set innerHTML(v) {
    this._html = String(v || "");
    this.children = [];
  }
  get innerHTML() { return this._html; }
  addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
  dispatch(type, event) {
    (this.listeners[type] || []).forEach((fn) => fn.call(this, event || { type: type, target: this }));
  }
  click() { this.dispatch("click", { type: "click", target: this, preventDefault() {} }); }
  appendChild(child) {
    child.parentNode = this;
    this.children.push(child);
    return child;
  }
  removeChild(child) {
    const i = this.children.indexOf(child);
    if (i !== -1) this.children.splice(i, 1);
    child.parentNode = null;
    return child;
  }
  focus() { this.focused = true; this.lastFocused = true; }
  setSelectionRange(start, end) {
    this.selectionStart = start;
    this.selectionEnd = end;
    this.selectionCalls = (this.selectionCalls || 0) + 1;
  }
}

function boot(options) {
  const cfg = options || {};
  const ids = {};
  const root = new El("gb-notepad-root");
  root.classList = {};
  root.querySelector = (selector) => ids[selector.replace(/^#/, "")] || null;
  ids["gb-notepad-root"] = root;
  [
    "gb-notepad-files", "gb-notepad-text", "gb-notepad-status", "gb-notepad-retry",
    "gb-notepad-new", "gb-notepad-del", "gb-notepad-export", "gb-notepad-export-panel",
    "gb-notepad-export-name", "gb-notepad-export-summary", "gb-notepad-export-status",
    "gb-notepad-export-download", "gb-notepad-export-cancel", "gb-notepad-export-close-btn",
    "gb-notepad-export-manual", "gb-notepad-export-entire", "gb-notepad-export-selection",
  ].forEach((id) => { ids[id] = new El(id); });
  ids["gb-notepad-export-panel"].hidden = true;
  ids["gb-notepad-export-manual"].hidden = true;
  ids["gb-notepad-retry"].hidden = true;
  ids["gb-notepad-export-entire"].checked = true;
  ids["gb-notepad-export-selection"].checked = false;

  const storageData = new Map();
  const article = "Turno manhã";
  const noteText = "Linha um café\nSegunda linha 🚀  \nTerceira linha";
  storageData.set("gb-notepad-index:anonymous", JSON.stringify({
    [article]: noteText,
    "Outra nota": "Conteúdo da outra nota",
  }));
  storageData.set("gb-notepad-last:anonymous", article);
  storageData.set("gb-notepad-caret:anonymous", JSON.stringify({}));
  let failWrites = false;
  const writes = [];
  const localStorage = {
    getItem(key) { return storageData.has(key) ? storageData.get(key) : null; },
    setItem(key, value) {
      if (failWrites) { const err = new Error("QuotaExceededError"); err.name = "QuotaExceededError"; throw err; }
      writes.push({ key: key, value: String(value) });
      storageData.set(key, String(value));
    },
    removeItem(key) { storageData.delete(key); },
  };

  const anchors = [];
  const blobs = [];
  const createdUrls = [];
  const revokedUrls = [];
  class FakeBlob {
    constructor(parts, opts) {
      this.parts = parts.map((part) => String(part));
      this.type = opts && opts.type ? opts.type : "";
      blobs.push(this);
    }
  }
  const URLStub = {
    createObjectURL(blob) {
      const url = "blob:notepad/" + (createdUrls.length + 1);
      createdUrls.push({ url: url, blob: blob });
      return url;
    },
    revokeObjectURL(url) { revokedUrls.push(url); },
  };
  if (cfg.noObjectUrl) URLStub.createObjectURL = undefined;

  const docListeners = {};
  let networkCalls = 0;
  const document = {
    readyState: "complete",
    body: new El("body"),
    documentElement: { lang: "pt-BR" },
    getElementById(id) { return ids[id] || null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
    createElement(tag) {
      if (String(tag).toLowerCase() === "a") {
        const anchor = new El("a");
        anchor.style = {};
        anchor.click = function () {
          anchors.push({ href: this.href, download: this.download, rel: this.rel });
        };
        return anchor;
      }
      return new El(tag);
    },
    hasFocus() { return true; },
  };

  const translations = {
    "en": { "notepad-export-summary": "Will export { $scope } as { $filename }", "notepad-export-done": "Exported { $filename }" },
    "pt-BR": {
      "notepad-export-summary": "Será exportado { $scope } como { $filename }",
      "notepad-export-done": "Exportado { $filename }",
      "notepad-export-selected": "Texto selecionado",
      "notepad-export-entire": "Nota inteira",
      "notepad-export-empty-selection": "Selecione um texto antes de exportar uma seleção.",
      "notepad-export-unsupported": "O download direto não está disponível. Copie o texto exportado abaixo.",
    },
  };
  const windowObj = {
    document: document,
    localStorage: localStorage,
    URL: URLStub,
    console: console,
    setTimeout(fn, ms) { timers.push({ fn: fn, ms: ms }); return timers.length; },
    clearTimeout() {},
    gbT(key, fallback, params) {
      let text = (translations[cfg.locale || "pt-BR"] && translations[cfg.locale || "pt-BR"][key]) || fallback;
      Object.keys(params || {}).forEach((name) => {
        text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    },
    gbLogError() {},
    GBModal: {
      prompt(title, initial, cb) {
        cb(Object.prototype.hasOwnProperty.call(cfg, "promptName") ? cfg.promptName : initial);
      },
      confirm(title, cb) { cb(); },
    },
  };
  const timers = [];
  const sandbox = {
    window: windowObj,
    document: document,
    localStorage: localStorage,
    console: console,
    Promise, JSON, String, Number, Object, Array, Date, RegExp, Math,
    setTimeout(fn, ms) { timers.push({ fn: fn, ms: ms }); return timers.length; },
    clearTimeout() {},
    Blob: FakeBlob,
    URL: URLStub,
    fetch() { networkCalls += 1; throw new Error("export must not request the network"); },
  };
  sandbox.window.window = sandbox.window;
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/notepad/modules/26_export.js"), sandbox, { filename: "26_export.js" });
  vm.runInContext(read("botui/ui/suite/notepad/notepad.js"), sandbox, { filename: "notepad.js" });

  const ta = ids["gb-notepad-text"];
  const panel = ids["gb-notepad-export-panel"];
  const selectionRadio = ids["gb-notepad-export-selection"];
  const entireRadio = ids["gb-notepad-export-entire"];
  const nameInput = ids["gb-notepad-export-name"];
  const exportStatus = ids["gb-notepad-export-status"];
  const manual = ids["gb-notepad-export-manual"];
  const saveStatus = ids["gb-notepad-status"];
  const retryBtn = ids["gb-notepad-retry"];
  return {
    sandbox, window: windowObj, document, root, ids, ta, panel, selectionRadio, entireRadio,
    nameInput, exportStatus, manual, saveStatus, retryBtn,
    anchors, blobs, createdUrls, revokedUrls, writes, networkCalls: () => networkCalls,
    noteText, article,
    setFailWrites(value) { failWrites = value; },
    runLastTimer() {
      const timer = timers.pop();
      if (timer) timer.fn();
    },
    chooseScope(scope) {
      if (scope === "selection") {
        selectionRadio.disabled = false;
        selectionRadio.checked = true;
        entireRadio.checked = false;
        selectionRadio.dispatch("change");
      } else {
        entireRadio.checked = true;
        selectionRadio.checked = false;
        entireRadio.dispatch("change");
      }
    },
    openExport() { ids["gb-notepad-export"].click(); },
    createNote() { ids["gb-notepad-new"].click(); },
    download() { ids["gb-notepad-export-download"].click(); },
    cancel() { ids["gb-notepad-export-cancel"].click(); },
    lastBlobText() {
      const created = createdUrls[createdUrls.length - 1];
      assert(created, "an object URL was created");
      return Buffer.from(created.blob.parts.join(""), "utf8").toString("utf8");
    },
  };
}

function main() {
  // Locale catalogs carry every new key.
  ["notepad-export", "notepad-export-scope", "notepad-export-entire", "notepad-export-selected",
    "notepad-export-filename", "notepad-export-summary", "notepad-export-download",
    "notepad-export-done", "notepad-export-empty-selection", "notepad-export-unsupported",
    "notepad-export-manual", "notepad-name-exists"].forEach((key) => {
    LOCALES.forEach((locale) => {
      check(read("botlib/locales/" + locale + "/notepad.ftl").indexOf(key + " =") !== -1,
        locale + " carries " + key);
    });
  });

  // 1b. A duplicate name is rejected without selecting or replacing the existing note.
  let env = boot();
  const duplicateName = env.article;
  env = boot({ promptName: duplicateName });
  const duplicateBefore = env.ta.value;
  env.createNote();
  check(env.ta.value === duplicateBefore, "duplicate note creation preserves the active note text");
  check(env.saveStatus.textContent.indexOf("already exists") !== -1,
    "duplicate note creation reports the existing name");

  // 1. Export only the selected middle line, with exact UTF-8 and trailing spaces.
  env = boot();
  check(env.ta.value === env.noteText, "the live note loads into the editor");
  const middle = "Segunda linha 🚀  ";
  const start = env.noteText.indexOf("Segunda");
  const end = start + middle.length;
  env.ta.selectionStart = start;
  env.ta.selectionEnd = end;
  env.ta.scrollTop = 120;
  env.openExport();
  check(env.panel.hidden === false, "Export opens the panel");
  check(env.entireRadio.checked && !env.selectionRadio.disabled, "both scopes are offered when text is selected");
  env.chooseScope("selection");
  check(env.nameInput.value === "turno-manha-selection.txt", "the selection gets a portable suggested filename");
  check(env.ids["gb-notepad-export-summary"].textContent.indexOf("Texto selecionado") !== -1 &&
    env.ids["gb-notepad-export-summary"].textContent.indexOf("turno-manha-selection.txt") !== -1,
    "the summary states the scope and filename");
  env.download();
  check(env.anchors.length === 1 && env.anchors[0].download === "turno-manha-selection.txt",
    "the download carries the portable filename");
  check(env.blobs[0].type === "text/plain;charset=utf-8", "the Blob is UTF-8 plain text");
  check(env.lastBlobText() === middle, "the selected file decodes to only the selected text, preserving spaces and emoji");
  check(env.ta.value === env.noteText, "export leaves the note content untouched");
  check(env.ta.selectionStart === start && env.ta.selectionEnd === end,
    "export leaves the editor selection untouched");
  check(env.ta.scrollTop === 120, "export leaves the editor scroll untouched");
  check(env.createdUrls.length === 1 && env.revokedUrls.length === 0,
    "the object URL is not revoked before the download handoff");
  env.runLastTimer();
  check(env.revokedUrls.length === 1 && env.revokedUrls[0] === env.createdUrls[0].url,
    "the object URL is released after the handoff");
  check(env.networkCalls() === 0, "export uses no network request");

  // 2. Clear the selection and export the whole note explicitly.
  env.ta.selectionStart = 0;
  env.ta.selectionEnd = 0;
  env.anchors.length = 0;
  env.createdUrls.length = 0;
  env.openExport();
  check(env.selectionRadio.disabled === true, "Selected text is unavailable with an empty selection");
  check(env.entireRadio.checked === true && env.nameInput.value === "turno-manha.txt",
    "Entire note is the explicit default with its suggested filename");
  env.download();
  check(env.anchors.length === 1 && env.anchors[0].download === "turno-manha.txt",
    "the whole note downloads with the note filename");
  check(env.lastBlobText() === env.noteText,
    "the whole-note file decodes to the exact note including newlines and accents");
  check(env.ta.selectionStart === 0 && env.ta.selectionEnd === 0,
    "empty selection remains unchanged after export");
  env.runLastTimer();

  // 3. An empty selection never silently falls back to the whole note.
  env.anchors.length = 0;
  env.createdUrls.length = 0;
  env.exportStatus.textContent = "";
  env.openExport();
  env.selectionRadio.checked = true;
  env.entireRadio.checked = false;
  env.download();
  check(env.anchors.length === 0 && env.createdUrls.length === 0,
    "an empty selection refuses instead of exporting the whole note");
  check(env.exportStatus.textContent.indexOf("Selecione") !== -1,
    "the refusal explains that text must be selected");

  // 4. Cancel restores focus, scroll, selection and content.
  env = boot();
  env.ta.selectionStart = 3;
  env.ta.selectionEnd = 20;
  env.ta.scrollTop = 77;
  env.openExport();
  env.cancel();
  check(env.panel.hidden === true, "Cancel closes the export panel");
  check(env.ta.value === env.noteText, "Cancel leaves the content unchanged");
  check(env.ta.selectionStart === 3 && env.ta.selectionEnd === 20,
    "Cancel restores the selection");
  check(env.ta.scrollTop === 77, "Cancel restores the scroll position");
  check(env.ta.focused === true, "Cancel returns focus to the editor");

  // 5. Editing or switching notes while naming cannot change the captured snapshot.
  env = boot();
  env.ta.selectionStart = env.noteText.indexOf("Segunda");
  env.ta.selectionEnd = env.ta.selectionStart + middle.length;
  env.openExport();
  env.chooseScope("selection");
  const capturedName = env.nameInput.value;
  // Edit the live note and switch to another note while the panel stays open.
  env.ta.value = "Texto editado depois de abrir";
  env.ta.dispatch("input");
  env.ids["gb-notepad-files"].value = "Outra nota";
  env.ids["gb-notepad-files"].dispatch("change");
  check(env.ta.value === "Conteúdo da outra nota", "the editor switched to the other note");
  env.download();
  check(env.lastBlobText() === middle, "the export keeps the captured selection, not the edited/other note");
  check(env.anchors[0].download === capturedName, "filename and contents stay from the same captured note");
  check(env.ta.value === "Conteúdo da outra nota", "the other note is not overwritten by export");

  // 6. A failed local save remains reported after exporting.
  env = boot();
  env.setFailWrites(true);
  env.ta.value = env.noteText + "\nlinha nova";
  env.ta.dispatch("input");
  check(env.saveStatus.textContent === "Not saved — storage full" && env.retryBtn.hidden === false,
    "a failed save is reported before export");
  const writesBefore = env.writes.length;
  env.openExport();
  env.download();
  check(env.blobs.length === 1 && env.lastBlobText() === env.noteText + "\nlinha nova",
    "export uses the live buffer even when local persistence failed");
  check(env.saveStatus.textContent === "Not saved — storage full" && env.retryBtn.hidden === false,
    "the failed-save status remains after export");
  check(env.writes.length === writesBefore, "export never attempts a local save or marks persistence");
  env.runLastTimer();

  // 7. Missing download support exposes the manual copy fallback.
  env = boot({ noObjectUrl: true });
  const manualWritesBefore = env.writes.length;
  env.openExport();
  env.download();
  check(env.anchors.length === 0, "no anchor download runs without object URL support");
  check(env.manual.hidden === false && env.manual.value === env.noteText,
    "the captured text is offered for manual copy");
  check(env.exportStatus.textContent.indexOf("download direto") !== -1,
    "the manual fallback explains why direct download is unavailable");
  check(env.writes.length === manualWritesBefore, "the manual fallback does not persist or overwrite local data");

  console.log("issue_4028_notepad_export: " + passed + " checks passed");
}

main();
