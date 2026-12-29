"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const noop = () => {};
const flush = () => new Promise(resolve => setImmediate(resolve));
const grid = {}, status = {}, loading = {};
const canvas = {
  getContext: () => ({ save: noop, restore: noop, scale: noop, translate: noop, drawImage: noop }),
  toBlob: cb => cb({ type: "image/png" }),
};
const nodes = { "#photosGrid": grid, "#peStatus": status, "#peLoading": loading, "#peCanvas": canvas };
const root = {
  isConnected: true, dataset: { gbFilePath: "photo.png" },
  querySelector: key => nodes[key], addEventListener: noop,
};
let response, saved = 0;
const window = {
  location: { search: "" }, gbT: key => "translated-" + key,
  __PHOTO_FILE_CTX: { test: { onSaved: () => saved++ } },
};
const context = vm.createContext({
  window, URLSearchParams,
  document: {
    readyState: "loading", addEventListener: noop, querySelector: () => root,
    getElementById: id => id === "window-body-test" ? root : null,
  },
  fetch: async () => {
    if (!response) throw new Error("private network detail");
    return response;
  },
  URL: { createObjectURL: () => "blob:test", revokeObjectURL: noop },
  Image: class {
    set src(value) { this.naturalWidth = this.naturalHeight = 40; this.onload(); }
  },
  FileReader: class { readAsDataURL() { this.result = "data:image/png;base64,YQ=="; this.onload(); } },
});
for (const file of ["photos.js", "modules/04_editor_history.js", "photos-editor.js"]) {
  vm.runInContext(fs.readFileSync(path.resolve(__dirname, "../photos", file), "utf8"), context);
}

(async () => {
  const editor = window.GBPhotoEditor;
  for (const code of [401, 403, 503, 0]) {
    const denied = code === 401 || code === 403;
    response = code && { ok: false, status: code, json: async () => { throw new Error("private"); } };
    window.GBPhotos.load();
    editor.init("test");
    await flush();
    assert.match(grid.innerHTML, denied ? /translated-photos-access-denied/ : /translated-photos-drive-error/);
    assert.match(grid.innerHTML, /photosRetry/);
    assert.doesNotMatch(grid.innerHTML, /HTTP|private/);
    assert.equal(window.GBPhotos.imagesLoaded(), false);
    assert.equal(status.textContent, denied ? "translated-photos-access-denied" : "translated-photos-load-failed");
    assert.equal(loading.textContent, status.textContent);
  }

  response = { ok: true, blob: async () => ({ type: "image/png" }) };
  editor.init("test");
  await flush();
  for (const [reply, key] of [
    [{ status: 403, ok: false }, "save-denied"],
    [{ status: 400, ok: false, json: async () => ({ code: "error-file-upload-failed", error: "private" }) }, "scan-failed"],
    [{ status: 503, ok: false, json: async () => ({ error: "private" }) }, "save-unavailable"],
    [{ ok: true, json: async () => ({ success: false }) }, "save-unavailable"],
    [null, "save-unavailable"],
    [{ ok: true, json: async () => ({ success: true }) }, "saved"],
  ]) {
    response = reply;
    editor.save();
    await flush();
    assert.equal(status.textContent, "translated-photo-editor-" + key);
    assert.equal(saved, key === "saved" ? 1 : 0);
  }
  console.log("Photos localized Drive failures and retry: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
