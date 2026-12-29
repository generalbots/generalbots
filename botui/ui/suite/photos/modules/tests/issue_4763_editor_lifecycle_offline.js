"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const images = [], requests = [], readers = [];
const noop = () => {};
const ctx = { save: noop, restore: noop, translate: noop, scale: noop, drawImage: noop };
const canvas = { getContext: () => ctx, toBlob: callback => callback({ type: "image/png" }) };
function button() {
  return { setAttribute: noop, addEventListener(event, handler) { this[event] = handler; } };
}
const nodes = { "#peLoading": {}, "#peStatus": {}, "#peCanvas": canvas,
  "#peCompareBtn": button(), "#peCropBtn": button() };
const root = { dataset: {}, querySelector: key => nodes[key], addEventListener: noop };
const window = { location: { search: "" } };
const context = vm.createContext({
  window, URLSearchParams,
  document: { getElementById: id => id === "window-body-test" ? root : null },
  URL: { createObjectURL: () => "blob:test", revokeObjectURL: noop },
  Image: class {
    constructor() { this.naturalWidth = 80; this.naturalHeight = 40; images.push(this); }
  },
  FileReader: class { readAsDataURL() { readers.push(this); } },
  fetch(url) {
    requests.push(url);
    return Promise.resolve({ ok: true, blob: async () => ({ type: "image/png" }) });
  },
});
for (const file of ["modules/04_editor_history.js", "photos-editor.js"]) {
  vm.runInContext(fs.readFileSync(path.resolve(__dirname, "../..", file), "utf8"), context);
}
const editor = window.GBPhotoEditor;
async function open(name) {
  root.dataset.gbFilePath = name;
  editor.init("test");
  await new Promise(resolve => setImmediate(resolve));
  return images.at(-1);
}

(async () => {
  const first = await open("first.png");
  const second = await open("second.png");
  second.onload();
  first.naturalWidth = 100;
  first.onload();
  assert.equal(canvas.width, 80, "old decode cannot repaint the current photo");
  nodes["#peCropBtn"].click();
  assert.equal(canvas.width, 40);
  nodes["#peCompareBtn"].pointerdown({});
  assert.equal(canvas.width, 80, "compare shows the uncropped original");
  nodes["#peCompareBtn"].pointerup();
  assert.equal(canvas.width, 40);
  editor.save();
  editor.discard("test");
  assert.equal(canvas.width, 0);
  const third = await open("third.png");
  readers[0].onload();
  assert.equal(requests.includes("/api/files/write"), false, "discard cancels pending encoding");
  assert.equal(nodes["#peLoading"].hidden, false);
  third.onerror();
  assert.match(nodes["#peStatus"].textContent, /decode/);
  assert.equal(canvas.width, 0);
  console.log("issue 4763 Photos editor lifecycle: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
