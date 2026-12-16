"use strict";

/*
 * #3546 — offline contract for the non-destructive Photos wallpaper flow.
 *
 * The shipped wallpaper + lightbox modules run in a DOM sandbox. The test
 * proves a built-in preview does not change the preference, an applied choice
 * survives a reopen, undo restores the previous background, and a failed save
 * leaves both the source image and the active preference untouched.
 *
 * Run: node botui/tests/issue_3546_photos_wallpaper.test.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const dom = require("./lib/apps_dom");

const SUITE = path.resolve(__dirname, "..", "ui", "suite");
const IDS = [
  "photosWallpaperGrid", "photosWallpaperCanvas", "photosWallpaperName",
  "photosWallpaperStatus", "photosWallpaperCrop", "photosWallpaperFit",
  "photosWallpaperSet", "photosWallpaperReset", "photosWallpaperUndo",
  "photosLightbox", "photosLbImg", "photosLbClose", "photosLbFit", "photosLbFill",
  "photosLbPosition", "photosLbApply", "photosLbUndo", "photosLbStatus",
];

function boot(options) {
  const opts = options || {};
  const document = dom.makeDocument({ readyState: "complete", ids: IDS });
  IDS.forEach((id) => document.register(id));
  const storage = opts.storage || dom.memoryStorage();
  const events = [];
  const blobCalls = [];
  const failKeys = opts.failKeys || null;
  const originalSet = storage.setItem;
  const store = {
    getItem: storage.getItem,
    removeItem: storage.removeItem,
    setItem(key, value) {
      if (failKeys && failKeys.indexOf(key) !== -1) throw new Error("storage unavailable");
      originalSet(key, value);
    },
  };
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    localStorage: store,
    JSON,
    Date,
    Array,
    Set,
    Map,
    Promise,
    gbT(key, fallback, params) {
      let text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    },
    CustomEvent: function CustomEvent(type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    dispatchEvent(event) { events.push(event); return true; },
    addEventListener() {},
    GBAuthGuard: {
      isAuthenticated() { return opts.auth !== false; },
      getUser() { return { id: opts.user || "user-a" }; },
    },
    GBPhotos: {
      blobUrlFor(photoPath, name) {
        blobCalls.push({ path: photoPath, name });
        return Promise.resolve("blob:" + photoPath);
      },
    },
  };
  sandbox.window = sandbox;
  dom.runIn(sandboxContext(sandbox), "photos/modules/01_wallpapers.js");
  dom.runIn(sandboxContext(sandbox), "photos/modules/02_lightbox.js");
  sandbox.GBPhotosWallpapers.init();
  return { sandbox, document, storage, events, blobCalls };
}

// vm.runIn expects a context object; create once per sandbox and reuse.
function sandboxContext(sandbox) {
  if (!sandbox.__context) sandbox.__context = require("vm").createContext(sandbox);
  return sandbox.__context;
}

function reopen(storage, user) {
  return boot({ storage: dom.memoryStorage(storage.data), user });
}

function textOf(element) {
  return (element.textContent || "") + " " +
    (element.children || []).map((child) => textOf(child)).join(" ");
}

function previewCancelAndReopen() {
  const first = boot({ storage: dom.memoryStorage() });
  const wallpapers = first.sandbox.GBPhotosWallpapers;
  assert.strictEqual(wallpapers.current(), "default", "a fresh account starts on the default background");
  assert.strictEqual(first.storage.getItem("gb-wallpaper"), null, "a fresh account has no stored preference");

  wallpapers.preview("ocean");
  first.document.getElementById("photosWallpaperFit").click();
  assert.strictEqual(first.document.getElementById("photosWallpaperCanvas").getAttribute("data-fit"), "true",
    "the built-in preview can switch to fit");
  assert.strictEqual(first.storage.getItem("gb-wallpaper"), null,
    "previewing a built-in wallpaper changes no preference");
  assert.strictEqual(first.storage.getItem("gb-wallpaper-previous"), null,
    "a cancelled preview creates no undo entry");
  assert.strictEqual(wallpapers.current(), "default", "the active background is still the default");

  assert.strictEqual(wallpapers.apply("ocean"), true, "the previewed built-in can be applied explicitly");
  assert.strictEqual(first.storage.getItem("gb-wallpaper"), "ocean", "the applied choice is stored");
  assert.strictEqual(first.document.body.getAttribute("data-wallpaper"), "ocean",
    "the desktop carries the applied built-in");

  const second = reopen(first.storage, "user-a");
  assert.strictEqual(second.sandbox.GBPhotosWallpapers.current(), "ocean",
    "the applied background is restored after reopening");
  const tile = second.document.getElementById("photosWallpaperGrid").children
    .filter((node) => node.getAttribute("data-wallpaper-id") === "ocean")[0];
  assert(tile && tile.classList.contains("is-applied"), "the reopened grid marks the saved wallpaper");
}

function undoRestoresPrevious() {
  const app = boot({ storage: dom.memoryStorage() });
  const wallpapers = app.sandbox.GBPhotosWallpapers;
  assert.strictEqual(wallpapers.apply("ocean"), true, "apply the first built-in");
  assert.strictEqual(wallpapers.apply("forest"), true, "apply a second built-in");
  assert.strictEqual(app.storage.getItem("gb-wallpaper"), "forest", "the second choice is active");
  assert.strictEqual(wallpapers.undoLast(), true, "undo accepts the previous background");
  assert.strictEqual(app.storage.getItem("gb-wallpaper"), "ocean", "undo restores the prior built-in");
  assert.strictEqual(app.document.body.getAttribute("data-wallpaper"), "ocean",
    "undo repaints the previous background");
  assert.strictEqual(wallpapers.undoLast(), false, "undo cannot move past the recorded previous state");
}

async function previewAndApplyPhotoWithoutMutation() {
  const app = boot({ storage: dom.memoryStorage() });
  const lightbox = app.sandbox.GBPhotosLightbox;
  await lightbox.open({ path: "drive/a.jpg", name: "a.jpg" });
  assert.strictEqual(app.storage.getItem("gb-wallpaper"), null,
    "opening the photo lightbox still changes no preference");
  assert.strictEqual(app.document.getElementById("photosLbImg").style.objectFit, "cover",
    "the photo preview starts in fill/cover mode");
  app.document.getElementById("photosLbFit").click();
  assert.strictEqual(app.document.getElementById("photosLbImg").style.objectFit, "contain",
    "Fit previews contain without saving");
  app.document.getElementById("photosLbPosition").value = "top";
  app.document.getElementById("photosLbPosition").dispatchEvent({
    type: "change",
    target: app.document.getElementById("photosLbPosition"),
    preventDefault() {},
  });
  assert.strictEqual(app.storage.getItem("gb-wallpaper"), null,
    "positioning the preview changes no preference");
  app.document.getElementById("photosLbApply").click();

  const stored = JSON.parse(app.storage.getItem("gb-wallpaper-photo:user-a"));
  assert.strictEqual(stored.path, "drive/a.jpg", "the source path is stored, not rewritten");
  assert.strictEqual(stored.name, "a.jpg", "the source name is stored, not rewritten");
  assert.strictEqual(stored.fit, "contain", "the previewed fit is applied");
  assert.strictEqual(stored.position, "top", "the previewed position is applied");
  assert.strictEqual(app.sandbox.GBPhotosWallpapers.current(), "photo", "the photo is the active background");
  assert.strictEqual(app.document.body.style.backgroundImage, 'url("blob:drive/a.jpg")',
    "the photo paints the desktop");
  assert.strictEqual(app.document.getElementById("photosLbUndo").hidden, false,
    "undo is offered after applying a photo");
  assert.strictEqual(app.blobCalls.length, 1, "the source image is only read, never written");

  assert.strictEqual(app.sandbox.GBPhotosWallpapers.undoLast(), true, "undo restores the previous built-in");
  assert.strictEqual(app.storage.getItem("gb-wallpaper"), "default", "undo returns to the bundled default");
  assert.strictEqual(app.storage.getItem("gb-wallpaper-photo:user-a"), null,
    "undo removes the photo preference");
  assert.strictEqual(app.document.body.style.backgroundImage, "", "undo clears the photo paint");

  const wallpapers = fs.readFileSync(path.join(SUITE, "photos/modules/01_wallpapers.js"), "utf8");
  const box = fs.readFileSync(path.join(SUITE, "photos/modules/02_lightbox.js"), "utf8");
  assert(wallpapers.indexOf("/api/files/write") === -1 && wallpapers.indexOf("/api/files/upload") === -1,
    "the wallpaper module has no write/upload path");
  assert(box.indexOf("/api/files/write") === -1 && box.indexOf("/api/files/upload") === -1,
    "the lightbox has no write/upload path");
}

function failedSaveKeepsSourceAndPreference() {
  const storage = dom.memoryStorage();
  storage.setItem("gb-wallpaper", "mountains");
  storage.setItem("gb-wallpaper-owner", "user-a");
  storage.setItem("gb-photos-wallpaper:user-a", "mountains");
  const app = boot({
    storage,
    failKeys: ["gb-wallpaper-photo:user-a"],
  });
  const wallpapers = app.sandbox.GBPhotosWallpapers;
  assert.strictEqual(wallpapers.current(), "mountains", "the prior built-in is active before the failed save");
  const before = app.document.body.style.backgroundImage;

  const applied = wallpapers.setPhoto({
    path: "drive/keep.jpg",
    name: "keep.jpg",
    url: "blob:drive/keep.jpg",
    fit: "contain",
    position: "center",
  });
  assert.strictEqual(applied, false, "a failed photo save reports failure");
  assert.strictEqual(storage.getItem("gb-wallpaper"), "mountains",
    "a failed save leaves the prior wallpaper preference intact");
  assert.strictEqual(storage.getItem("gb-wallpaper-photo:user-a"), null,
    "a failed save writes no partial photo preference");
  assert.strictEqual(app.document.body.style.backgroundImage, before,
    "a failed save leaves the painted background unchanged");
  assert(/Could not save the background preference/.test(textOf(app.document.getElementById("photosWallpaperStatus"))),
    "the failed save is explained inline");

  const applyFail = boot({
    storage: (() => {
      const s = dom.memoryStorage();
      s.setItem("gb-wallpaper", "mountains");
      s.setItem("gb-wallpaper-owner", "user-a");
      s.setItem("gb-photos-wallpaper:user-a", "mountains");
      return s;
    })(),
    failKeys: ["gb-wallpaper"],
  });
  applyFail.document.body.setAttribute("data-wallpaper", "mountains");
  assert.strictEqual(applyFail.sandbox.GBPhotosWallpapers.apply("forest"), false,
    "a failed built-in save reports failure");
  assert.strictEqual(applyFail.storage.getItem("gb-wallpaper"), "mountains",
    "a failed built-in save keeps the previous preference");
  assert.strictEqual(applyFail.document.body.getAttribute("data-wallpaper"), "mountains",
    "a failed built-in save keeps the previous paint");
}

function chatContract() {
  const html = fs.readFileSync(path.join(SUITE, "photos/photos.html"), "utf8");
  const chat = fs.readFileSync(path.join(SUITE, "photos/photos-chat.js"), "utf8");
  assert(html.indexOf("/suite/js/entity-chat.js") !== -1, "the gallery loads the shared Chat panel");
  assert(html.indexOf('id="photosChat"') !== -1, "markup exposes the Chat host");
  assert(html.indexOf('id="photosChatOpen"') !== -1, "the preview offers the fit question");
  assert(chat.indexOf("window.GBEntityChat.attach") !== -1, "the handoff uses the shared panel");
  assert(chat.indexOf("naturalWidth") !== -1, "the context carries the aspect ratio");
  assert(chat.indexOf("objectFit") !== -1, "the context carries the fit mode");
  assert(chat.indexOf("drive/") === -1 && chat.indexOf(".path") === -1,
    "no image path reaches the Chat context");
  assert(!/sendMessage\s*\(/.test(chat), "the handoff never sends automatically");
}

async function main() {
  previewCancelAndReopen();
  undoRestoresPrevious();
  await previewAndApplyPhotoWithoutMutation();
  failedSaveKeepsSourceAndPreference();
  chatContract();
  console.log("issue #3546 offline: PASS (preview/cancel, apply+reopen, undo, failed save leaves source/preference intact, Chat fit handoff)");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
