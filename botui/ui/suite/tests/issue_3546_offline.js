#!/usr/bin/env node
"use strict";

/*
 * #3546 — Photos wallpaper preview and undo.
 *
 * The lightbox previews fit/fill and position without touching the desktop;
 * "Set as background" stores a per-user preference; undo restores the previous
 * background (built-in or personal photo) without writing to the source image.
 *
 * Offline only: the real wallpaper and lightbox modules run in the tiny shared
 * DOM sandbox with a localStorage map and a stubbed Drive blob reader.
 *
 * Run: node botui/ui/suite/tests/issue_3546_offline.js
 */

const assert = require("assert");
const h = require("./webtest-apps/00_harness");

const IDS = [
  "gb-photos", "photosGrid", "photosLightbox", "photosLbImg", "photosLbClose",
  "photosLbFit", "photosLbFill", "photosLbPosition", "photosLbApply", "photosLbUndo",
  "photosLbStatus", "photosWallpaperGrid", "photosWallpaperCanvas", "photosWallpaperName",
  "photosWallpaperStatus", "photosWallpaperCrop", "photosWallpaperFit",
  "photosWallpaperSet", "photosWallpaperReset", "photosWallpaperUndo",
];

function boot(opts) {
  opts = opts || {};
  const data = opts.data || {};
  const events = [];
  const listeners = {};
  const user = opts.user || "user-a";
  const doc = h.makeDocument({ readyState: "complete", ids: IDS });
  const sandbox = {
    window: {}, document: doc,
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
      setItem: function (key, value) { data[key] = String(value); },
      removeItem: function (key) { delete data[key]; },
    },
    console: { warn: function () {}, error: function () {}, log: function () {} },
    JSON: JSON, Date: Date, Array: Array, Set: Set, Map: Map, Promise: Promise,
    gbT: function (key, fallback, params) {
      let text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach(function (name) {
        text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    },
    CustomEvent: function (type, init) { this.type = type; this.detail = init && init.detail; },
    dispatchEvent: function (event) { events.push(event); return true; },
    addEventListener: function (type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    GBAuthGuard: {
      isAuthenticated: function () { return opts.auth !== false; },
      getUser: function () { return { id: user }; },
    },
    GBPhotos: {
      blobUrlFor: function (path) { return Promise.resolve("blob:" + path); },
    },
  };
  sandbox.window = sandbox;
  h.loadScript("photos/modules/01_wallpapers.js", sandbox);
  h.loadScript("photos/modules/02_lightbox.js", sandbox);
  sandbox.GBPhotosWallpapers.init();
  return { sandbox: sandbox, doc: doc, data: data, events: events };
}

function element(built, id) { return built.doc.getElementById(id); }

function click(built, id) { element(built, id).click(); }

describe();
async function describe() {
  // ---- preview: fit/fill/position are preview-only -------------------------
  const first = boot();
  const lb = first.sandbox.GBPhotosLightbox;
  assert(lb && typeof lb.open === "function", "the photo lightbox is loaded");
  await lb.open({ path: "drive/a.jpg", name: "a.jpg" });
  assert.strictEqual(first.data["gb-wallpaper"], undefined, "opening the preview must not change the desktop");
  assert.strictEqual(element(first, "photosLbStatus").textContent.indexOf("Preview only"), 0,
    "the preview explains that the desktop is unchanged");

  click(first, "photosLbFit");
  assert.strictEqual(element(first, "photosLbImg").style.objectFit, "contain", "Fit previews contain");
  click(first, "photosLbFill");
  assert.strictEqual(element(first, "photosLbImg").style.objectFit, "cover", "Fill previews cover");

  element(first, "photosLbPosition").value = "top";
  element(first, "photosLbPosition").dispatchEvent({ type: "change", target: element(first, "photosLbPosition"), preventDefault: function () {} });
  click(first, "photosLbFit");
  click(first, "photosLbApply");

  const applied = JSON.parse(first.data["gb-wallpaper-photo:user-a"]);
  assert.strictEqual(applied.path, "drive/a.jpg", "the source path is stored, not rewritten");
  assert.strictEqual(applied.fit, "contain", "the previewed fit is applied");
  assert.strictEqual(applied.position, "top", "the previewed position is applied");
  assert.strictEqual(first.data["gb-wallpaper"], "photo", "the per-user photo wallpaper is active");
  assert.strictEqual(first.sandbox.document.body.style.backgroundImage, 'url("blob:drive/a.jpg")',
    "the photo paints the desktop");
  assert(first.events.some(function (event) {
    return event.type === "gb-wallpaper-changed" && event.detail && event.detail.name === "photo";
  }), "the desktop is notified of the photo wallpaper");
  assert(element(first, "photosLbUndo").hidden === false, "undo is offered after a change");
  assert(h.readFile("photos/modules/01_wallpapers.js").indexOf("/api/files/write") === -1,
    "wallpaper changes never write the source image");
  assert(h.readFile("photos/modules/02_lightbox.js").indexOf("/api/files/write") === -1,
    "the lightbox never writes the source image");

  // ---- undo restores the built-in that was active before the photo ---------
  assert.strictEqual(first.sandbox.GBPhotosWallpapers.undoLast(), true, "undo restores the previous background");
  assert.strictEqual(first.data["gb-wallpaper"], "default", "undo returns to the bundled default");
  assert.strictEqual(first.data["gb-wallpaper-photo:user-a"], undefined, "the photo record is removed on undo");
  assert.strictEqual(first.data["gb-photos-wallpaper:user-a"], "default", "the per-user record follows the undo");
  assert.strictEqual(first.sandbox.document.body.style.backgroundImage, "", "the photo paint is cleared on undo");

  // ---- undo restores a previous personal photo -----------------------------
  await lb.open({ path: "drive/a.jpg", name: "a.jpg" });
  click(first, "photosLbFit");
  click(first, "photosLbApply");
  assert.strictEqual(first.sandbox.GBPhotosWallpapers.apply("ocean"), true, "a bundled wallpaper replaces the photo");
  assert.strictEqual(first.data["gb-wallpaper"], "ocean", "the bundled wallpaper is active");
  assert.strictEqual(first.data["gb-wallpaper-photo:user-a"], undefined, "the photo record waits in the undo slot");
  assert.strictEqual(first.sandbox.GBPhotosWallpapers.undoLast(), true, "undoing a bundled wallpaper restores the photo");
  const restored = JSON.parse(first.data["gb-wallpaper-photo:user-a"]);
  assert.strictEqual(restored.path, "drive/a.jpg", "undo restores the same source path");
  assert.strictEqual(restored.fit, "contain", "undo restores the previewed fit");
  assert.strictEqual(first.sandbox.document.body.style.backgroundImage, 'url("blob:drive/a.jpg")',
    "undo paints the previous photo again");

  // ---- another account neither inherits nor undoes the previous photo ------
  const shared = JSON.parse(JSON.stringify(first.data));
  shared["gb-user-data"] = JSON.stringify({ id: "user-b" });
  shared["gb-wallpaper-previous"] = JSON.stringify({
    kind: "photo", owner: "user-a", photo: { path: "drive/a.jpg", name: "a.jpg", fit: "contain", position: "top" },
  });
  const second = boot({ data: shared, user: "user-b" });
  assert.strictEqual(second.sandbox.GBPhotosWallpapers.current(), "default",
    "another account starts from the default background");
  assert.strictEqual(second.data["gb-wallpaper-photo:user-a"] !== undefined, true,
    "the first account's photo record is left untouched");
  assert.strictEqual(element(second, "photosWallpaperUndo").hidden, true,
    "another account is not offered the first account's undo");
  assert.strictEqual(second.sandbox.GBPhotosWallpapers.undoLast(), false,
    "another account cannot undo into the first account's photo");
  assert.strictEqual(second.data["gb-wallpaper"], "default", "the refused undo leaves the desktop unchanged");

  // ---- bundled preview fit/crop remain wired --------------------------------
  second.sandbox.GBPhotosWallpapers.preview("ocean");
  click(second, "photosWallpaperFit");
  assert.strictEqual(element(second, "photosWallpaperCanvas").getAttribute("data-fit"), "true",
    "Fit switches the bundled preview to contain");
  click(second, "photosWallpaperCrop");
  assert.strictEqual(element(second, "photosWallpaperCanvas").getAttribute("data-fit"), "false",
    "Crop switches the bundled preview back to cover");

  console.log("issue #3546 offline: PASS (wallpaper preview/undo keeps the source image)");
}
