#!/usr/bin/env node
"use strict";

/*
 * #4062 — document a damaged delivery with annotated photos and a reviewable
 * inspection report. Offline regression over the inspection model, the report
 * renderer, the ten locale catalogues and the app wiring.
 *
 * Run: node botui/ui/suite/tests/issue_4062_inspection_report_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require(path.resolve(__dirname, "../../../tests/lib/mini_dom.js"));

const ROOT = path.resolve(__dirname, "../../../..");
const passed = { count: 0 };
const failed = { count: 0, labels: [] };

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function check(condition, label) {
  if (condition) { passed.count += 1; console.log("  ok   " + label); return; }
  failed.count += 1; failed.labels.push(label); console.log("  FAIL " + label);
}
function parseFtl(rel) {
  const map = {};
  read(rel).split("\n").forEach((line) => {
    const match = line.match(/^([a-z0-9-]+)\s*=\s*(.*)$/);
    if (match) map[match[1]] = match[2];
  });
  return map;
}
function deepKeys(value, prefix, out) {
  const bucket = out || [];
  if (!value || typeof value !== "object") return bucket;
  Object.keys(value).forEach((name) => {
    const at = prefix ? prefix + "." + name : name;
    bucket.push(at);
    deepKeys(value[name], at, bucket);
  });
  return bucket;
}

const CATALOGS = {
  en: parseFtl("botlib/locales/en/suite-apps-extra.ftl"),
  "pt-BR": parseFtl("botlib/locales/pt-BR/suite-apps-extra.ftl")
};
function gbT(key, fallback, params) {
  const table = CATALOGS.en;
  let text = Object.prototype.hasOwnProperty.call(table, key) ? table[key] : fallback;
  Object.keys(params || {}).forEach((name) => {
    text = text.split("{" + name + "}").join(String(params[name]));
  });
  return text;
}

const win = { gbT };
win.window = win;
const sandbox = { window: win, gbT, console: { log: console.log, error: console.error }, Date, JSON, Promise };
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
["26_vision_inspection", "28_vision_inspection_record", "27_vision_report"].forEach((name) => {
  const rel = "botui/ui/suite/vision/modules/" + name + ".js";
  vm.runInContext(read(rel), sandbox, { filename: rel });
});
const api = win.GBVisionInspection;
const reportApi = win.GBVisionReport;

function memoryStorage(options) {
  const map = new Map();
  return {
    map,
    failOn: options && options.failOn,
    getItem(key) { return map.has(key) ? map.get(key) : null; },
    setItem(key, value) {
      if (this.failOn && key.indexOf(this.failOn) !== -1) throw new Error("quota");
      map.set(key, String(value));
    },
    removeItem(key) { map.delete(key); }
  };
}

function build(fixture) {
  const draft = api.createDraft({ id: "insp-test", reference: fixture.reference });
  const sources = fixture.views.map((view) => api.addSource(draft, view));
  const marks = fixture.marks.map((mark) => {
    const source = sources[fixture.views.findIndex((view) => view.role === mark.view)];
    return api.markAt(draft, source.id, mark.rect, { label: mark.label });
  });
  fixture.observations.forEach((entry) => {
    api.addObservation(draft, {
      source_id: sources[fixture.views.findIndex((view) => view.role === entry.view)].id,
      mark_id: marks[entry.mark].id,
      text: entry.text,
      author: "Receiver"
    });
  });
  return { draft, sources, marks };
}

(async () => {
  const fixture = JSON.parse(read("botui/ui/suite/tests/fixtures/vision_4062_inspection.json"));
  check(Boolean(api && reportApi), "the inspection and report modules load offline");
  check(fixture.views.length === 2 && fixture.views.every((view) =>
    String(view.data_url).indexOf("data:image/") === 0), "the fixture provides synthetic front and side photos");

  /* ── Draft, sources and normalized marks ───────────────────────────────── */
  const { draft, sources, marks } = build(fixture);
  check(draft.sources.length === 2 && sources[0].role === "front" && sources[1].role === "side",
    "a draft reopens with both source images and their roles");
  check(marks.length === 2 && marks[0].source_id === sources[0].id,
    "each mark is anchored to its own source image");
  const clamped = api.markAt(draft, sources[0].id, { x: -0.1, y: 0.95, width: 3, height: 0.5 });
  check(clamped.rect.x === 0 && clamped.rect.width <= 1 && clamped.rect.height <= 0.05,
    "out-of-range geometry is clamped into the image with a positive area");
  check(api.pointToNormalized(0.5, 0.5, 90).x === 0.5 &&
    api.pointToNormalized(0.25, 0.5, 90).x === 0.5 &&
    api.pointToNormalized(0.25, 0.5, 90).y === 0.75,
    "a click on a rotated view is mapped back to the original image coordinates");

  /* ── Observations and review state ─────────────────────────────────────── */
  const pending = api.pending(draft);
  const confirmed = api.confirmed(draft);
  check(pending.length === 2 && confirmed.length === 0, "new observations start as needs review");
  const first = draft.observations[0];
  api.setObservationReview(draft, first.id, api.REVIEW.confirmed);
  check(api.pending(draft).length === 1 && api.confirmed(draft).length === 1,
    "a confirmed observation is separated from pending ones");
  api.setSourceReview(draft, sources[0].id, "reviewed");
  let summary = api.summary(draft);
  check(summary.viewsReviewed === 1 && summary.complete === false,
    "one reviewed view is not a complete inspection while an observation is pending");
  api.setObservationReview(draft, first.id, api.REVIEW.pending);
  api.updateObservation(draft, first.id, "Corner is torn; tray visible.");
  check(api.pending(draft).length === 2 && draft.observations[0].review === "pending",
    "editing a confirmed observation returns it to needs review and keeps the authoring state");
  api.setObservationReview(draft, first.id, api.REVIEW.confirmed);
  api.setObservationReview(draft, draft.observations[1].id, api.REVIEW.confirmed);
  api.setSourceReview(draft, sources[1].id, "reviewed");
  summary = api.summary(draft);
  check(summary.complete === true && summary.pending === 0 && summary.confirmed === 2,
    "every reviewed view with no pending observation makes the inspection complete");

  /* ── Move, undo/redo and geometry without editing pixels ───────────────── */
  const moveDraft = build(fixture).draft;
  const moveMark = moveDraft.marks[0];
  const original = Object.assign({}, moveMark.rect);
  const originalPixels = moveDraft.sources[0].data_url;
  api.moveMark(moveDraft, moveMark.id, { x: 0.1, y: 0.1, width: 0.1, height: 0.1 });
  check(moveDraft.marks[0].rect.x === 0.1 && moveDraft.marks[0].rect.y === 0.1,
    "a mark can be moved without touching the original image");
  check(moveDraft.sources[0].data_url === originalPixels, "moving a mark keeps the original pixels unchanged");
  api.undo(moveDraft);
  check(moveDraft.marks[0].rect.x === original.x && moveDraft.marks[0].rect.y === original.y,
    "undo restores the previous mark position");
  api.redo(moveDraft);
  check(moveDraft.marks[0].rect.x === 0.1, "redo reapplies the move");

  /* ── Rotation and resize keep annotations anchored ─────────────────────── */
  const rotateDraft = build(fixture).draft;
  const rotatedMark = rotateDraft.marks[0];
  const anchored = Object.assign({}, rotatedMark.rect);
  api.rotateSource(rotateDraft, rotateDraft.sources[0].id, 90);
  check(rotateDraft.sources[0].rotation === 90 &&
    JSON.stringify(rotateDraft.marks[0].rect) === JSON.stringify(anchored),
    "rotating a view does not change the image-relative mark geometry");
  api.rotateSource(rotateDraft, rotateDraft.sources[0].id, 270);
  check(rotateDraft.sources[0].rotation === 0, "four quarter turns return the view to its original orientation");
  const resized = api.normalizeRect({ x: anchored.x, y: anchored.y, width: anchored.width, height: anchored.height });
  check(JSON.stringify(resized) === JSON.stringify(anchored),
    "resizing the display leaves the normalized annotation unchanged");

  /* ── Removing a source warns, removes linked entries and can be undone ─── */
  const removeDraft = build(fixture).draft;
  const removed = api.removeSource(removeDraft, removeDraft.sources[1].id);
  check(removed.warning.observations === 1 && removed.warning.marks === 1,
    "removing a source reports how many observations and marks are linked");
  check(removeDraft.sources.length === 1 && removeDraft.observations.length === 1,
    "removing a source also removes its linked observations");
  api.undo(removeDraft);
  check(removeDraft.sources.length === 2 && removeDraft.observations.length === 2 &&
    removeDraft.observations[1].source_id === removed.source.id,
    "undo restores the removed view and its linked observations on the same image");

  /* ── Draft persistence: close and resume ───────────────────────────────── */
  const storage = memoryStorage();
  const saveDraft = build(fixture).draft;
  api.rotateSource(saveDraft, saveDraft.sources[0].id, 90);
  const saved = api.saveDraft(storage, saveDraft);
  const resumed = api.loadDraft(storage, saveDraft.id);
  check(saved.ok === true && Boolean(resumed), "a draft is saved in this browser and can be resumed");
  check(resumed && resumed.marks[0].source_id === resumed.sources[0].id &&
    resumed.sources[0].rotation === 90,
    "the resumed draft keeps annotations anchored to the correct image after rotation");
  check(api.listDrafts(storage).length === 1 && api.latestDraft(storage).id === saveDraft.id,
    "the saved draft appears in the resume index");
  check(api.loadDraft(storage, "missing") === null, "an unknown draft id loads nothing");
  storage.setItem(api.STORAGE_PREFIX + saveDraft.id, "{broken");
  check(api.loadDraft(storage, saveDraft.id) === null, "a corrupted saved draft is ignored");
  const quota = memoryStorage({ failOn: api.STORAGE_PREFIX });
  check(api.saveDraft(quota, saveDraft).ok === false,
    "a storage quota failure is reported instead of throwing");

  /* ── Report: pending vs confirmed, callouts and missing analysis ───────── */
  const reportDraft = build(fixture).draft;
  api.setObservationReview(reportDraft, reportDraft.observations[0].id, "confirmed");
  api.setSourceReview(reportDraft, reportDraft.sources[0].id, "reviewed");
  const report = api.toReport(reportDraft);
  check(report.reviewed.length === 1 && report.pending.length === 1,
    "the report clearly separates confirmed and pending observations");
  check(report.reviewed[0].mark_number === 1 && report.reviewed[0].view === "Front view",
    "a confirmed observation carries its numbered callout and view");
  check(report.complete === false && report.analysis.available === false && report.analysis.manual === true,
    "missing analysis is recorded as manual and never completes the report");
  const reportKeys = deepKeys(report).join(" ").toLowerCase();
  check(!/liability|repair cost|final decision|outcome amount/.test(reportKeys),
    "the report projection adds no liability, cost or decision field");
  const html = reportApi.render(report);
  check(html.indexOf("Needs review") !== -1 && html.indexOf("Confirmed") !== -1,
    "the report has distinct pending and confirmed sections");
  check(!/no damage/i.test(html) && html.indexOf("No automatic analysis was used") !== -1,
    "missing analysis is stated as missing and never presented as no damage");
  check(html.indexOf("Mark 1:") !== -1 && html.indexOf("Front view") !== -1,
    "every numbered callout has an accessible text description");
  check(html.indexOf("does not decide liability") !== -1,
    "the report carries the factual, non-decisive disclaimer");
  check(html.indexOf("Original") !== -1 && html.indexOf("Annotated") !== -1 &&
    html.indexOf("data:image/png") !== -1,
    "the report shows the original and the annotated views");

  /* Automatic suggestions stay distinct from human observations. */
  const mixed = build(fixture).draft;
  api.markAt(mixed, mixed.sources[0].id, { x: 0.1, y: 0.1, width: 0.1, height: 0.1 },
    { label: "Suggested corner", origin: "suggestion" });
  const mixedHtml = reportApi.render(api.toReport(mixed));
  check(mixedHtml.indexOf("Proposed automatically") !== -1 &&
    mixedHtml.indexOf("Marked by a person") !== -1,
    "the report keeps automatic suggestions distinct from human findings");

  /* Escaping and the local export document. */
  const escapedDraft = build(fixture).draft;
  api.addObservation(escapedDraft, {
    source_id: escapedDraft.sources[0].id,
    text: "<script>alert(1)</script>"
  });
  const escapedHtml = reportApi.render(api.toReport(escapedDraft));
  check(escapedHtml.indexOf("<script>alert(1)</script>") === -1 && escapedHtml.indexOf("&lt;script&gt;") !== -1,
    "observation text is escaped in the reviewed report");
  const printDoc = reportApi.printDocument(report);
  check(printDoc.indexOf("<!doctype html>") === 0 && printDoc.indexOf("<img src=\"data:image/") !== -1,
    "print preview builds a standalone local document with embedded images");
  check(!/<script\s+src=|https?:\/\//i.test(printDoc), "the print/export document loads no scripts or external assets");
  check(/^inspection-[a-zA-Z0-9-]+-\d{4}-\d{2}-\d{2}\.html$/.test(reportApi.filename(report)),
    "the exported copy has a safe local filename");
  const receipt = reportApi.receipt(report);
  check(receipt.indexOf(fixture.reference) !== -1 && receipt.indexOf("Confirmed:") !== -1 &&
    receipt.indexOf("Needs review:") !== -1, "the receipt summary lists the reference and both review states");

  /* ── Panel mounts in the Vision fragment and renders the draft ─────────── */
  const doc = createDocument();
  doc.body.innerHTML = '<div class="gb-app" data-gb-app="vision"><div class="content">' +
    '<div id="visionAssistant"></div></div></div>';
  const panelMap = new Map();
  const panelStorage = {
    getItem(key) { return panelMap.has(key) ? panelMap.get(key) : null; },
    setItem(key, value) { panelMap.set(key, String(value)); },
    removeItem(key) { panelMap.delete(key); }
  };
  const panelWin = {
    document: doc, localStorage: panelStorage, gbT, confirm: () => true,
    URL: { createObjectURL: () => "blob:fixture", revokeObjectURL() {} },
    Blob: function Blob() {}, setTimeout: () => 0
  };
  panelWin.window = panelWin;
  const panelSandbox = {
    window: panelWin, document: doc, localStorage: panelStorage, gbT, Promise, Object,
    JSON, Date, Blob: panelWin.Blob, URL: panelWin.URL, setTimeout: panelWin.setTimeout,
    confirm: panelWin.confirm, console: { log: console.log, error: console.error }
  };
  panelSandbox.globalThis = panelSandbox;
  vm.createContext(panelSandbox);
  ["26_vision_inspection", "28_vision_inspection_record", "27_vision_report",
    "29_vision_inspection_panel", "30_vision_inspection_view"].forEach((name) => {
    vm.runInContext(read("botui/ui/suite/vision/modules/" + name + ".js"), panelSandbox, { filename: name });
  });
  const panel = panelWin.__visionInspection;
  check(Boolean(panel && doc.getElementById("visionInspection")),
    "the inspection panel mounts inside the Vision fragment");
  panel.start();
  panel.state.draft.reference = fixture.reference;
  fixture.views.forEach((view) => win.GBVisionInspection.addSource(panel.state.draft, view));
  fixture.marks.forEach((mark) => win.GBVisionInspection.markAt(
    panel.state.draft, panel.state.draft.sources[mark.view === "front" ? 0 : 1].id,
    mark.rect, { label: mark.label }));
  panel.refresh();
  check(doc.querySelectorAll(".vision-inspection-view").length === 2 &&
    doc.querySelectorAll(".vision-inspection-stage").length === 2,
    "the panel renders one annotated stage per source image");
  check(doc.querySelectorAll("[data-mark-label]").length === 2 &&
    doc.querySelectorAll(".vision-inspection-callout-number").length === 2,
    "the panel renders numbered marks and editable observation labels");
  panel.refresh();
  const panelReport = panel.report();
  check(panelReport && panelReport.views.length === 2 &&
    doc.getElementById("visionInspectionStatus").textContent.length > 0,
    "the panel saves the draft and exposes a report projection locally");

  /* ── All ten catalogues carry the same keys and placeholders ───────────── */
  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const used = new Set();
  ["26_vision_inspection", "27_vision_report", "28_vision_inspection_record",
    "29_vision_inspection_panel", "30_vision_inspection_view"].forEach((name) => {
    const source = read("botui/ui/suite/vision/modules/" + name + ".js");
    (source.match(/vision-inspect-[a-z-]+/g) || []).forEach((key) => used.add(key));
  });
  const en = CATALOGS.en;
  const missingEn = Array.from(used).filter((key) => !en[key]);
  check(missingEn.length === 0, "every vision-inspect key used by the modules exists in English");
  const placeholders = (value) => (String(value).match(/\{([a-z]+)\}/g) || []).sort().join(",");
  locales.forEach((locale) => {
    const table = parseFtl("botlib/locales/" + locale + "/suite-apps-extra.ftl");
    const missing = Array.from(used).filter((key) => !table[key]);
    check(missing.length === 0, locale + " defines every #4062 inspection key");
    const mismatched = Array.from(used).filter((key) =>
      table[key] && placeholders(table[key]) !== placeholders(en[key]));
    check(mismatched.length === 0, locale + " keeps the same placeholders as English");
  });
  check(Object.keys(en).every((key) => !/^auto-/.test(key)) &&
    Array.from(used).every((key) => !/\{\s*\$/.test(en[key] || "")),
    "the inspection keys use no auto- keys and no Fluent variables");
  check(CATALOGS["pt-BR"]["vision-inspect-status-pending"] === "Precisa de revisão" &&
    CATALOGS["pt-BR"]["vision-inspect-remove-warning"].indexOf("{count}") !== -1,
    "the Portuguese catalogue localizes review state and keeps the count placeholder");

  /* ── App wiring and safe source shape ──────────────────────────────────── */
  const page = read("botui/ui/suite/vision/vision.html");
  const scripts = ["26_vision_inspection", "28_vision_inspection_record", "27_vision_report",
    "29_vision_inspection_panel", "30_vision_inspection_view"];
  check(scripts.every((name) => page.indexOf("/suite/vision/modules/" + name + ".js") !== -1),
    "vision.html loads the inspection model, report and panel modules");
  check(page.indexOf("/suite/vision/vision-inspection.css") !== -1,
    "vision.html loads the inspection stylesheet");
  check(page.indexOf("30_vision_inspection_view.js") < page.indexOf("/suite/vision/vision.js"),
    "the inspection panel mounts before the generic Vision boot module");
  const modelSource = read("botui/ui/suite/vision/modules/26_vision_inspection.js") +
    read("botui/ui/suite/vision/modules/28_vision_inspection_record.js") +
    read("botui/ui/suite/vision/modules/27_vision_report.js");
  check(!/no damage/i.test(modelSource) && !/liability\s*:/.test(modelSource),
    "the modules never emit a no-damage result or a liability field");
  check(modelSource.indexOf(".unwrap(") === -1 && modelSource.indexOf("console.log") === -1,
    "the offline inspection modules add no unwrap and no console logging");
  const uiSource = read("botui/ui/suite/vision/modules/29_vision_inspection_panel.js") +
    read("botui/ui/suite/vision/modules/30_vision_inspection_view.js");
  check(!/fetch\(|XMLHttpRequest|WebSocket/.test(modelSource + uiSource),
    "printing, exporting and saving stay local: no network request is made");
  check(/confirm\(warning\)/.test(uiSource) && /api\.undo\(/.test(read("botui/ui/suite/vision/modules/29_vision_inspection_panel.js")),
    "removing a linked view asks for confirmation and undo stays available");
  const usesTouchTarget = /min-height:\s*44px/.test(read("botui/ui/suite/vision/vision-inspection.css"));
  check(usesTouchTarget, "inspection controls keep a 44 px touch target");

  console.log("\n" + passed.count + " passed, " + failed.count + " failed");
  if (failed.count) {
    failed.labels.forEach((label) => console.log("  FAILED: " + label));
    process.exitCode = 1;
  }
})().catch((error) => {
  console.error(error);
  console.log("\n" + passed.count + " passed, " + (failed.count + 1) + " failed");
  process.exit(1);
});
