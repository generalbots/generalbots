#!/usr/bin/env node
"use strict";

/*
 * #4061 — carton counting: twelve suggestions with one duplicate and one
 * omission become twelve unique reviewed markers; the unreviewed list never
 * claims a reconciled delivery; manual mode never reports "0 suggestions".
 *
 * Offline only: the three module files run in a Node vm with a GBVisionCount
 * namespace and a `gbT` stub backed by the real locale catalogs.
 *
 * Run: node botui/ui/suite/tests/issue_4061_carton_count_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
    "botui/ui/suite/vision/modules/24_count_markers.js",
    "botui/ui/suite/vision/modules/25_count_review.js",
    "botui/ui/suite/vision/modules/26_count_markers_ui.js",
].map((file) => path.join(ROOT, file));
const CSS = path.join(ROOT, "botui/ui/suite/vision/vision-count.css");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
let failed = 0;

function assert(condition, label, detail) {
    if (condition) {
        passed += 1;
        return;
    }
    failed += 1;
    console.error("FAIL:", label, detail == null ? "" : detail);
}

function parseFtl(locale) {
    const file = path.join(ROOT, "botlib/locales", locale, "vision-count.ftl");
    const catalog = {};
    for (const raw of fs.readFileSync(file, "utf8").split("\n")) {
        const line = raw.trim();
        if (!line || line.indexOf("=") < 0) continue;
        const at = line.indexOf("=");
        catalog[line.slice(0, at).trim()] = line.slice(at + 1).trim();
    }
    return catalog;
}

function catalogs() {
    const all = {};
    for (const locale of LOCALES) all[locale] = parseFtl(locale);
    return all;
}

function translator(catalog) {
    return function gbT(key, fallback, params) {
        let text = catalog[key] != null && catalog[key] !== "" ? catalog[key] : fallback;
        Object.keys(params || {}).forEach((name) => {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    };
}

function load(catalog) {
    const win = { gbT: translator(catalog) };
    const context = { window: win, console: console };
    for (const file of MODULES) {
        vm.runInNewContext(fs.readFileSync(file, "utf8"), context, { filename: file });
    }
    return win.GBVisionCount;
}

function usedKeys() {
    const keys = new Set();
    for (const file of MODULES) {
        const source = fs.readFileSync(file, "utf8");
        for (const match of source.matchAll(/t\("(vision-count-[a-z0-9-]+)"/g)) keys.add(match[1]);
        for (const match of source.matchAll(/button\("[a-z-]+", "(vision-count-[a-z0-9-]+)"/g)) keys.add(match[1]);
    }
    return keys;
}

function fixture() {
    const slots = [];
    for (let row = 0; row < 3; row += 1) {
        for (let col = 0; col < 4; col += 1) {
            slots.push({ x: 0.125 + col * 0.25, y: 0.18 + row * 0.32 });
        }
    }
    const suggestions = slots.slice(0, 11).map((slot) => ({
        region: { x: slot.x - 0.06, y: slot.y - 0.06, width: 0.12, height: 0.12 },
    }));
    suggestions.push(suggestions[4]);
    return { slots, suggestions, missing: slots[11] };
}

const catalogData = catalogs();
const api = load(catalogData.en);
const keys = usedKeys();

// 1. Every user-facing key exists in all ten catalogs, with a long pt-BR label.
assert(keys.size === 53, "module uses 53 catalog keys", keys.size);
for (const locale of LOCALES) {
    const missing = [...keys].filter((key) => !catalogData[locale][key]);
    assert(missing.length === 0, `${locale} catalog covers every key`, missing.join(","));
}
assert(catalogData["pt-BR"]["vision-count-hint"].length > 20, "pt-BR hint is long");
assert(catalogData["pt-BR"]["vision-count-hint"] !== catalogData.en["vision-count-hint"],
    "pt-BR hint is translated");

// 2. Twelve suggestions, eleven distinct cartons, one duplicate, one omission.
const boxes = fixture();
const session = api.createSession({
    sourceId: "delivery-A17",
    expectedQuantity: 12,
    detectionAvailable: true,
    suggestions: boxes.suggestions,
});
let summary = api.counts(session);
assert(session.markers.length === 12, "twelve suggestions seeded", session.markers.length);
assert(summary.suggested === 12 && summary.accepted === 0, "nothing is reviewed yet");
assert(summary.proposed === 12, "proposed total is distinct from accepted");
assert(summary.difference === null, "no difference while suggestions are pending");
assert(summary.reconciled === false, "unreviewed list never claims reconciliation");
assert(summary.suggestedDuplicates.length === 1, "the duplicate suggestion is flagged");

let receipt = api.receipt(session);
assert(receipt.includes("delivery-A17"), "receipt carries the source identifier", receipt);
assert(receipt.includes("Pending review: 12"), "receipt states the pending review", receipt);
assert(!receipt.includes("Reconciled:"), "receipt does not claim a reconciled delivery", receipt);
assert(receipt.includes("No stock or order was changed."), "receipt states no stock change");

// 3. Accepting every suggestion still leaves the duplicate unresolved.
api.acceptPending(session);
summary = api.counts(session);
assert(summary.acceptedMarkers === 12 && summary.accepted === 11, "duplicate inflates raw markers only");
assert(summary.duplicates.length === 1, "duplicate accepted markers are reported");
assert(summary.difference === -1 && summary.reconciled === false, "twelve accepted markers are required");
receipt = api.receipt(session);
assert(receipt.includes("Duplicate accepted markers: 1"), "receipt names the duplicate", receipt);
assert(receipt.includes("Expected but unmarked: 1"), "receipt names the omission", receipt);

// 4. Reject the duplicate, mark the omitted carton: twelve unique accepted.
const duplicateIds = api.counts(session).duplicates[0];
api.reject(session, duplicateIds[1]);
const added = api.addMarker(session, boxes.missing);
summary = api.counts(session);
assert(added && added.origin === "manual" && added.state === "accepted",
    "a manual point is accepted immediately", JSON.stringify(added));
assert(summary.accepted === 12 && summary.acceptedMarkers === 12, "exactly twelve accepted markers");
assert(summary.duplicates.length === 0 && summary.difference === 0, "no duplicates and no difference");
assert(summary.reconciled === true, "the corrected delivery reconciles");
assert(api.unresolved(session).total === 0, "nothing unresolved after the correction");
receipt = api.receipt(session);
assert(receipt.includes("Reconciled: 12 reviewed of 12 expected"), "receipt shows the reviewed quantity");
assert(added.id.startsWith("m:delivery-A17:"), "manual marker id is stable and scoped", added.id);

// 5. Undo and redo one correction.
assert(api.undo(session) === true, "undo applies to the last correction");
summary = api.counts(session);
assert(summary.accepted === 11 && summary.difference === -1, "undo restores the omission");
assert(api.redo(session) === true, "redo reapplies the correction");
summary = api.counts(session);
assert(summary.accepted === 12 && summary.reconciled === true, "redo restores twelve unique markers");

// 6. A duplicate accepted twice never reconciles on its own.
const duplicated = load(catalogData.en).createSession({
    sourceId: "delivery-dup",
    expectedQuantity: 12,
    detectionAvailable: true,
    suggestions: boxes.suggestions,
});
api.acceptPending(duplicated);
summary = api.counts(duplicated);
assert(summary.accepted === 11 && summary.duplicates.length === 1, "duplicate carton counted once");
assert(summary.reconciled === false, "a duplicate blocks reconciliation");

// 7. Manual mode: unavailable detection is never shown as zero suggestions.
const manual = api.createSession({ sourceId: "walk-in", expectedQuantity: 3, detectionAvailable: false });
summary = api.counts(manual);
assert(summary.proposed === null, "proposed total is null without a detector");
assert(summary.suggested === 0 && summary.accepted === 0, "no markers exist yet");
assert(api.summaryText(manual).includes("Manual marking"), "manual mode is announced");
receipt = api.receipt(manual);
assert(receipt.includes("Automatic detection is unavailable"), "receipt says detection is unavailable", receipt);
assert(!receipt.includes("Unreviewed suggestions: 0"), "manual mode never reports zero suggestions", receipt);
const manualMark = api.addMarker(manual, { x: 0.4, y: 0.6 });
assert(manualMark && api.counts(manual).accepted === 1, "manual marking works without a detector");

// 8. Captions never become coordinates.
const caption = api.suggestionsFrom(
    { findings: [{ label: "twelve cartons", text: "12 cartons", confidence: 0.91 }] },
    { sourceId: "caption", detectionAvailable: true },
);
assert(caption.markers.length === 0 && caption.skipped === 1, "caption-only finding is skipped");
const region = api.suggestionsFrom(
    { detections: [{ region: { x: 0.2, y: 0.3, width: 0.2, height: 0.2 } }] },
    { sourceId: "region", detectionAvailable: true },
);
assert(region.markers.length === 1 && Math.abs(region.markers[0].x - 0.3) < 1e-9 &&
    Math.abs(region.markers[0].y - 0.4) < 1e-9, "region centre becomes the point");
const stringRegion = api.suggestionsFrom(
    { detections: [{ region: "top-left" }] },
    { sourceId: "string", detectionAvailable: true },
);
assert(stringRegion.markers.length === 0, "a region string is not a coordinate");

// 9. Zoom, pan and rotation never move the stored marker.
const view = api.createSession({ sourceId: "view", expectedQuantity: 2, detectionAvailable: false });
api.addMarker(view, { x: 0.125, y: 0.2 });
const before = JSON.stringify(view.markers.map((marker) => ({ id: marker.id, x: marker.x, y: marker.y })));
const style = api.styleFor(view.markers[0]);
api.setView(view, { zoom: 2.5, panX: 40, panY: -15, rotation: 90 });
const after = JSON.stringify(view.markers.map((marker) => ({ id: marker.id, x: marker.x, y: marker.y })));
assert(before === after, "zoom/pan/rotation do not move markers");
assert(api.styleFor(view.markers[0]) === style, "marker style is still relative to the photo");
assert(style === "left:12.50%;top:20.00%", "markers use normalized percentages", style);
const panel = api.renderPanel(view);
assert(panel.includes("scale(2.5)") && panel.includes("rotate(90deg)"), "view transform reaches the panel");
api.zoomIn(view);
api.zoomOut(view);
api.panBy(view, 10, 10);
api.resetView(view);
assert(api.styleFor(view.markers[0]) === style, "zoom controls keep the marker anchored");

// 10. Rows and markers share one selection, with non-drag controls.
api.select(session, session.markers[0].id);
const markerRow = api.renderList(session);
const overlay = api.renderOverlay(session);
assert(markerRow.includes('aria-current="true"'), "selected row is announced", markerRow);
assert((markerRow.match(/aria-pressed="true"/g) || []).length === 1, "one selected row");
assert((overlay.match(/aria-pressed="true"/g) || []).length === 1, "one selected marker");
api.select(session, session.markers[1].id);
assert(api.renderOverlay(session).includes(`data-marker-id="${session.markers[0].id}"`), "ids stay stable");
for (const action of ["add", "accept", "reject", "remove", "accept-all", "undo", "redo", "toggle",
    "zoom-in", "zoom-out", "zoom-reset", "pan-left", "pan-right", "pan-up", "pan-down", "copy"]) {
    assert(panel.includes(`data-count-action="${action}"`), `panel exposes ${action}`);
}
assert(panel.includes('aria-live="polite"') && panel.includes("data-count-expected"), "status and expected input exist");
assert(panel.includes('data-count="proposed"') && panel.includes('data-count="accepted"') &&
    panel.includes('data-count="expected"') && panel.includes('data-count="difference"'),
    "proposed, accepted, expected and difference stay distinct");

// 11. Annotation visibility is reversible and never changes the totals.
const acceptedBefore = api.counts(session).accepted;
assert(api.toggleAnnotations(session) === false, "annotations can be hidden");
assert(api.renderOverlay(session).includes(" hidden"), "hidden markers leave the overlay");
assert(api.counts(session).accepted === acceptedBefore, "hiding marks keeps the count");
assert(api.toggleAnnotations(session) === true, "annotations can be shown again");
assert(!api.renderOverlay(session).includes(" hidden"), "shown markers return");

// 12. Manual mark ids stay unique and out-of-range points clamp.
const unique = api.createSession({ sourceId: "ids", detectionAvailable: false });
const one = api.addMarker(unique, { x: 0.5, y: 0.5 }, { id: "manual-1" });
const two = api.addMarker(unique, { x: 0.5, y: 0.5 }, { id: "manual-1" });
assert(one.id !== two.id, "a repeated preferred id is made unique", `${one.id} ${two.id}`);
const clamped = api.addMarker(unique, { x: 1.4, y: -0.3 });
assert(clamped && clamped.x === 1 && clamped.y === 0, "points clamp into the image box");
assert(api.addMarker(unique, { x: "nope", y: 0.2 }) === null, "a non-numeric point is rejected");

// 13. Expected quantity edits update the difference; copy is the only export.
api.setExpected(unique, "3");
assert(api.counts(unique).expected === 3, "expected quantity is editable");
api.setExpected(unique, "not a number");
assert(api.counts(unique).expected === null, "an invalid expected quantity clears");

// 14. Localized receipt and CSS/browser constraints.
const ptApi = load(catalogData["pt-BR"]);
const pt = ptApi.createSession({
    sourceId: "entrega-9",
    expectedQuantity: 12,
    detectionAvailable: true,
    suggestions: boxes.suggestions,
});
assert(ptApi.receipt(pt).includes("Revisão pendente: 12 não revisados"), "pt-BR receipt interpolates", ptApi.receipt(pt));
const css = fs.readFileSync(CSS, "utf8");
assert(css.includes("min-block-size: 44px") && css.includes("inline-size: 44px"), "44px touch targets");
assert(css.includes("@container") && css.includes("min-inline-size: 0"), "narrow panes can reflow");
for (const file of MODULES) {
    const source = fs.readFileSync(file, "utf8");
    assert(!/\bfetch\s*\(/.test(source), `${path.basename(file)} makes no request`);
    assert(!/XMLHttpRequest/.test(source), `${path.basename(file)} has no XHR`);
    assert(!/localStorage/.test(source), `${path.basename(file)} stores no session token`);
}

console.log(`${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
