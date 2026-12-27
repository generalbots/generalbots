"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const graph = revision => ({revision, themes: {t1: {accent1: "#336699"}, t2: {accent1: "#AA5500"}},
  masters: {m1: {theme_id: "t1"}, m2: {theme_id: "t2"}},
  layouts: {l1: {master_id: "m1", overrides: {}}, l2: {master_id: "m2", overrides: {}}},
  slides: {s1: {layout_id: "l1", overrides: {}}, s2: {layout_id: "l1", overrides: {accent1: "#CC0000"}}, s3: {layout_id: "l2", overrides: {}}}});
const order = ["s3", "s1", "s2"]; // Opened order may differ from source part names.
function fixture() {
  const stored = new Map(), calls = [], refreshed = [];
  let deck = "test-deck";
  const window = {localStorage: {getItem: k => stored.get(k), setItem: (k,v) => stored.set(k,v)},
    getSlidesPresentationId: () => deck,
    applyOpenedDeck: (...args) => refreshed.push(args),
    GBSlidesCore: {preview: async () => ({revision: 7, values: {}, affected_slide_ids: ["s1"], shared_master_ids: ["m1"], saved: false})},
    fetch: async (url, options) => {
      calls.push({url, options});
      return {ok: true, json: async () => options.method === "POST"
        ? {success: true, snapshot: graph(8), slide_order: order, presentation: {id: deck}, target: {path: "test.pptx"}, fidelity: "preserved"}
        : {snapshot: graph(7), slide_order: order}};
    }};
  const context = vm.createContext({window, document: {cookie: "csrf_token=synthetic-test-csrf"}, console});
  for (const module of ["60_masters_state", "theme_persistence"]) {
    vm.runInContext(fs.readFileSync(path.join(__dirname, "../slides/modules", module + ".js"), "utf8"), context);
  }
  return {window, M: window.GBSlidesMasters, calls, stored, refreshed, switchDeck: id => {deck = id;}};
}
(async function () {
  const f = fixture();
  await f.M.loadThemeSource();
  assert.equal(f.M.state.slides.s3.themeId, "t2");
  assert.equal(f.M.state.slides.s2.overrides["color.accent1"], "#CC0000");
  assert.deepEqual(Array.from(f.M.slideKeys(f.M.state)), order);
  assert.equal(f.M.slideKeyAt(f.M.state, 0), "s3");
  assert.equal(f.M.slideIndex(f.M.state, "s3"), 0);
  assert.equal(f.M.slideIndex(f.M.state, "s2"), 2);
  assert.equal(f.M.slideIndex(f.M.fresh(), "4"), 4);
  const proposal = await f.M.previewThemeToken("t1", "color.accent1", "#228855");
  assert.equal(f.calls.length, 1, "preview never writes");
  assert.equal(Object.keys(f.M.pendingThemeEdits()).length, 1);
  await f.M.persistThemeToken(proposal);
  assert.equal(f.calls[1].url, "/api/slides/theme/accent");
  assert.equal(f.calls[1].options.headers["X-CSRF-Token"], "synthetic-test-csrf");
  assert.equal(Object.keys(f.M.pendingThemeEdits()).length, 0);
  assert.equal(f.refreshed.length, 1, "successful write refreshes real canvas");

  const failed = fixture();
  await failed.M.loadThemeSource();
  const draft = await failed.M.previewThemeToken("t1", "color.accent1", "#228855");
  failed.window.fetch = async () => ({ok: false, status: 409});
  await assert.rejects(failed.M.persistThemeToken(draft), /409/);
  assert.equal(Object.keys(failed.M.pendingThemeEdits()).length, 1, "stale save retains input");
  assert.equal(failed.refreshed.length, 0);

  const late = fixture();
  await late.M.loadThemeSource();
  let reply;
  late.window.GBSlidesCore.preview = () => new Promise(resolve => { reply = resolve; });
  const old = late.M.previewThemeToken("t1", "color.accent1", "#228855");
  late.switchDeck("another-deck");
  reply({revision: 7, saved: false, affected_slide_ids: [], shared_master_ids: []});
  await assert.rejects(old, /stale_theme_response/);
  assert.equal(late.calls.length, 1);

  const unavailable = fixture();
  await unavailable.M.loadThemeSource();
  unavailable.window.GBSlidesCore = null;
  await assert.rejects(unavailable.M.previewThemeToken("t1", "color.accent1", "#228855"), /unavailable/);
  assert.equal(Object.keys(unavailable.M.pendingThemeEdits()).length, 1);
  console.log("issue #4848: persistence, CSRF, preview-only, failed-save draft, late reply, unavailable preview checks passed");
})().catch(error => { console.error(error); process.exitCode = 1; });
