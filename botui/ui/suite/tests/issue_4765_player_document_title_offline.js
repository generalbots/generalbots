#!/usr/bin/env node
"use strict";
/* #4765 — document frames receive a localized accessible title when unnamed. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
// Stage rendering owns the document preview helper; playback only selects the
// document branch. Keep this regression coupled to the module that defines the
// behavior so a module split does not create a false failure.
const source = fs.readFileSync(path.join(root, "botui/ui/suite/player/modules/03a_stage.js"), "utf8");
const start = source.indexOf("function plShowDocument(url, name) {");
const end = source.indexOf("\nfunction plSyncActions", start);
assert.ok(start >= 0 && end > start, "document preview function remains present");
function node() {
  return {
    hidden: true,
    attrs: {},
    classList: { add() {}, remove() {} },
    setAttribute(key, value) { this.attrs[key] = String(value); },
    removeAttribute(key) { delete this.attrs[key]; },
  };
}
const viewer = node();
const frame = node();
const text = node();
const context = {
  PL_INLINE_DOCS: ["pdf", "docx", "odt"],
  plElement(id) { return ({ "document-viewer": viewer, "document-frame": frame, "document-text": text })[id]; },
  plExtension(name) { return String(name).split(".").pop().toLowerCase(); },
  plTr: (key, fallback) => key === "player-document-preview" ? "Vorschau des Dokuments" : fallback,
  plSyncControls() {},
};
vm.runInNewContext(source.slice(start, end) + "\nthis.showDocument = plShowDocument;", context);
context.showDocument("/signed-preview", "");
assert.strictEqual(frame.attrs.title, "Vorschau des Dokuments", "unnamed preview has a localized title");
context.showDocument("/signed-preview", "brief.pdf");
assert.strictEqual(frame.attrs.title, "brief.pdf", "the file name remains the title when available");

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = fs.readFileSync(path.join(root, "botlib/locales", locale, "player.ftl"), "utf8");
  assert.match(catalog, /^player-document-preview = .+$/m, `${locale} has the preview title`);
}
console.log("issue 4765 player document title: PASS");
