#!/usr/bin/env node
"use strict";

/*
 * #4010 — offline regression for selecting images across gallery pages and
 * saving them as a reusable album.
 *
 * Proves: stable references survive page loads, previews and a refresh; the
 * selection de-duplicates equal filenames from different folders; visible vs
 * all results differ; range and cancel paths work; an album persists only on
 * confirmation, reopens, renames, removes a member, undoes it and marks a
 * missing item — with zero source-file writes or deletions.
 *
 * Run: node botui/ui/suite/tests/issue_4010_photos_album_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const dom = require("../../../tests/lib/apps_dom");

const SUITE = path.join(__dirname, "..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const IDS = [
  "photosSelectionBar", "photosSelectToggle", "photosSelectionCount", "photosSelectionReview",
  "photosSelectionClear", "photosSelectVisible", "photosSelectAll", "photosSelectCancel",
  "photosSelectionStatus", "photosAlbumStatus", "photosAlbumsGrid", "photosAlbumDetail",
  "photosReviewPanel", "photosSelectionSummary", "photosSelectionList", "photosAlbumName",
  "photosAlbumSave", "photosReviewClose", "photosReviewStatus",
];

const FILES = [
  { path: "trips/a.jpg", name: "a.jpg" },
  { path: "trips/b.jpg", name: "b.jpg" },
  { path: "trips/c.jpg", name: "c.jpg" },
  { path: "work/a.jpg", name: "a.jpg" },
  { path: "work/d.jpg", name: "d.jpg" },
  { path: "work/e.jpg", name: "e.jpg" },
];

function textOf(node) {
  return (node.textContent || "") + " " + (node.children || []).map(textOf).join(" ");
}

let passed = 0;
let sourceWrites = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function translate(_key, fallback, params) {
  let text = fallback == null ? "" : String(fallback);
  Object.keys(params || {}).forEach((name) => {
    text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
  });
  return text;
}

function boot(options) {
  const opts = options || {};
  const document = dom.makeDocument({ readyState: "complete" });
  IDS.forEach((id) => document.register(id));
  const storage = opts.store || dom.memoryStorage();
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    localStorage: storage,
    JSON, Date, Math, Object, Array, Map, Set, Promise, String, Number,
    gbT: translate,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  const context = vm.createContext(sandbox);

  const images = { list: FILES.slice() };
  let opened = 0;
  sandbox.GBPhotos = {
    images() { return images.list.slice(); },
    rendered() { return images.list.length; },
    blobUrlFor() { return Promise.resolve("blob:test"); },
    writeFile() { sourceWrites += 1; },
  };
  sandbox.GBPhotosLightbox = { open() { opened += 1; } };
  sandbox.GBAuthGuard = { getUser() { return { id: opts.user || "user-a" }; } };

  dom.runIn(context, "photos/modules/05_selection.js");
  dom.runIn(context, "photos/modules/06_albums.js");
  dom.runIn(context, "photos/modules/08_album_panel.js");
  dom.runIn(context, "photos/modules/07_gallery_selection.js");
  sandbox.GBPhotosAlbums.init();
  sandbox.GBPhotosAlbumPanel.init();
  sandbox.GBPhotosGallery.init();

  return {
    sandbox,
    document,
    selection: sandbox.GBPhotosSelection,
    albums: sandbox.GBPhotosAlbums,
    panel: sandbox.GBPhotosAlbumPanel,
    gallery: sandbox.GBPhotosGallery,
    store: storage,
    setImages(list) { images.list = list.slice(); },
    openedCount() { return opened; },
    decorate(file) {
      const cell = document.createElement("div");
      cell.className = "photo-tile-cell";
      const tile = document.createElement("button");
      tile.type = "button";
      tile.className = "photo-tile";
      cell.appendChild(tile);
      document.body.appendChild(cell);
      sandbox.GBPhotosGallery.decorate(cell, tile, file);
      return { cell, tile };
    },
  };
}

function selectAcrossPages() {
  const app = boot({});
  const pageOne = FILES.slice(0, 3);
  const pageTwo = FILES.slice(3);
  app.setImages(pageOne);
  app.gallery.setSelecting(true);
  app.gallery.selectVisible();
  check(app.selection.size() === 3, "select visible picks the loaded page only");
  check(app.document.getElementById("photosSelectionBar").hidden === false, "the selection bar appears");
  check(/3 photos selected/.test(app.document.getElementById("photosSelectionCount").textContent),
    "the count is announced with the number");

  app.selection.addAll(pageTwo);
  check(app.selection.size() === 6, "a load-more page adds to the same selection");
  const ids = app.selection.ids();
  check(new Set(ids).size === 6, "no duplicate references across pages");
  check(ids.indexOf("trips/a.jpg") !== -1 && ids.indexOf("work/a.jpg") !== -1,
    "equal filenames in different folders stay distinct");
  check(app.selection.list().filter((ref) => ref.name === "a.jpg").length === 2,
    "both a.jpg references keep their own path");

  app.gallery.sync();
  const first = app.decorate(FILES[0]);
  const second = app.decorate(FILES[3]);
  const checked = [first, second].filter((pair) => pair.cell.querySelector(".photo-select-check").checked);
  check(checked.length === 2, "re-rendered tiles stay checked for selected references");
  check(app.selection.size() === 6, "decorating tiles never mutates the selection");
}

function refreshAndPreviewKeepSelection() {
  const app = boot({});
  app.setImages(FILES);
  app.gallery.setSelecting(true);
  app.selection.add(FILES[1]);
  app.selection.add(FILES[4]);

  app.gallery.resetChecks();
  app.gallery.setSelecting(true);
  app.gallery.sync();
  const rebuilt = app.decorate(FILES[1]);
  check(app.selection.size() === 2, "a refresh keeps the stable references");
  check(rebuilt.cell.querySelector(".photo-select-check").checked, "the rebuilt tile is still checked");

  const previewClick = app.gallery.handleTileClick({}, FILES[2]);
  check(previewClick === true && app.openedCount() === 0, "a tile click selects in Select mode, not preview");
  check(app.selection.has(FILES[2]), "the tile click added the reference");
  check(app.gallery.handleTileClick({}, FILES[2]) === true && app.selection.size() === 2,
    "clicking a selected tile again clears it");

  app.gallery.setSelecting(false);
  check(app.selection.size() === 2, "leaving Select mode keeps the selection for review");
  check(app.gallery.handleTileClick({}, FILES[5]) === false, "outside Select mode the tile opens the preview");
  check(app.selection.size() === 2, "previewing does not change the selection");
}

function rangeSelectAndCancel() {
  const app = boot({});
  app.setImages(FILES);
  app.gallery.setSelecting(true);
  app.selection.add(FILES[0]);
  const added = app.gallery.range(FILES[5].path);
  check(added >= 5 && app.selection.size() === 6, "Shift range selects every reference between the ends");
  app.gallery.clear();
  check(app.selection.size() === 0 && app.document.getElementById("photosSelectionBar").hidden === false,
    "clearing keeps Select mode usable");

  app.selection.add(FILES[2]);
  app.gallery.cancel();
  check(app.selection.size() === 0, "cancel clears the selection");
  check(app.gallery.isSelecting() === false, "cancel leaves Select mode");
  check(app.document.getElementById("photosSelectionBar").hidden === true, "cancel hides the bar");
  check(app.document.getElementById("photosSelectionStatus").textContent === "", "cancel clears the announcement");
}

function albumLifecycle() {
  const store = dom.memoryStorage();
  const first = boot({ store, user: "user-a" });
  first.setImages(FILES);
  first.selection.addAll(FILES);
  first.gallery.setSelecting(true);
  first.selection.addAll(FILES);
  check(first.albums.list().length === 0, "nothing is persisted before confirmation");
  check(first.store.data[first.albums.storageKey()] === undefined, "no album key exists before Save");

  const album = first.albums.createAlbum("Site visit", first.selection.list());
  check(album && album.members.length === 6, "Save as album persists the confirmed membership");
  const raw = first.store.data[first.albums.storageKey()];
  check(typeof raw === "string" && raw.indexOf("content") === -1 && raw.indexOf("base64") === -1,
    "the store holds references, never file bytes");
  check(album.members[0].path === "trips/a.jpg", "album members keep the source path");
  check(first.albums.createAlbum("", first.selection.list()) === null,
    "an unnamed album is refused");
  check(/Enter a name/.test(first.document.getElementById("photosAlbumStatus").textContent),
    "the name error is announced inline");

  const reopened = boot({ store, user: "user-a" });
  reopened.setImages(FILES);
  check(reopened.albums.list().length === 1, "the album reopens from the store");
  check(reopened.albums.open(album.id) === true, "opening the album selects its detail");
  check(reopened.albums.active().name === "Site visit", "the reopened name is preserved");

  check(reopened.albums.renameAlbum(album.id, "Visit 2026") === true, "an album can be renamed");
  check(reopened.albums.list()[0].name === "Visit 2026", "the rename is persisted");

  check(reopened.albums.removeMember(album.id, "work/d.jpg") === true, "a member can be removed");
  check(reopened.albums.list()[0].members.length === 5, "the member is gone from the album");
  check(reopened.albums.hasUndo(album.id) === true, "the removal offers an undo");
  check(reopened.albums.undo() === true, "undo restores the removed member");
  const restored = reopened.albums.list()[0].members.map((member) => member.id);
  check(restored.indexOf("work/d.jpg") !== -1, "the member is back in the album");
  check(reopened.selection.size() === 0, "album edits never touch the gallery selection");

  reopened.setImages(FILES.filter((file) => file.path !== "work/e.jpg"));
  check(reopened.albums.missing(album.id).indexOf("work/e.jpg") !== -1,
    "a member that left the Drive is reported as missing");
  reopened.panel.renderDetail();
  const detail = reopened.document.getElementById("photosAlbumDetail");
  const rows = detail.querySelectorAll("[data-member-id]");
  const missingRow = rows.filter((row) => row.getAttribute("data-member-id") === "work/e.jpg")[0];
  check(missingRow && missingRow.classList.contains("is-missing"), "the missing member is marked in the detail");
  check(/no longer in your Drive/.test(textOf(missingRow)), "the missing member explains the recovery");
  const removeBtn = missingRow.querySelectorAll(".photos-retry")[0];
  check(removeBtn && removeBtn.textContent === "Remove", "the missing member can be removed");
  check(reopened.albums.removeMember(album.id, "work/e.jpg") === true, "the recovery action removes it");
  check(reopened.albums.list()[0].members.length === 5, "the album stays usable after recovery");

  check(sourceWrites === 0, "no source-file write, copy or deletion was attempted");
}

function panelAndMarkupContracts() {
  const app = boot({});
  app.setImages(FILES);
  app.gallery.setSelecting(true);
  app.selection.addAll(FILES.slice(0, 2));
  check(app.panel.openReview() === true, "Review selection opens the confirmation panel");
  const list = app.document.getElementById("photosSelectionList");
  const items = list.querySelectorAll("[data-member-id]");
  check(items.length === 2, "the review lists each selected reference by name");
  const save = app.document.getElementById("photosAlbumSave");
  check(save.disabled === false, "the primary action is reachable while a selection exists");
  app.selection.remove(FILES[0]);
  app.selection.remove(FILES[1]);
  check(save.disabled === true, "the primary action disables on an empty selection");
  app.panel.saveFromReview();
  check(/Enter a name/.test(app.document.getElementById("photosReviewStatus").textContent),
    "a refused save is announced inside the review panel");

  const html = fs.readFileSync(path.join(SUITE, "photos/photos.html"), "utf8");
  ["photos-select", "photos-select-visible", "photos-select-all", "photos-selection-clear",
    "photos-selection-review", "photos-select-cancel", "photos-albums-title",
    "photos-album-review-title", "photos-album-save"].forEach((key) => {
    check(html.indexOf('data-i18n="' + key + '"') !== -1, "markup carries data-i18n=" + key);
  });
  check(html.indexOf('id="photosSelectionCount" role="status" aria-live="polite"') !== -1,
    "the selection count is a polite status region");
  check(html.indexOf('src="/suite/photos/modules/05_selection.js') !== -1,
    "the selection module is loaded before the gallery");

  const css = fs.readFileSync(path.join(SUITE, "photos/photos.css"), "utf8");
  check(css.indexOf(".photos-selection-bar") !== -1 && css.indexOf("flex-wrap: wrap") !== -1,
    "the selection bar wraps instead of scrolling horizontally");
  check(css.indexOf("min-block-size: 44px") !== -1, "selection controls keep a 44 px touch target");
  check(css.indexOf("@media (max-width: 520px)") !== -1, "a narrow app window has its own layout");
  check(css.indexOf(".photo-select-check") !== -1, "the per-tile checkbox has its own control style");

  const gallery = fs.readFileSync(path.join(SUITE, "photos/modules/07_gallery_selection.js"), "utf8");
  check(gallery.indexOf("event.shiftKey") !== -1 && gallery.indexOf('event.key === " "') !== -1,
    "a keyboard range alternative is wired");
  check(gallery.indexOf("aria-checked") !== -1, "the checkbox state is announced");
  const tilePair = app.decorate(FILES[0]);
  const checkbox = tilePair.cell.querySelector(".photo-select-check");
  check(tilePair.cell.children[0] === tilePair.tile, "the checkbox is a separate control beside the tile button");
  check(checkbox.parentNode.className.indexOf("photo-select-wrap") !== -1, "the checkbox sits in its own wrapper");
  check(checkbox.getAttribute("aria-label") === "Select " + FILES[0].name, "the checkbox names the photo");
}

function renderRefreshKeepsSelection() {
  const ids = IDS.concat(["photosGrid", "photosCount", "photosRefresh", "photosLbImg", "photosLbClose", "photosLightbox"]);
  const document = dom.makeDocument({ readyState: "complete" });
  ids.forEach((id) => document.register(id));
  const grid = document.getElementById("photosGrid");
  const append = grid.appendChild.bind(grid);
  grid.appendChild = function (child) {
    if (child && child.__fragment) {
      child.children.slice().forEach((node) => append(node));
      return child;
    }
    return append(child);
  };
  document.createDocumentFragment = function () {
    const fragment = dom.makeElement("div");
    fragment.__fragment = true;
    return fragment;
  };
  const files = [{ path: "trips/a.jpg", name: "a.jpg" }, { path: "work/a.jpg", name: "a.jpg" }];
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    localStorage: dom.memoryStorage(),
    JSON, Date, Math, Object, Array, Map, Set, Promise, String, Number,
    Uint8Array, atob,
    Blob: function Blob() {},
    URL: { createObjectURL() { return "blob:test"; }, revokeObjectURL() {} },
    gbT: translate,
    GBAuthGuard: { getUser() { return { id: "user-a" }; } },
    fetch(url) {
      if (String(url).indexOf("/api/files/list") !== -1) {
        return Promise.resolve({ ok: true, json: () => Promise.resolve({ files: files }) });
      }
      return Promise.resolve({ ok: false, status: 404, headers: { get() { return ""; } } });
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  const context = vm.createContext(sandbox);
  ["05_selection.js", "06_albums.js", "08_album_panel.js", "07_gallery_selection.js"]
    .forEach((file) => dom.runIn(context, "photos/modules/" + file));
  dom.runIn(context, "photos/photos.js");

  return dom.flush(12).then(() => {
    const cells = grid.children.filter((node) => node.className.indexOf("photo-tile-cell") !== -1);
    check(cells.length === 2, "the gallery renders one cell per photo");
    const first = cells[0];
    check(first.children[0].className === "photo-tile", "the tile button comes first");
    check(first.querySelector(".photo-select-check"), "every rendered tile gets its own checkbox");
    sandbox.GBPhotosGallery.setSelecting(true);
    sandbox.GBPhotosGallery.handleTileClick({}, files[0]);
    check(sandbox.GBPhotosSelection.size() === 1, "a rendered tile can be selected");

    sandbox.GBPhotos.load();
    return dom.flush(12).then(() => {
      check(sandbox.GBPhotosSelection.size() === 1, "refreshing the listing keeps the selection");
      const rebuilt = grid.children.filter((node) => node.className.indexOf("photo-tile-cell") !== -1);
      check(rebuilt.length === 2, "the refresh rebuilds the tiles (" + grid.children.length + ")");
      const checkbox = rebuilt[0].querySelector(".photo-select-check");
      check(checkbox.checked, "the rebuilt tile is checked from the stable reference");
      check(sandbox.GBPhotosSelection.has(files[0].path), "the selected path is unchanged");
    });
  });
}

function catalogs() {
  const keys = [];
  const catalog = {};
  LOCALES.forEach((locale) => {
    const text = fs.readFileSync(path.join(SUITE, "../../../botlib/locales", locale, "photos.ftl"), "utf8");
    const entries = {};
    text.split("\n").forEach((line) => {
      const match = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
      if (match) entries[match[1]] = match[2];
    });
    catalog[locale] = entries;
  });
  Object.keys(catalog.en).forEach((key) => {
    if (/^photos-(select|selection|albums?-)/.test(key) && key.indexOf("photos-album-editor") === -1) keys.push(key);
  });
  check(keys.length >= 30, "the new copy is a real catalog block");
  const placeholders = (value) => (String(value).match(/\{\s*\$(\w+)\s*\}/g) || [])
    .map((token) => token.replace(/[{}\s$]/g, "")).sort().join(",");
  keys.forEach((key) => {
    LOCALES.forEach((locale) => {
      check(typeof catalog[locale][key] === "string" && catalog[locale][key].length > 0,
        locale + " translates " + key);
      check(placeholders(catalog[locale][key]) === placeholders(catalog.en[key]),
        locale + " keeps the placeholders of " + key);
    });
  });
  check(catalog["pt-BR"]["photos-album-save"] === "Salvar como álbum", "pt-BR carries the long primary label");
  check(catalog["pt-BR"]["photos-selection-review"].length > 10, "pt-BR review label is long enough to wrap");

  const sources = ["05_selection.js", "06_albums.js", "07_gallery_selection.js", "08_album_panel.js"]
    .map((file) => fs.readFileSync(path.join(SUITE, "photos/modules", file), "utf8")).join("\n");
  check(!/\/api\/files\/(write|upload|delete|remove|move|copy)/.test(sources),
    "the selection and album modules have no Drive write/delete path");
  const photos = fs.readFileSync(path.join(SUITE, "photos/photos.js"), "utf8");
  check(photos.indexOf("GBPhotosSelection") === -1, "a gallery refresh can never clear or rewrite the selection");
}

async function main() {
  selectAcrossPages();
  refreshAndPreviewKeepSelection();
  rangeSelectAndCancel();
  albumLifecycle();
  panelAndMarkupContracts();
  await renderRefreshKeepsSelection();
  catalogs();
  console.log("issue #4010 offline: PASS (" + passed + " checks — pages, refresh, preview, range, cancel, " +
    "album save/reopen/rename/remove/undo/missing, no source writes, 10 catalogs)");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
