#!/usr/bin/env node
"use strict";
/*
 * #4776 — offline regression for Slides MVP boot, seeded deck discovery and
 * honest empty/error state. Run with:
 *   node botui/ui/suite/tests/issue_4776_slides_mvp_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.join(__dirname, "..");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(pathname) {
  return fs.readFileSync(pathname, "utf8");
}

function makeSandbox(fetchImpl) {
  const calls = { opened: [], blank: 0, status: [] };
  const sandbox = {
    console: console,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Math: Math,
    Error: Error,
    Promise: Promise,
    encodeURIComponent: encodeURIComponent,
    fetch: fetchImpl,
    gbT: function (key, fallback) { return fallback == null ? key : String(fallback); },
    loadDeckById: function (id) {
      calls.opened.push(id);
      return Promise.resolve({ ok: true, id: id });
    },
    loadNewBlankDeck: function () { calls.blank += 1; },
    openedDeckStatus: function (message) { calls.status.push(message); }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(
    read(path.join(SUITE, "slides", "modules", "00b_boot_deck.js")),
    sandbox,
    { filename: "00b_boot_deck.js" }
  );
  return { sandbox, calls };
}

function jsonResponse(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body); }
  });
}

const H = require("./shared_ui_harness.js");

function makeRichDocument() {
  const doc = H.makeDocument();
  doc.createElementNS = function (_ns, tag) { return doc.createElement(tag); };
  return doc;
}

function findNodes(node, predicate, out) {
  const list = out || [];
  if (!node) return list;
  if (predicate(node)) list.push(node);
  (node.children || []).forEach(function (child) { findNodes(child, predicate, list); });
  return list;
}

function localeCatalogs() {
  const repo = path.join(__dirname, "..", "..", "..", "..");
  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const files = {
    "ui-apps-runtime.ftl": [
      "slides-default-title", "slides-opened", "slides-deck-not-found",
      "slides-open-file", "slides-open-permission", "slides-open-too-large",
      "slides-open-drive-missing", "slides-open-offline", "slides-open-invalid",
      "slides-open-temporary", "slides-open-failed", "slides-open-unsupported",
      "slides-open-cancelled", "slides-open-importing", "slides-opened-from-drive"
    ],
    "slides-outline.ftl": [
      "slides-notes-modal-title", "slides-notes-label", "slides-notes-placeholder",
      "slides-notes-save"
    ],
    "slides-insert.ftl": ["slides-insert-url-invalid", "slides-insert-video-url-invalid"],
    "slides-persistence.ftl": [
      "slides-save-continue-title", "slides-save-continue-body", "slides-save-and-continue"
    ],
    "slides-share.ftl": [
      "slides-shared-loading", "slides-shared-missing-token", "slides-shared-unavailable",
      "slides-shared-open-failed", "slides-shared-notes", "slides-shared-image",
      "slides-shared-table", "slides-shared-chart"
    ]
  };
  const result = {};
  locales.forEach(function (locale) {
    result[locale] = {};
    Object.keys(files).forEach(function (file) {
      result[locale][file] = read(path.join(repo, "botlib", "locales", locale, file));
    });
  });
  return { locales: locales, files: files, catalog: result };
}

async function main() {
  const bootSource = read(path.join(SUITE, "slides", "modules", "00b_boot_deck.js"));
  const initSource = read(path.join(SUITE, "slides", "modules", "99_init.js"));
  const html = read(path.join(SUITE, "slides", "slides.html"));
  check(bootSource.indexOf('"use strict";') === 0, "boot module is strict mode");
  check(html.indexOf("00b_boot_deck.js") >= 0, "slides.html loads the boot module");
  check(html.indexOf("00b_boot_deck.js") < html.indexOf("modules/99_init.js"),
    "boot module is loaded before 99_init.js");
  check(initSource.indexOf("window.gbSlidesBootDefaultDeck()") >= 0,
    "slidesInit delegates the default boot to the deck list");
  check(bootSource.indexOf("/api/slides/list") >= 0,
    "boot module asks the persisted presentation list");
  check(bootSource.indexOf("slides-files-permission") >= 0 &&
    bootSource.indexOf("slides-files-unavailable") >= 0,
    "boot failures use localized catalog keys");

  // 1. Seeded deck present: open the newest persisted deck, not a blank local deck.
  const seeded = makeSandbox(function (url) {
    check(url === "/api/slides/list", "list endpoint requested on boot");
    return jsonResponse(200, [
      { id: "seeded-deck-4776", name: "Sample Deck", slide_count: 4 },
      { id: "older-deck", name: "Older", slide_count: 2 }
    ]);
  });
  const seededResult = await seeded.sandbox.gbSlidesBootDefaultDeck();
  check(seededResult && seededResult.ok === true &&
    seeded.calls.opened.length === 1 && seeded.calls.opened[0] === "seeded-deck-4776",
    "boot opens the newest persisted deck");
  check(seeded.calls.blank === 0, "boot does not create a blank local deck when a deck exists");

  // 2. Empty library: honest blank local deck.
  const empty = makeSandbox(function () { return jsonResponse(200, []); });
  const emptyResult = await empty.sandbox.gbSlidesBootDefaultDeck();
  check(emptyResult && emptyResult.blank === true && empty.calls.blank === 1,
    "empty library opens one blank local deck");
  check(empty.calls.opened.length === 0 && empty.calls.status.length === 0,
    "empty library is not reported as an error");

  // 3. Placeholder ids and malformed rows are never opened.
  const placeholders = makeSandbox(function () {
    return jsonResponse(200, [
      { id: "current" },
      { id: "new" },
      { id: " " },
      { name: "no id" },
      { id: "valid-deck" }
    ]);
  });
  await placeholders.sandbox.gbSlidesBootDefaultDeck();
  check(placeholders.calls.opened.length === 1 &&
    placeholders.calls.opened[0] === "valid-deck",
    "placeholder ids are skipped and a valid deck id is opened");

  // 4. Permission failure: localized permission status, then blank deck.
  const denied = makeSandbox(function () { return jsonResponse(403, { error: "forbidden" }); });
  const deniedResult = await denied.sandbox.gbSlidesBootDefaultDeck();
  check(deniedResult && deniedResult.ok === false, "403 reports a failed boot");
  check(denied.calls.status.length === 1 &&
    denied.calls.status[0] === "Sign in to see your presentations.",
    "403 shows the localized permission state");
  check(denied.calls.blank === 1 && denied.calls.opened.length === 0,
    "403 still leaves an honest blank local deck");

  // 5. Network/unavailable failure: localized unavailable status, no fake deck.
  const offline = makeSandbox(function () {
    return Promise.reject(new Error("network down"));
  });
  const offlineResult = await offline.sandbox.gbSlidesBootDefaultDeck();
  check(offlineResult && offlineResult.ok === false &&
    offlineResult.reason === "network down",
    "network failure reports the reason");
  check(offline.calls.status.length === 1 &&
    offline.calls.status[0].indexOf("unavailable right now") >= 0,
    "network failure shows the localized unavailable state");
  check(offline.calls.blank === 1 && offline.calls.opened.length === 0,
    "network failure falls back to the local blank deck");

  // 6. Missing fetch/loader: offline harnesses still get a blank deck.
  const minimal = makeSandbox(null);
  const minimalResult = await minimal.sandbox.gbSlidesBootDefaultDeck();
  check(minimalResult && minimalResult.ok === false && minimalResult.reason === "unavailable" &&
    minimal.calls.blank === 1,
    "missing fetch falls back to a blank local deck");

  // 7. Boot race: an explicit New/Open invalidates the in-flight list, so a
  // late response cannot overwrite the deck the user just created.
  {
    let releaseList;
    const race = makeSandbox(function () {
      return new Promise(function (resolve) { releaseList = resolve; });
    });
    const pending = race.sandbox.gbSlidesBootDefaultDeck();
    race.sandbox.gbSlidesInvalidateBoot();
    releaseList({
      ok: true, status: 200,
      json: function () { return Promise.resolve([{ id: "late-deck-4776" }]); }
    });
    const raced = await pending;
    check(raced && raced.reason === "superseded",
      "superseded boot response reports superseded");
    check(race.calls.opened.length === 0 && race.calls.blank === 0 && race.calls.status.length === 0,
      "superseded boot response does not open or replace the new deck");
    check(initSource.indexOf("invalidateSlidesBoot()") >= 0 &&
      initSource.indexOf("gbSlidesInvalidateBoot") >= 0,
      "explicit open/new paths invalidate the boot request");
    check(initSource.indexOf("titleEl.value = slidesDefaultTitle()") >= 0 &&
      initSource.indexOf("slidesT('slides-default-title'") >= 0,
      "new blank deck and default title use the localized catalog key");
    check(read(path.join(SUITE, "slides", "modules", "01_persistence.js"))
      .indexOf('t("slides-default-title"') >= 0 &&
      read(path.join(SUITE, "slides", "modules", "01b_save_close.js"))
      .indexOf('t("slides-default-title"') >= 0,
      "save/close paths use the localized default title");
    check(html.indexOf('data-i18n-value="slides-default-title"') >= 0,
      "shell title input carries the localized default value key");
  }

  // 8. Media URL validation rejects broken links in both UI and backend.
  {
    const mediaDoc = H.makeDocument();
    const mediaSandbox = H.makeSandbox(mediaDoc);
    const context = mediaSandbox.context;
    context.siT = function (key, fallback) { return fallback || key; };
    context.siLabel = function (item) { return (item && item.kind) || "item"; };
    ["11_insert_dialog.js", "12_insert_actions.js", "11b_insert_fields.js"].forEach(function (name) {
      H.load(path.join("slides", "modules", name), mediaSandbox);
    });
    const hub = context.SlidesInsertHub;
    check(hub.validMediaUrl("https://example.com/a.png", "image") === true,
      "valid HTTPS image URL is accepted");
    check(hub.validMediaUrl("/api/files/123", "image") === true,
      "root-relative media path is accepted");
    check(hub.validMediaUrl("not-a-url", "image") === false &&
      hub.validMediaUrl("javascript:alert(1)", "video") === false &&
      hub.validMediaUrl("//evil.example/a.png", "image") === false,
      "invalid and script media URLs are refused");
    let urlValue = "not-a-url";
    hub.options = {
      querySelector: function (selector) {
        if (selector.indexOf('"url"') >= 0) return { value: urlValue };
        return null;
      }
    };
    hub.mediaSourceChoice = "url";
    hub.insertBtn = { disabled: false };
    hub.applyBtn = null;
    hub._invalidStatus = false;
    let shownStatus = "";
    hub.setStatus = function (message) { shownStatus = message; };
    const imageItem = { id: "media-image", kind: "image", mediaSource: "url" };
    const invalid = hub.validation(imageItem);
    check(invalid && invalid[0] === "slides-insert-url-invalid",
      "invalid image URL reports the localized invalid-URL key");
    const ready = hub.syncInsertState(imageItem);
    check(ready === false && hub.insertBtn.disabled === true &&
      shownStatus.indexOf("valid image URL") >= 0,
      "Insert stays disabled and explains the invalid URL");
    const videoInvalid = hub.validation({ id: "media-video", kind: "video", mediaSource: "url" });
    check(videoInvalid && videoInvalid[0] === "slides-insert-video-url-invalid",
      "invalid video URL reports the localized invalid-URL key");
    urlValue = "https://example.com/a.png";
    check(hub.isSelectionReady(imageItem) === true,
      "valid image URL makes Insert ready");
    const previewSource = read(path.join(SUITE, "slides", "modules", "11_insert_dialog.js"));
    check(previewSource.indexOf("this.validMediaUrl(src, \"image\")") >= 0 &&
      previewSource.indexOf("this.validMediaUrl(videoSrc, \"video\")") >= 0,
      "insert preview refuses invalid image and video URLs");
    const mediaRust = read(path.join(__dirname, "..", "..", "..", "..", "botserver",
      "crates", "botslides", "src", "handlers", "media.rs"));
    check(mediaRust.indexOf("\"invalid_media_url\"") >= 0 &&
      mediaRust.indexOf("StatusCode::UNPROCESSABLE_ENTITY") >= 0 &&
      mediaRust.indexOf("valid_media_url(candidate, \"image\")") >= 0,
      "backend rejects invalid media URLs with 422 invalid_media_url");
  }

  // 9. Shared reader renders rich read-only content safely and revokes to a
  // localized unavailable state.
  {
    const sharedDoc = makeRichDocument();
    const host = sharedDoc.createElement("div");
    host.id = "sharedDeck";
    const state = sharedDoc.createElement("p");
    state.id = "sharedState";
    const badge = sharedDoc.createElement("span");
    badge.id = "sharedBadge";
    const title = sharedDoc.createElement("span");
    title.id = "sharedTitle";
    [host, state, badge, title].forEach(function (node) { sharedDoc.body.appendChild(node); });
    sharedDoc.readyState = "loading";
    const shared = H.makeSandbox(sharedDoc);
    shared.context.GBSharedLink = null;
    shared.context.fetch = function () { return Promise.resolve({ ok: true }); };
    H.load(path.join("slides", "slides-shared-render.js"), shared);
    H.load(path.join("slides", "slides-shared.js"), shared);
    const reader = shared.context.GBSlidesSharedReader;
    const renderer = shared.context.GBSlidesSharedRender;
    check(reader && renderer && typeof reader.render === "function" &&
      typeof renderer.renderDeck === "function",
      "shared reader exposes rich renderer and reader APIs");
    check(renderer.safeSrc("javascript:alert(1)", "image") === "" &&
      renderer.safeSrc("//evil.example/x.png", "image") === "" &&
      renderer.safeSrc("https://example.com/x.png", "image") === "https://example.com/x.png",
      "shared media sources are restricted to safe schemes");
    reader.render({
      name: "Board deck",
      slide_size: { width: 960, height: 540 },
      slides: [{
        id: "slide-1",
        elements: [
          { id: "t1", element_type: "text", x: 20, y: 20, width: 300, height: 60,
            content: { text: "<b>literal text</b>", html: "<b>literal text</b>" }, style: { font_size: 20 } },
          { id: "tb1", element_type: "table", x: 20, y: 100, width: 400, height: 180,
            content: { table_data: { rows: 2, cols: 2, cells: [
              [{ content: "Header A" }, { content: "Header B" }],
              [{ content: "Value 1" }, { content: "Value 2" }]
            ] } }, style: {} },
          { id: "ch1", element_type: "chart", x: 450, y: 100, width: 300, height: 180,
            content: { chart_data: { chart_type: "column", labels: ["Q1", "Q2"],
              datasets: [{ label: "Sales", data: [4, 7], color: "#336699" }] } }, style: {} },
          { id: "im1", element_type: "image", x: 20, y: 300, width: 200, height: 120,
            content: { src: "https://example.com/img.png", alt: "Chart image" }, style: {} },
          { id: "bad1", element_type: "image", x: 240, y: 300, width: 200, height: 120,
            content: { src: "javascript:alert(1)", alt: "Blocked image" }, style: {} }
        ],
        media: [{
          id: "v1", media_type: "video", src: "https://example.com/clip.mp4",
          poster: "https://example.com/poster.png", x: 460, y: 300, width: 240, height: 135
        }]
      }]
    });
    const tables = findNodes(host, function (node) { return node.tagName === "TABLE"; });
    const charts = findNodes(host, function (node) { return node.tagName === "SVG"; });
    const images = findNodes(host, function (node) { return node.tagName === "IMG"; });
    const videos = findNodes(host, function (node) { return node.tagName === "VIDEO"; });
    const textNodes = findNodes(host, function (node) {
      return node._text === "<b>literal text</b>";
    });
    check(tables.length === 1 &&
      findNodes(tables[0], function (n) { return n._text === "Value 2"; }).length === 1,
      "shared reader renders table cells as DOM text");
    check(charts.length === 1 &&
      findNodes(charts[0], function (n) { return n.tagName === "RECT"; }).length >= 2,
      "shared reader renders a chart from cached chart data");
    check(images.length === 1 && images[0].src === "https://example.com/img.png" &&
      images[0].alt === "Chart image",
      "shared reader renders safe images and omits blocked ones");
    check(videos.length === 1 && videos[0].src === "https://example.com/clip.mp4" &&
      videos[0].poster === "https://example.com/poster.png",
      "shared reader renders safe video media with poster");
    check(textNodes.length === 1,
      "shared reader writes text nodes instead of injecting deck HTML");
    check(host.hidden === false && state.hidden === true,
      "shared reader shows the rendered deck and hides the loading state");
    reader.showGone();
    check(host.hidden === true &&
      state.getAttribute("data-i18n") === "slides-shared-unavailable" &&
      state.textContent.indexOf("no longer available") >= 0,
      "revoked shared link clears the deck and shows the localized unavailable state");
    const sharedHtml = read(path.join(SUITE, "slides", "shared.html"));
    check(sharedHtml.indexOf("/suite/js/i18n.js") >= 0 &&
      sharedHtml.indexOf("/suite/js/i18n-elements.js") >= 0 &&
      sharedHtml.indexOf('data-i18n-document-title="slides-shared-title"') >= 0 &&
      sharedHtml.indexOf("/suite/slides/slides-shared-render.js") >= 0 &&
      sharedHtml.indexOf("/suite/slides/slides-shared-render.js") <
        sharedHtml.indexOf("/suite/slides/slides-shared.js"),
      "shared page loads localization and rich renderer before the reader");
    const sharedCss = read(path.join(SUITE, "slides", "slides-shared.css"));
    check(sharedCss.indexOf(".slides-shared-table") >= 0 &&
      sharedCss.indexOf(".slides-shared-image") >= 0 &&
      sharedCss.indexOf(".slides-shared-chart") >= 0,
      "shared stylesheet styles rich table, chart and media content");
  }

  // 10. Release-safe fixture route and localized notes form source contracts.
  {
    const repo = path.join(__dirname, "..", "..", "..", "..");
    const fixtureHandler = read(path.join(repo, "botserver", "crates", "botslides",
      "src", "handlers", "fixture.rs"));
    const fixtureRoutes = read(path.join(repo, "botserver", "crates", "botslides",
      "src", "routes.rs"));
    const fixtureCore = read(path.join(repo, "botserver", "crates", "botslides",
      "src", "mvp_fixture.rs"));
    check(fixtureRoutes.indexOf('.route("/api/slides/fixture", post(handle_slides_fixture::<D>))') >= 0,
      "slides router registers POST /api/slides/fixture");
    check(fixtureHandler.indexOf("ensure_slides_fixture") >= 0 &&
      fixtureHandler.indexOf("SlidesUser") >= 0 &&
      fixtureHandler.indexOf("#[cfg(") < 0 && fixtureHandler.indexOf("std::env") < 0,
      "fixture handler is release-safe, authenticated and not feature-gated");
    check(fixtureCore.indexOf("FIXTURE_VERSION") >= 0 &&
      fixtureCore.indexOf("pub async fn ensure_slides_fixture") >= 0,
      "fixture core exposes versioned idempotent seed");
    const forms = read(path.join(repo, "botserver", "crates", "botslides", "src",
      "ui_fragments", "toolbar", "slide_forms.rs"));
    const modals = read(path.join(repo, "botserver", "crates", "botslides", "src",
      "ui_fragments", "modals.rs"));
    check(forms.indexOf("Notas do apresentador") < 0 &&
      forms.indexOf("Save Notes") >= 0 &&
      forms.indexOf('data-i18n="slides-notes-label"') >= 0 &&
      forms.indexOf('data-i18n-placeholder="slides-notes-placeholder"') >= 0 &&
      forms.indexOf('data-i18n="slides-notes-save"') >= 0,
      "speaker-notes form uses localized keys with English text");
    check(modals.indexOf("slides-notes-modal-title") >= 0 &&
      modals.indexOf("Notas do Apresentador") < 0,
      "speaker-notes modal title is localized");
    const sectionsDoc = H.makeDocument();
    const sectionsSandbox = H.makeSandbox(sectionsDoc);
    H.load(path.join("slides", "modules", "22a_sections_fallback.js"), sectionsSandbox);
    const planned = sectionsSandbox.context.GBSlidesSectionsFallback.plan({
      order: ["A", "B", "C", "D"],
      sections: [
        { id: "board", name: "Board", slide_ids: ["A", "C", "D"] },
        { id: "appendix", name: "Appendix", slide_ids: ["B"] }
      ],
      edit: { op: "validate" }
    });
    check(planned.order.join("|") === "A|B|C|D" &&
      planned.membership.C.section_id === "board" &&
      planned.membership.B.section_id === "appendix",
      "browser section fallback accepts non-contiguous membership without reordering slides");
    const orderRust = read(path.join(repo, "botserver", "crates", "botslides",
      "src", "pptx", "order.rs"));
    const sectionsCore = read(path.join(repo, "botserver", "crates", "botslides-core",
      "src", "sections.rs"));
    check(orderRust.indexOf("slides are not contiguous") < 0 &&
      orderRust.indexOf("seen_slides.len() != order.len()") >= 0,
      "PPTX section parser accepts non-contiguous sections and still requires full coverage");
    check(sectionsCore.indexOf("section-order-mismatch") >= 0 &&
      sectionsCore.indexOf("previous_position") >= 0,
      "shared section planner accepts non-contiguous membership in presentation order");
  }

  // 11. Blank title localization (fragment + client), notes-modal state
  // initialization, and the localized save confirmation.
  {
    const repo = path.join(__dirname, "..", "..", "..", "..");
    const bridgeRust = read(path.join(repo, "botserver", "crates", "botslides",
      "src", "ui_fragments", "get_bridge.rs"));
    check(bridgeRust.indexOf('"slides-default-title"') >= 0 &&
      bridgeRust.indexOf("locale_from_request") >= 0 &&
      bridgeRust.indexOf('name: "Untitled Presentation"') < 0,
      "blank deck fragment uses slides-default-title from the request locale");
    check(bridgeRust.indexOf("load_or_blank_for_locale") >= 0 &&
      bridgeRust.indexOf("blank_presentation(") >= 0 &&
      bridgeRust.indexOf("locale: &botlib::i18n::Locale") >= 0,
      "blank, empty-boot and fallback fragment paths share the locale-aware blank deck");
    check(fs.existsSync(path.join(repo, "botserver", "crates", "botslides", "src",
      "ui_fragments", "get_bridge_tests.rs")) &&
      read(path.join(repo, "botserver", "crates", "botslides", "src",
        "ui_fragments", "get_bridge_tests.rs")).indexOf("SAMPLE_LOCALE_CODES") >= 0,
      "Rust unit test covers all ten locale catalogs for the blank default title");
    check(initSource.indexOf("deckDisplayName({ name: rawHeadingName })") >= 0 &&
      initSource.indexOf("heading.textContent = headingName") >= 0,
      "opened view heading normalizes server placeholders instead of overwriting localized title");
    check(initSource.indexOf("titleEl.value = slidesDefaultTitle()") >= 0,
      "new blank deck title is set from the localized catalog key");

    const notesDoc = H.makeDocument();
    const notesCanvas = notesDoc.createElement("div");
    notesCanvas.id = "slide-canvas";
    notesCanvas.setAttribute("data-slide-id", "1");
    notesCanvas.dataset.slideId = "1";
    notesDoc.body.appendChild(notesCanvas);
    notesDoc.documentElement.setAttribute("lang", "pt-BR");
    const notesSandbox = H.makeSandbox(notesDoc);
    notesSandbox.context.localStorage = {
      getItem: function (key) { return key === "gb-locale" ? "pt-BR" : null; },
      setItem: function () {}
    };
    notesSandbox.context.__SLIDES_PRESENTATION_ID = "fixture-4776";
    notesSandbox.context.__SLIDES_PRESENTATION__ = {
      id: "fixture-4776",
      slides: [{ notes: "first" }, { notes: "Receba o público." }]
    };
    H.load(path.join("slides", "modules", "04_events.js"), notesSandbox);
    const configListeners = notesDoc._listeners["htmx:configRequest"] || [];
    const afterRequestListeners = notesDoc._listeners["htmx:afterRequest"] || [];
    const notesDetail = {
      path: "/suite/slides/forms/notes",
      headers: {},
      parameters: { presentation_id: "current", slide_index: "current" }
    };
    configListeners.forEach(function (fn) { fn({ detail: notesDetail }); });
    check(notesDetail.headers["X-Locale"] === "pt-BR",
      "slides htmx requests carry the active locale to the fragment server");
    check(notesDetail.parameters.presentation_id === "fixture-4776" &&
      notesDetail.parameters.slide_index === 1 &&
      notesDetail.parameters.notes === "Receba o público.",
      "notes form request prefills existing fixture slide notes from state");
    const saveDetail = {
      path: "/api/slides/slide/notes",
      successful: true,
      requestConfig: {
        parameters: { presentation_id: "fixture-4776", slide_index: 1, notes: "Updated note" }
      }
    };
    afterRequestListeners.forEach(function (fn) { fn({ detail: saveDetail }); });
    const reopenedDetail = {
      path: "/suite/slides/forms/notes",
      headers: {},
      parameters: { presentation_id: "current", slide_index: "current" }
    };
    configListeners.forEach(function (fn) { fn({ detail: reopenedDetail }); });
    check(notesSandbox.context.__SLIDES_PRESENTATION__.slides[1].notes === "Updated note" &&
      reopenedDetail.parameters.notes === "Updated note",
      "saved slide notes update state and reload on the next notes-modal open");
    check(read(path.join(SUITE, "slides", "modules", "04b_ai_result.js"))
      .indexOf("gbSlidesRememberSlideNotes") >= 0,
      "AI-applied notes also update the in-memory slide notes state");
    check(read(path.join(SUITE, "slides", "modules", "01b_save_close.js"))
      .indexOf('slidesTr("slides-save-and-continue"') >= 0 &&
      read(path.join(SUITE, "slides", "modules", "01b_save_close.js"))
      .indexOf('slidesTr("slides-save-continue-title"') >= 0 &&
      read(path.join(SUITE, "slides", "modules", "01b_save_close.js"))
      .indexOf('slidesTr("slides-save-continue-body"') >= 0,
      "new-deck save confirmation uses localized catalog keys");
  }

  // 12. All new UI copy exists exactly once in every locale catalog.
  {
    const catalogs = localeCatalogs();
    check(catalogs.locales.length === 10, "ten locale catalogs covered");
    catalogs.locales.forEach(function (locale) {
      Object.keys(catalogs.files).forEach(function (file) {
        const lines = catalogs.catalog[locale][file].split(/\r?\n/);
        catalogs.files[file].forEach(function (key) {
          const matches = lines.filter(function (line) {
            return line.indexOf(key + " = ") === 0;
          });
          check(matches.length === 1,
            locale + "/" + file + " defines " + key + " exactly once");
        });
      });
    });
  }

  // 13. Present-with-notes toolbar button uses a localized catalog value in
  // every locale (including pt-BR) and renders that value on title/aria-label.
  {
    const repo = path.join(__dirname, "..", "..", "..", "..");
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    function parseCatalog(text) {
      const map = {};
      text.split(/\r?\n/).forEach(function (line) {
        if (!/^[a-z0-9-]+ = /.test(line)) return;
        const at = line.indexOf(" = ");
        map[line.slice(0, at)] = line.slice(at + 3);
      });
      return map;
    }
    const catalogs = {};
    locales.forEach(function (locale) {
      catalogs[locale] = parseCatalog(read(path.join(repo, "botlib", "locales",
        locale, "slides-outline.ftl")));
    });
    const englishKeys = Object.keys(catalogs.en).sort().join("|");
    const englishButton = catalogs.en["slides-present-notes-chat"];
    locales.forEach(function (locale) {
      check(Object.keys(catalogs[locale]).sort().join("|") === englishKeys,
        "slides-outline.ftl key parity for " + locale);
      const value = catalogs[locale]["slides-present-notes-chat"];
      check(typeof value === "string" && value.trim().length > 0 &&
        value === value.trim(),
        locale + " defines a non-empty slides-present-notes-chat value");
      if (locale !== "en") {
        check(value !== englishButton,
          locale + " translates slides-present-notes-chat instead of copying English");
      }
    });
    const ptButton = catalogs["pt-BR"]["slides-present-notes-chat"];
    check(ptButton.indexOf("apresentar") >= 0 && ptButton.indexOf("notas") >= 0 &&
      !/\b(speaker|notes|help|present)\b/i.test(ptButton),
      "pt-BR slides-present-notes-chat is localized Portuguese");
    const nearbyKeys = [
      "slides-filmstrip-actions", "slides-filmstrip-selected",
      "slides-filmstrip-move-before", "slides-filmstrip-move-after",
      "slides-filmstrip-edge", "slides-filmstrip-unsaved",
      "slides-filmstrip-saved", "slides-filmstrip-no-undo",
      "slides-filmstrip-local-undo", "slides-present-placeholder",
      "slides-present-lost", "slides-present-notes-label",
      "slides-present-notes-included", "slides-analytics-unavailable",
      "slides-analytics-follow-disconnected", "slides-analytics-follow-mode",
      "slides-analytics-follow-live", "slides-analytics-follow-simulated"
    ];
    nearbyKeys.forEach(function (key) {
      const value = catalogs["pt-BR"][key];
      check(typeof value === "string" && value.length > 0 &&
        value !== catalogs.en[key],
        "pt-BR nearby key " + key + " is translated instead of raw English");
    });

    const presentDoc = H.makeDocument();
    const bar = presentDoc.createElement("div");
    bar.className = "slides-toolbar-row-main";
    presentDoc.body.appendChild(bar);
    presentDoc.querySelector = function (selector) {
      if (selector === "#slides-app .slides-toolbar-row-main") return bar;
      return null;
    };
    const presentSandbox = H.makeSandbox(presentDoc);
    presentSandbox.context.gbT = function (key, fallback) {
      if (Object.prototype.hasOwnProperty.call(catalogs["pt-BR"], key)) {
        return catalogs["pt-BR"][key];
      }
      return fallback == null ? key : String(fallback);
    };
    H.load(path.join("slides", "modules", "91b_present_chat.js"), presentSandbox);
    const notesBtn = presentDoc.getElementById("slPresentNotesChatBtn");
    check(notesBtn !== null, "present-with-notes toolbar button is created");
    check(notesBtn &&
      notesBtn.getAttribute("data-i18n-title") === "slides-present-notes-chat" &&
      notesBtn.getAttribute("data-i18n-aria-label") === "slides-present-notes-chat",
      "present-with-notes button carries the slides-present-notes-chat i18n keys");
    check(notesBtn && notesBtn.title === ptButton &&
      notesBtn.getAttribute("aria-label") === ptButton,
      "present-with-notes button title and aria-label render the pt-BR translation");
  }

  // 14. Presenter View, zoom, thumbnail and share-dialog labels are localized
  // in all ten catalogs, wired into the shell/helpers and rendered in pt-BR.
  {
    const repo = path.join(__dirname, "..", "..", "..", "..");
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    function parseFtl(file) {
      const map = {};
      read(file).split(/\r?\n/).forEach(function (line) {
        if (!/^[a-z0-9-]+ = /.test(line)) return;
        const at = line.indexOf(" = ");
        map[line.slice(0, at)] = line.slice(at + 3);
      });
      return map;
    }
    function countKey(file, key) {
      return read(file).split(/\r?\n/).filter(function (line) {
        return line.indexOf(key + " = ") === 0;
      }).length;
    }
    const outlineKeys = [
      "slides-present-view", "slides-zoom-level", "slides-zoom-label",
      "slides-duplicate-slide", "slides-delete-slide", "slides-delete-element",
      "slides-paragraph-formatting", "slides-text-formatting",
      "slides-text-color", "slides-shape-fill", "slides-rotation-degrees",
      "slides-reset-rotation", "slides-qa-aria", "slides-qa-title",
      "slides-qa-placeholder", "slides-qa-question-aria", "slides-qa-ask",
      "slides-qa-empty", "slides-qa-anonymous", "slides-qa-you",
      "slides-qa-attendee", "slides-qa-answered", "slides-qa-open",
      "slides-qa-reopen", "slides-qa-mark-answered", "slides-qa-question-asked",
      "slides-qa-opened", "slides-qa-asked", "slides-qa-presenting",
      "slides-qa-stopped-presenting", "slides-qa-moved", "slides-qa-presenter",
      "slides-laser-on", "slides-laser-off"
    ];
    const shareKeys = [
      "slides-share-dialog-title", "slides-comments-dialog-title",
      "slides-activity-dialog-title", "slides-versions-dialog-title",
      "slides-share-fallback-title", "slides-comment-action",
      "slides-comments-element-title"
    ];
    const outlineCatalogs = {}, shareCatalogs = {};
    locales.forEach(function (locale) {
      const outlineFile = path.join(repo, "botlib", "locales", locale, "slides-outline.ftl");
      const shareFile = path.join(repo, "botlib", "locales", locale, "slides-share.ftl");
      outlineCatalogs[locale] = parseFtl(outlineFile);
      shareCatalogs[locale] = parseFtl(shareFile);
    });
    outlineKeys.forEach(function (key) {
      check(typeof outlineCatalogs.en[key] === "string" &&
        outlineCatalogs.en[key].trim().length > 0,
        "en defines slides-outline key " + key);
      locales.forEach(function (locale) {
        const file = path.join(repo, "botlib", "locales", locale, "slides-outline.ftl");
        check(countKey(file, key) === 1,
          locale + "/slides-outline.ftl defines " + key + " exactly once");
        const value = outlineCatalogs[locale][key];
        check(typeof value === "string" && value.trim().length > 0 &&
          value === value.trim(),
          locale + " defines a non-empty " + key + " value");
        if (locale !== "en") {
          check(value !== outlineCatalogs.en[key],
            locale + " translates " + key + " instead of copying English");
        }
      });
    });
    shareKeys.forEach(function (key) {
      check(typeof shareCatalogs.en[key] === "string" &&
        shareCatalogs.en[key].trim().length > 0,
        "en defines slides-share key " + key);
      locales.forEach(function (locale) {
        const file = path.join(repo, "botlib", "locales", locale, "slides-share.ftl");
        check(countKey(file, key) === 1,
          locale + "/slides-share.ftl defines " + key + " exactly once");
        const value = shareCatalogs[locale][key];
        check(typeof value === "string" && value.trim().length > 0 &&
          value === value.trim(),
          locale + " defines a non-empty " + key + " value");
        if (locale !== "en") {
          check(value !== shareCatalogs.en[key],
            locale + " translates " + key + " instead of copying English");
        }
      });
    });

    const ptOutline = outlineCatalogs["pt-BR"];
    const ptShare = shareCatalogs["pt-BR"];
    const ptInsert = parseFtl(path.join(repo, "botlib", "locales", "pt-BR",
      "slides-insert.ftl"));
    check(/apresentador/i.test(ptOutline["slides-present-view"]) &&
      !/presenter/i.test(ptOutline["slides-present-view"]),
      "pt-BR slides-present-view is localized Portuguese");
    check(/zoom/i.test(ptOutline["slides-zoom-level"]) &&
      ptOutline["slides-zoom-level"] !== outlineCatalogs.en["slides-zoom-level"],
      "pt-BR slides-zoom-level is localized Portuguese");
    check(/Duplicar/i.test(ptOutline["slides-duplicate-slide"]) &&
      /Excluir/i.test(ptOutline["slides-delete-slide"]),
      "pt-BR slide duplicate/delete labels are localized Portuguese");
    check(/Compartilhar/i.test(ptShare["slides-share-dialog-title"]) &&
      /Comentários/i.test(ptShare["slides-comments-dialog-title"]),
      "pt-BR share and comments dialog titles are localized Portuguese");

    function ptCatalog() {
      return Object.assign({}, ptOutline, ptShare, ptInsert,
        { "slides-zoom-reset": "100%" });
    }
    function translateFrom(map, key, fallback, params) {
      let text = Object.prototype.hasOwnProperty.call(map, key) ? map[key] : fallback;
      if (text === undefined || text === null) text = fallback === undefined || fallback === null ? key : fallback;
      text = String(text);
      if (params && typeof params === "object") {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
          text = text.split("{ $" + name + " }").join(String(params[name]));
          text = text.split("{$" + name + "}").join(String(params[name]));
        });
      }
      return text;
    }

    const html = read(path.join(SUITE, "slides", "slides.html"));
    function tagWithId(id) {
      const match = new RegExp('<[^>]*\\bid="' + id + '"[^>]*>').exec(html);
      return match ? match[0] : "";
    }
    const presenterTag = tagWithId("presenterBtn");
    check(presenterTag.indexOf('data-i18n-title="slides-present-view"') >= 0 &&
      presenterTag.indexOf('data-i18n-aria-label="slides-present-view"') >= 0,
      "#presenterBtn carries slides-present-view title/aria keys");
    const zoomPctTag = tagWithId("slZoomPct");
    check(zoomPctTag.indexOf('data-i18n-aria-label="slides-zoom-level"') >= 0 &&
      zoomPctTag.indexOf('data-i18n-title="slides-zoom-reset"') >= 0,
      "#slZoomPct carries localized zoom title/aria keys");
    check(tagWithId("newSlideBtn").indexOf('data-i18n-title="slides-insert-new-slide"') >= 0 &&
      tagWithId("slDeleteBtn").indexOf('data-i18n-title="slides-delete-element"') >= 0 &&
      tagWithId("rotationInput").indexOf('data-i18n-title="slides-rotation-degrees"') >= 0 &&
      tagWithId("resetRotationBtn").indexOf('data-i18n-title="slides-reset-rotation"') >= 0,
      "remaining toolbar controls carry localized title/aria keys");
    check(html.indexOf('data-i18n-aria-label="slides-zoom-label"') >= 0 &&
      html.indexOf('data-i18n-aria-label="slides-paragraph-formatting"') >= 0 &&
      html.indexOf('data-i18n-aria-label="slides-text-formatting"') >= 0 &&
      html.indexOf('data-i18n-title="slides-text-color"') >= 0 &&
      html.indexOf('data-i18n-title="slides-shape-fill"') >= 0,
      "toolbar groups and colour pickers carry localized keys");
    check(html.indexOf("/suite/slides/modules/08c_slide_control_i18n.js") >= 0,
      "slides.html loads the slide control i18n module");

    // DOM rendering: static controls + server-rendered thumbnail actions.
    const controlDoc = H.makeDocument();
    const presenterBtn = controlDoc.createElement("button");
    presenterBtn.id = "presenterBtn";
    presenterBtn.setAttribute("title", "Presenter View");
    presenterBtn.setAttribute("aria-label", "Presenter View");
    controlDoc.body.appendChild(presenterBtn);
    const zoomPct = controlDoc.createElement("button");
    zoomPct.id = "slZoomPct";
    zoomPct.setAttribute("title", "100%");
    zoomPct.setAttribute("aria-label", "Zoom level");
    controlDoc.body.appendChild(zoomPct);
    const newSlideBtn = controlDoc.createElement("button");
    newSlideBtn.id = "newSlideBtn";
    newSlideBtn.setAttribute("title", "New Slide");
    newSlideBtn.setAttribute("aria-label", "New Slide");
    controlDoc.body.appendChild(newSlideBtn);
    const deleteElementBtn = controlDoc.createElement("button");
    deleteElementBtn.id = "slDeleteBtn";
    deleteElementBtn.setAttribute("title", "Delete element");
    deleteElementBtn.setAttribute("aria-label", "Delete element");
    controlDoc.body.appendChild(deleteElementBtn);
    const thumbsHost = controlDoc.createElement("div");
    thumbsHost.id = "sidebar-thumbs";
    const dupBtn = controlDoc.createElement("button");
    dupBtn.setAttribute("hx-post", "/api/slides/slide/duplicate");
    dupBtn.setAttribute("title", "Duplicate slide");
    dupBtn.setAttribute("aria-label", "Duplicate slide");
    const delBtn = controlDoc.createElement("button");
    delBtn.setAttribute("hx-post", "/api/slides/slide/delete");
    delBtn.setAttribute("title", "Delete slide");
    delBtn.setAttribute("aria-label", "Delete slide");
    thumbsHost.appendChild(dupBtn);
    thumbsHost.appendChild(delBtn);
    controlDoc.body.appendChild(thumbsHost);
    const controlSandbox = H.makeSandbox(controlDoc);
    const ptMap = ptCatalog();
    controlSandbox.context.gbT = function (key, fallback, params) {
      return translateFrom(ptMap, key, fallback, params);
    };
    H.load(path.join("slides", "modules", "08c_slide_control_i18n.js"), controlSandbox);
    const controlApi = controlSandbox.context.GBSlidesControlI18n;
    check(controlApi && typeof controlApi.localize === "function",
      "slide control i18n module exposes localize()");
    check(presenterBtn.getAttribute("title") === ptOutline["slides-present-view"] &&
      presenterBtn.getAttribute("aria-label") === ptOutline["slides-present-view"] &&
      presenterBtn.getAttribute("data-i18n-title") === "slides-present-view",
      "presenter button DOM renders pt-BR title and aria-label");
    check(zoomPct.getAttribute("aria-label") === ptOutline["slides-zoom-level"] &&
      zoomPct.getAttribute("title") === "100%" &&
      zoomPct.getAttribute("data-i18n-aria-label") === "slides-zoom-level",
      "zoom control DOM renders pt-BR aria-label and reset title");
    check(newSlideBtn.getAttribute("title") === ptInsert["slides-insert-new-slide"] &&
      deleteElementBtn.getAttribute("title") === ptOutline["slides-delete-element"],
      "new-slide and delete-element controls render pt-BR labels");
    check(dupBtn.getAttribute("title") === ptOutline["slides-duplicate-slide"] &&
      dupBtn.getAttribute("aria-label") === ptOutline["slides-duplicate-slide"] &&
      dupBtn.getAttribute("data-i18n-title") === "slides-duplicate-slide",
      "duplicate-slide thumbnail button renders pt-BR title and aria-label");
    check(delBtn.getAttribute("title") === ptOutline["slides-delete-slide"] &&
      delBtn.getAttribute("aria-label") === ptOutline["slides-delete-slide"] &&
      delBtn.getAttribute("data-i18n-title") === "slides-delete-slide",
      "delete-slide thumbnail button renders pt-BR title and aria-label");

    // Zoom module also updates the zoom-level aria-label from the catalog.
    const zoomDoc = H.makeDocument();
    const zoomCtrl = zoomDoc.createElement("button");
    zoomCtrl.id = "slZoomPct";
    zoomCtrl.setAttribute("title", "100%");
    zoomCtrl.setAttribute("aria-label", "Zoom level");
    zoomDoc.body.appendChild(zoomCtrl);
    zoomDoc.querySelector = function () { return null; };
    const zoomSandbox = H.makeSandbox(zoomDoc);
    zoomSandbox.context.gbT = function (key, fallback, params) {
      return translateFrom(ptMap, key, fallback, params);
    };
    H.load(path.join("slides", "modules", "04e_zoom.js"), zoomSandbox);
    check(zoomCtrl.getAttribute("aria-label") === ptOutline["slides-zoom-level"] &&
      zoomCtrl.getAttribute("title") === "100%",
      "04e_zoom renders the localized zoom-level aria-label");

    // Share/comments/activity/versions dialogs receive localized titles.
    const collabDoc = H.makeDocument();
    const presTitle = collabDoc.createElement("input");
    presTitle.id = "presTitle";
    presTitle.value = "Apresentação sem título";
    collabDoc.body.appendChild(presTitle);
    collabDoc.querySelector = function () { return null; };
    const collabSandbox = H.makeSandbox(collabDoc);
    collabSandbox.context.gbT = function (key, fallback, params) {
      return translateFrom(ptCatalog(), key, fallback, params);
    };
    collabSandbox.context.getSlidesPresentationId = function () { return "deck-4776"; };
    let openedShare = null, openedComments = null, openedActivity = null, openedVersions = null;
    collabSandbox.context.GBCollabShare = { open: function (opts) { openedShare = opts; } };
    collabSandbox.context.GBCollabComments = {
      open: function (opts) { openedComments = opts; },
      bindBadge: function () {}
    };
    collabSandbox.context.GBCollabActivity = {
      open: function (opts) { openedActivity = opts; },
      record: function () {}
    };
    collabSandbox.context.GBCollabVersions = {
      open: function (opts) { openedVersions = opts; }
    };
    collabSandbox.context.GBCollabConflict = { start: function () {} };
    H.load(path.join("slides", "slides-collab.js"), collabSandbox);
    const ctx = collabSandbox.context;
    ["openSlidesShare", "openSlidesComments", "openSlidesActivity", "openSlidesVersions"]
      .forEach(function (name) { if (typeof ctx[name] === "function") ctx[name](); });
    const expectedTitle = "Apresentação sem título";
    check(openedShare && openedShare.title ===
      ptShare["slides-share-dialog-title"].replace("{title}", expectedTitle),
      "share dialog title renders pt-BR with the deck title");
    check(openedComments && openedComments.title ===
      ptShare["slides-comments-dialog-title"].replace("{title}", expectedTitle) &&
      openedActivity && openedActivity.title ===
      ptShare["slides-activity-dialog-title"].replace("{title}", expectedTitle) &&
      openedVersions && openedVersions.title ===
      ptShare["slides-versions-dialog-title"].replace("{title}", expectedTitle),
      "comments, activity and version-history dialog titles render pt-BR");

    // Delivery tools menu renders the localized Presenter View entry.
    const menuDoc = H.makeDocument();
    menuDoc.readyState = "loading";
    const menuPresenterBtn = menuDoc.createElement("button");
    menuPresenterBtn.id = "presenterBtn";
    menuDoc.body.appendChild(menuPresenterBtn);
    const menuToolsBtn = menuDoc.createElement("button");
    menuToolsBtn.id = "slDeliveryToolsBtn";
    menuDoc.body.appendChild(menuToolsBtn);
    const menuSandbox = H.makeSandbox(menuDoc);
    menuSandbox.context.gbT = function (key, fallback, params) {
      return translateFrom(ptCatalog(), key, fallback, params);
    };
    ["51_delivery_state.js", "54_delivery_sections.js", "56_delivery_rehearsal.js",
      "59_delivery_init.js"].forEach(function (name) {
      H.load(path.join("slides", "modules", name), menuSandbox);
    });
    const D = menuSandbox.context.GBSlidesDelivery;
    D.captions = { apply: function () {} };
    D.recording = { resume: function () {} };
    D.init();
    menuToolsBtn.click();
    const menuButtons = findNodes(menuDoc.body, function (node) {
      return String(node.tagName || "").toUpperCase() === "BUTTON";
    });
    const presenterMenuItem = menuButtons.filter(function (button) {
      return button.textContent === ptOutline["slides-present-view"] &&
        (" " + button.className + " ").indexOf(" sd-btn-menu ") >= 0;
    })[0];
    check(!!presenterMenuItem,
      "delivery tools menu renders the localized Presenter View item in pt-BR");

    // Comments and presenter Q&A modules use catalog keys instead of raw English.
    const commentsSrc = read(path.join(SUITE, "slides", "modules", "06_comments.js"));
    check(commentsSrc.indexOf('tr("slides-comments-element-title"') >= 0 &&
      commentsSrc.indexOf('tr("slides-comment-action"') >= 0,
      "slide element comments use localized dialog title and menu action keys");
    const presenterSrc = read(path.join(SUITE, "slides", "modules", "07_presenter.js"));
    check(presenterSrc.indexOf('tr("slides-qa-title"') >= 0 &&
      presenterSrc.indexOf('tr("slides-qa-aria"') >= 0 &&
      presenterSrc.indexOf('tr("slides-laser-on"') >= 0,
      "presenter Q&A and laser labels use localized catalog keys");
  }

  if (failures.length) {
    console.error("\n" + failures.length + " failed, " + passed + " passed");
    process.exit(1);
  }
  console.log("issue_4776_slides_mvp_offline.js: " + passed + " passed");
}

main().catch(function (error) {
  console.error(error);
  process.exit(1);
});
