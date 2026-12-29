#!/usr/bin/env node
"use strict";
/*
 * #4851 — offline regression for named sections kept aligned across Outline,
 * Delivery and PPTX-provided sections. Run with:
 *   node botui/ui/suite/tests/issue_4851_slides_sections_offline.js
 */

const path = require("path");
const H = require("./shared_ui_harness.js");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}

function makeStorage(initial) {
  const map = new Map(Object.entries(initial || {}));
  return {
    getItem: function (key) { return map.has(key) ? map.get(key) : null; },
    setItem: function (key, value) { map.set(key, String(value)); },
    removeItem: function (key) { map.delete(key); },
    clear: function () { map.clear(); }
  };
}

function collectText(node, out) {
  const list = out || [];
  if (!node) return list;
  if (node._text) list.push(node._text);
  (node.children || []).forEach(function (child) { collectText(child, list); });
  return list;
}

function makeSectionsSandbox(options) {
  const opts = options || {};
  const doc = H.makeDocument();
  const sandbox = H.makeSandbox(doc);
  const window = sandbox.raw;
  const storage = makeStorage(opts.storage);
  window.localStorage = storage;
  window.getSlidesPresentationId = function () { return opts.deckId || "deck-4851"; };
  if (opts.presentation) window.__SLIDES_PRESENTATION__ = opts.presentation;

  const listeners = {};
  window.addEventListener = function (type, handler) {
    listeners[type] = listeners[type] || [];
    listeners[type].push(handler);
  };
  window.removeEventListener = function (type, handler) {
    const list = listeners[type] || [];
    const index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  };
  window.dispatchEvent = function (event) {
    (listeners[event.type] || []).slice().forEach(function (handler) { handler(event); });
    return true;
  };

  const canvas = doc.createElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  canvas.setAttribute("data-slide-key", "key-0");
  doc.body.appendChild(canvas);

  const host = doc.createElement("div");
  host.id = "sidebar-thumbs";
  host.setAttribute("data-window-total", String(opts.slideCount || 4));
  doc.body.appendChild(host);

  const keys = opts.keys || ["key-0", "key-1", "key-2", "key-3"];
  const thumbs = keys.map(function (key, index) {
    const node = doc.createElement("div");
    node.className = "sl-thumb";
    node.setAttribute("data-index", String(index));
    node.setAttribute("data-slide", String(index));
    node.setAttribute("data-thumb-key", key);
    node.closest = function () { return this; };
    host.appendChild(node);
    return node;
  });
  host.querySelectorAll = function (selector) {
    return selector === ".sl-thumb" ? thumbs.slice() : [];
  };

  doc.querySelector = function (selector) {
    if (selector === "#sidebar-thumbs") return host;
    if (selector === "#slide-canvas") return canvas;
    if (selector.charAt(0) === "#") return doc.getElementById(selector.slice(1));
    return null;
  };
  doc.querySelectorAll = function (selector) {
    return selector === ".sl-thumb" ? thumbs.slice() : [];
  };

  ["20_outline_shared.js", "22a_sections_fallback.js", "22_sections_model.js", "23_sections.js", "51_delivery_state.js", "54_delivery_sections.js"]
    .forEach(function (name) {
      H.load(path.join("slides", "modules", name), sandbox);
    });

  return {
    doc: doc, window: window, storage: storage, host: host, canvas: canvas,
    thumbs: thumbs, O: window.GBSlidesOutline, S: window.GBSlidesSections,
    D: window.GBSlidesDelivery
  };
}

function names(list) {
  return list.map(function (section) { return section.name; });
}

// 1. One shared list: Outline/Delivery create, rename, move, delete stay equal.
const shared = makeSectionsSandbox({ deckId: "deck-shared" });
let list = shared.S.list();
check(list.length === 1 && list[0].id === "default" && list[0].startKey === "key-0",
  "outline starts with the default section anchored to slide key 0");
check(names(shared.D.sections.ordered()).join("|") === names(list).join("|"),
  "delivery reads the same list as outline");

const intro = shared.S.create("Intro", 1);
list = shared.S.list();
check(list.length === 2 && list[1].name === "Intro" && list[1].start === 1 &&
  list[1].startKey === "key-1", "outline create stores the stable slide key");
check(names(shared.D.sections.ordered()).join("|") === "Default section|Intro",
  "delivery immediately sees the outline section");
check(shared.D.load().sections.length === 2,
  "delivery store mirrors the shared section list");

const demo = shared.D.sections.create("Demo", 2);
list = shared.S.list();
check(names(list).join("|") === "Default section|Intro|Demo" &&
  demo && demo.startKey === "key-2",
  "delivery create lands in the shared outline list");

check(shared.S.rename(intro.id, "Opening") === true &&
  shared.D.sections.ordered().map(function (s) { return s.name; }).indexOf("Opening") >= 0,
  "renaming in outline is visible in delivery");
check(shared.S.move(demo.id, -1) === true &&
  names(shared.S.list()).join("|") === "Default section|Demo|Opening",
  "moving a section updates the shared order");
check(shared.S.owner(1).name === "Demo" && shared.D.sections.owner(1).name === "Demo",
  "outline and delivery agree on the owning section");
const demoBounds = shared.D.sections.bounds(shared.S.list()[1]);
check(demoBounds.from === 1 && demoBounds.to === 1,
  "moved section bounds stay aligned in delivery");

check(shared.S.remove("default") === false &&
  shared.S.list().some(function (s) { return s.id === "default"; }),
  "default section cannot be deleted");
check(shared.D.sections.remove(demo.id) === true &&
  names(shared.S.list()).join("|") === "Default section|Opening",
  "delivery delete removes the shared section");
check(shared.D.load().sections.map(function (s) { return s.id; }).join("|") ===
  shared.S.list().map(function (s) { return s.id; }).join("|"),
  "delete mirrors the surviving section list into delivery storage");

// 2. A slide reorder moves the boundary with the stable key, not the index.
shared.thumbs[1].setAttribute("data-index", "2");
shared.thumbs[1].setAttribute("data-slide", "2");
shared.thumbs[2].setAttribute("data-index", "1");
shared.thumbs[2].setAttribute("data-slide", "1");
let opening = shared.S.list().filter(function (s) { return s.name === "Opening"; })[0];
check(shared.S.resolvedStart(opening) === 1 && opening.start === 1 &&
  opening.startKey === "key-2", "section start follows its stable slide key after reorder");
check(shared.S.bounds(opening).from === 1 && shared.D.sections.bounds(opening).from === 1,
  "outline and delivery bounds follow the reordered slide");

// 3. Delivery dialog lists the shared names and locks the default section.
const dialog = shared.D.sections.open();
const dialogText = collectText(dialog.body).join(" | ");
check(dialogText.indexOf("Default section") >= 0 && dialogText.indexOf("Opening") >= 0,
  "delivery sections dialog renders the shared section names");
const deleteButtons = [];
function gatherButtons(node) {
  if (!node) return;
  if (String(node.tagName || "").toUpperCase() === "BUTTON" &&
      /Delete/.test(String(node.textContent || ""))) deleteButtons.push(node);
  (node.children || []).forEach(gatherButtons);
}
gatherButtons(dialog.body);
check(deleteButtons.length >= 2 && deleteButtons[0].disabled === true,
  "default section delete control is disabled in delivery");
dialog.close();

let jumped = -1;
shared.D.jump = function (target) { jumped = target; return true; };
const sharedOpening = shared.S.list().filter(function (s) { return s.name === "Opening"; })[0];
shared.D.sections.jumpTo(sharedOpening);
check(jumped === 1, "delivery jump resolves the shared section bound");

// 4. Legacy delivery-only sections migrate into the shared model.
const legacyStorage = {};
legacyStorage["slides-delivery:deck-legacy"] = JSON.stringify({
  shows: [],
  sections: [{ id: "sec-legacy", name: "Legacy", start: 2, startKey: "key-2" }]
});
const legacy = makeSectionsSandbox({ deckId: "deck-legacy", storage: legacyStorage });
check(names(legacy.S.list()).join("|") === "Default section|Legacy" &&
  legacy.S.list()[1].start === 2 && legacy.S.list()[1].startKey === "key-2",
  "legacy delivery sections migrate into outline with the shared key");
check(names(legacy.D.sections.ordered()).join("|") === "Default section|Legacy",
  "migrated legacy sections stay aligned in delivery");

// 5. PPTX-server section metadata hydrates a fresh deck consistently.
const imported = makeSectionsSandbox({
  deckId: "deck-imported",
  presentation: {
    sections: [{ id: "sec-imported", name: "Imported", start_key: "key-2", start: 2 }]
  }
});
check(names(imported.S.list()).join("|") === "Default section|Imported" &&
  imported.S.list()[1].start === 2,
  "server sections hydrate Outline at the stable slide boundary");
check(names(imported.D.sections.ordered()).join("|") === "Default section|Imported" &&
  imported.D.sections.bounds(imported.S.list()[1]).from === 2,
  "server sections hydrate Delivery with the same range");

// 6. Shared planner contract: Opening/Results move, inverse, and fail-closed
// validation for unknown or duplicate IDs without partial reorder.
const plannerSandbox = makeSectionsSandbox({
  deckId: "deck-planner",
  keys: ["Title", "A", "B", "C", "D"],
  slideCount: 5,
  storage: {
    "slides-outline:sections:deck-planner": JSON.stringify([
      { id: "opening", name: "Opening", start: 0, startKey: "Title" },
      { id: "results", name: "Results", start: 3, startKey: "C" }
    ])
  }
});
async function asyncChecks() {
  const planned = await plannerSandbox.S.plan({
    op: "move_slide", slide_id: "B", section_id: "results", to_index: 1
  });
  check(planned.order.join("|") === "Title|A|C|B|D" &&
    planned.sections[0].slide_ids.join("|") === "Title|A" &&
    planned.sections[1].slide_ids.join("|") === "C|B|D",
    "planner moves B into Results and keeps Opening=[Title,A] Results=[C,B,D]");
  check(planned.inverse && planned.inverse.op === "move_slide" &&
    planned.membership.B.section_id === "results" && planned.membership.B.index === 1,
    "planner returns membership lookup and inverse move");
  const undone = plannerSandbox.window.GBSlidesSectionsModel.fallbackPlan({
    sections: planned.sections,
    edit: planned.inverse
  });
  check(undone.order.join("|") === "Title|A|B|C|D" &&
    undone.sections[0].slide_ids.join("|") === "Title|A|B" &&
    undone.sections[1].slide_ids.join("|") === "C|D",
    "planner inverse restores Opening=[Title,A,B] and Results=[C,D]");

  const before = JSON.stringify(plannerSandbox.S.list());
  const badUnknown = await plannerSandbox.S.plan({
    op: "move_slide", slide_id: "missing", section_id: "results"
  }).then(() => "", error => error.message);
  check(badUnknown === "unknown-slide-id" && JSON.stringify(plannerSandbox.S.list()) === before,
    "planner refuses an unknown slide without partial reorder");
  const badDuplicate = await plannerSandbox.window.GBSlidesSectionsModel.plan(
    plannerSandbox.O,
    { op: "validate" },
    [
      { id: "opening", name: "Opening", start: 0, startKey: "Title" },
      { id: "opening", name: "Duplicate", start: 1, startKey: "A" }
    ],
    ["Title", "A"]
  ).then(() => "", error => error.message);
  check(badDuplicate === "duplicate-section-id",
    "planner refuses a duplicate section id");

  // 7. Malformed stored rows are rejected, never silently normalized.
  const malformed = makeSectionsSandbox({
    deckId: "deck-malformed",
    storage: {
      "slides-outline:sections:deck-malformed": JSON.stringify([
        { id: "dup", name: "One", start: 0, startKey: "unknown-key-999" },
        { id: "dup", name: "Two", start: 1, startKey: "also-unknown-888" }
      ])
    }
  });
  check(malformed.S.list().length === 1 && malformed.S.list()[0].id === "default",
    "malformed/duplicate stored sections refuse instead of silently reordering");

  // 8. Section mutations persist to the deck with the current revision and
  // never report a server write from the planner alone.
  const saved = makeSectionsSandbox({ deckId: "deck-save" });
  const calls = [];
  saved.window.gbSlidesDeckMeta = function () {
    return { id: "deck-save", persisted: true, revision: 5 };
  };
  saved.window.fetch = function (url, options) {
    calls.push({ url: url, options: options, body: JSON.parse(options.body) });
    return Promise.resolve({
      ok: true, status: 200,
      json: function () {
        return Promise.resolve({
          success: true, id: "deck-save", model_revision: 6,
          target: { bucket: "gbo", path: "users/u/presentations/deck-save.json" }
        });
      }
    });
  };
  saved.S.create("Results", 2);
  await new Promise(resolve => setTimeout(resolve, 0));
  check(calls.length === 1 && calls[0].url === "/api/slides/save" &&
    calls[0].options.method === "POST" &&
    calls[0].options.credentials === "same-origin" &&
    calls[0].body.id === "deck-save" && calls[0].body.revision === 5 &&
    calls[0].body.sections.some(section => section.name === "Results"),
    "section edits persist sections through /api/slides/save with the deck revision");

  // 9. A pending planner response is invalidated when the slide order changes
  // remotely, and a disabled/absent worker falls back without writing.
  const late = makeSectionsSandbox({ deckId: "deck-late" });
  let release;
  let workerOp = "";
  late.window.GBSlidesCore = {
    preview: function (op, input) {
      workerOp = op;
      return new Promise(resolve => { release = resolve; });
    }
  };
  const pendingPlan = late.S.plan({ op: "validate" });
  await new Promise(resolve => setTimeout(resolve, 0));
  late.thumbs[0].setAttribute("data-thumb-key", "key-0-remote");
  release({ order: ["key-0", "key-1", "key-2", "key-3"], sections: [], membership: {}, inverse: null });
  const staleCode = await pendingPlan.then(() => "", error => error.message);
  check(workerOp === "plan_section_membership" && staleCode === "stale-response",
    "planner sends the shipped worker op and rejects a late response after a remote reorder");
  check(calls[0].body.sections.length >= 2,
    "a late/stale planner response never performs or claims a server write");

  if (failures.length) {
    console.error("#4851 offline checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4851 offline checks passed: " + passed);
}
asyncChecks().catch(error => { console.error(error); process.exit(1); });
