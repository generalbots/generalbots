"use strict";

/* #4763 — saved editor output must be applied as wallpaper, not merely reopen
 * the lightbox. This is an offline contract check for the Photos bridge. */
const fs = require("fs");
const source = fs.readFileSync(
  "botui/ui/suite/photos/modules/10_editor_bridge.js", "utf8"
);

function includes(needle, message) {
  if (!source.includes(needle)) throw new Error(message + ": missing " + needle);
}

includes('blobUrlFor(latestSaved.path, latestSaved.name, "wallpaper")', "saved image URL is resolved through the media store");
includes('wallpapers.setPhoto({ path: latestSaved.path, name: latestSaved.name, url: url })', "wallpaper preference is committed explicitly");
includes('photos-editor-wallpaper-failed', "wallpaper failures have an honest status");
includes('return false;', "wallpaper failure does not report success");
includes('root.gbPhotosLightbox.open(saved)', "saved context is reopened after apply");
includes('var next = latestSaved || activeContext', "closing the overlay preserves the saved or active context");
includes('activeContext = { path: String(context.path)', "reopening the editor records the active source context");
includes('photos-editor-wallpaper-applied', "successful wallpaper application is announced");

const assert = require("node:assert/strict");
const vm = require("node:vm");

async function checkPendingWallpaper() {
  const requests = [];
  const applied = [];
  const opened = [];
  const nodes = new Map();
  function node(selector) {
    if (!nodes.has(selector)) nodes.set(selector, {
      dataset: {}, classList: { toggle() {}, remove() {} }, setAttribute() {},
      addEventListener(event, handler) { this[event] = handler; },
    });
    return nodes.get(selector);
  }
  const root = {
    querySelector: node,
    gbPhotosLightbox: {
      getContext: () => ({ path: "source.png" }),
      close() {},
      open(photo) { opened.push(photo.path); },
    },
    gbPhotos: {
      blobUrlFor(path) {
        return new Promise((resolve, reject) => requests.push({ path, resolve, reject }));
      },
    },
  };
  const window = {
    GBPhotoEditor: { init() {} },
    GBPhotosWallpapers: {
      setPhoto(photo) { applied.push([photo.path, photo.url]); return true; },
    },
  };
  vm.runInNewContext(source, { window, document: { querySelector: () => root } });
  const bridge = root.gbPhotosEditorBridge;
  const button = node("#photosEditorWallpaper");
  bridge.open();
  const save = window.__PHOTO_FILE_CTX["photos-inline-editor"].onSaved;
  save("first.png");
  const first = button.click();
  assert.equal(requests[0].path, "first.png");
  save("second.png");
  requests[0].resolve("blob:first");
  assert.equal(await first, false);
  assert.deepEqual(applied, []);
  assert.deepEqual(opened, []);
  assert.equal(button.disabled, false);

  const second = button.click();
  assert.equal(requests[1].path, "second.png");
  save("second.png");
  const retry = button.click();
  const status = node("#photosEditorStatus").textContent;
  requests[1].reject(new Error("superseded"));
  assert.equal(await second, false);
  assert.equal(button.disabled, true);
  assert.equal(node("#photosEditorStatus").textContent, status);
  requests[2].resolve("blob:second");
  assert.equal(await retry, true);
  assert.deepEqual(applied, [["second.png", "blob:second"]]);
  assert.deepEqual(opened, ["second.png"]);

  bridge.open();
  window.__PHOTO_FILE_CTX["photos-inline-editor"].onSaved("third.png");
  const third = button.click();
  bridge.close();
  requests[3].resolve("blob:third");
  assert.equal(await third, false);
  assert.deepEqual(applied, [["second.png", "blob:second"]]);
  assert.deepEqual(opened, ["second.png", "third.png"]);
}

checkPendingWallpaper().then(() => console.log("issue 4763 Photos editor bridge wallpaper: PASS"));
