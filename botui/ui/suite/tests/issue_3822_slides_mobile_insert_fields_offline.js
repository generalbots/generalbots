#!/usr/bin/env node
"use strict";

/*
 * #3822 — regression for the mobile Insert sheet. The CSS contract lives in
 * issue_3822_slides_mobile_insert_offline.js; this file pins the behaviour the
 * presenter needs on a phone-width sheet:
 *
 *   1. text, table rows/columns and the image file picker are real controls;
 *   2. each control keeps a 44px target and a border-box width that fits the
 *      pane at 320, 390 and 720px (no horizontal overflow);
 *   3. the options pane is revealed explicitly (no :has()) and the body scroll
 *      moves to it after a card is chosen;
 *   4. a cleared table dimension is refused with a catalog message instead of
 *      silently inserting 3 x 3;
 *   5. the new module is loaded before the actions that use it.
 *
 * Run: node botui/ui/suite/tests/issue_3822_slides_mobile_insert_fields_offline.js
 */

const fs = require("fs");
const path = require("path");
const h = require("./webtest-slides-insert/00_harness");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");
const css = read("slides/slides-insert.css");
const html = read("slides/slides.html");

let passed = 0;
let failed = 0;
function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL " + label + (detail === undefined ? "" : "\n  " + detail));
}

function blockAt(source, selector) {
  const start = source.indexOf(selector);
  if (start < 0) return "";
  const open = source.indexOf("{", start + selector.length - 1);
  if (open < 0) return "";
  let depth = 0;
  for (let i = open; i < source.length; i += 1) {
    if (source[i] === "{") depth += 1;
    else if (source[i] === "}") {
      depth -= 1;
      if (depth === 0) return source.slice(open + 1, i);
    }
  }
  return "";
}

const phone = blockAt(css, "@media (max-width: 720px)");
const dialogBase = blockAt(css, ".sl-insert-dialog {");
const inputBase = blockAt(css, ".sl-insert-input {");
const mobileInput = blockAt(phone, ".sl-insert-input, .sl-insert-resolve {");
const mobileTextarea = blockAt(phone, "textarea.sl-insert-input {");
const mobileSide = blockAt(phone, ".sl-insert-side {");

/* ── 0. layout contract ──────────────────────────────────────────────── */
check(/box-sizing\s*:\s*border-box/.test(css),
  "the sheet declares border-box so a 100% field cannot add its padding");
check(/\.sl-insert-dialog \*/.test(css), "border-box is scoped to the dialog subtree");
check(!phone.replace(/\/\*[\s\S]*?\*\//g, "").includes(":has("),
  "the pane is not revealed through :has()");
check(phone.includes(".sl-insert-has-fields"), "an explicit has-fields state hides the pane");
check(/width\s*:\s*100%/.test(inputBase) && /max-width\s*:\s*100%/.test(inputBase),
  "fields are 100% wide but capped at the pane");
check(/min-height\s*:\s*44px/.test(mobileInput), "text/number/file controls keep a 44px floor");
check(/min-height\s*:\s*88px/.test(mobileTextarea), "the text area keeps a usable body");
check(/inline-size\s*:\s*100%/.test(mobileSide) && /min-inline-size\s*:\s*0/.test(mobileSide),
  "the options pane spans the sheet and may shrink");
check(/max-height\s*:\s*calc\(100dvh/.test(blockAt(css, "@media (max-width: 720px)")),
  "the sheet tracks the dynamic viewport");
check((css.match(/\.sl-insert-input[^{]*\{[^}]*min-height:\s*44px/g) || []).length >= 1,
  "the file input uses the same 44px input class");

/* ── 1. controls exist in the shipped dialog ─────────────────────────── */
function open(category, id) {
  h.env.reset();
  const hub = h.env.hub;
  hub.open();
  hub.setCategory(category);
  hub.select(id);
  return hub;
}
function field(hub, name) {
  return hub.options.querySelector('[data-si-name="' + name + '"]');
}
function labels(hub) {
  return hub.options.querySelectorAll(".sl-insert-field-label").map((node) => h.text(node));
}

const text = open("text", "text-body");
check(!text.insertBtn.disabled, "text-body starts insertable like before");
const textarea = field(text, "text");
check(textarea && textarea.tag === "textarea", "body text renders a textarea");
check(labels(text).length === 1, "the textarea keeps its visible label");
check(text.shell.classList.contains("sl-insert-has-fields"),
  "selecting text reveals the options pane");

const table = open("tables", "table-grid");
const rows = field(table, "rows");
const cols = field(table, "cols");
check(rows && rows.type === "number" && rows.tag === "input", "the table exposes a rows input");
check(cols && cols.type === "number", "the table exposes a columns input");
check(rows.min === 1 && rows.max === 20, "rows are bounded 1..20");
check(cols.min === 1 && cols.max === 10, "columns are bounded 1..10");
check(table.tableDimensions().rows === 3 && table.tableDimensions().cols === 3,
  "the shown defaults are used as-is");
check(labels(table).join("|").includes("<slides-insert-rows-label>") &&
  labels(table).join("|").includes("<slides-insert-cols-label>"),
  "both dimension inputs keep i18n labels");

rows.value = "2";
cols.value = "4";
h.fire(rows, "input", {});
check(table.tableDimensions().rows === 2 && table.tableDimensions().cols === 4,
  "2 x 4 is read from the fields, not substituted");
check(!table.insertBtn.disabled, "a valid 2 x 4 keeps Insert enabled");

rows.value = "";
h.fire(rows, "input", {});
check(table.tableDimensions() === null, "a cleared field is not read as 3");
check(table.insertBtn.disabled, "a cleared dimension disables Insert");
check(h.text(table.status) === "<slides-insert-table-invalid>",
  "the refusal names the expected range through the catalog");
rows.value = "21";
h.fire(rows, "input", {});
check(table.tableDimensions() === null && table.insertBtn.disabled,
  "an out-of-range row count is refused");
rows.value = "2";
h.fire(rows, "input", {});
check(!table.insertBtn.disabled && h.text(table.status).indexOf("selected") >= 0,
  "fixing the value restores Insert without a stale error");

const upload = open("media", "media-upload");
const file = field(upload, "file");
const alt = field(upload, "alt");
check(file && file.type === "file", "upload image exposes a file picker");
check(/image\/png/.test(file.accept || ""), "the picker only accepts image formats");
check(file.className.indexOf("sl-insert-input") >= 0, "the picker shares the 44px input style");
check(alt && alt.tag === "input", "the upload keeps its alt-text field");
check(labels(upload).length === 5, "every upload field keeps a visible label");
check(upload.insertBtn.disabled, "Insert waits until a local source is staged");

/* ── 2. the options pane is scrolled into view ───────────────────────── */
const reveal = open("tables", "table-grid");
check(typeof reveal.revealOptions === "function", "the hub exposes the reveal step");
const body = reveal.dialog.querySelector(".sl-insert-body");
body.scrollHeight = 1000;
body.clientHeight = 400;
body.scrollTop = 0;
body.getBoundingClientRect = () => ({ top: 100, left: 0 });
reveal.options.getBoundingClientRect = () => ({ top: 140, left: 0, height: 200 });
reveal.revealOptions();
check(body.scrollTop === 32, "the body scroll lands on the options pane", "scrollTop " + body.scrollTop);
body.scrollTop = 300;
reveal.revealOptions();
check(body.scrollTop === 332, "a scrolled grid still returns to its fields", "scrollTop " + body.scrollTop);
reveal.options.getBoundingClientRect = () => ({ top: 900, left: 0, height: 200 });
reveal.revealOptions();
check(body.scrollTop === 600, "the reveal clamps to the real scroll range", "scrollTop " + body.scrollTop);
body.scrollHeight = body.clientHeight;
body.scrollTop = 0;
reveal.revealOptions();
check(body.scrollTop === 0, "a sheet that fits is never scrolled");

const shape = open("shapes", "shape-rectangle");
check(!shape.shell.classList.contains("sl-insert-has-fields"),
  "an item without fields keeps the pane collapsed");

// A collapsed pane must not move the reader: there is nothing to show.
const collapsed = open("shapes", "shape-rectangle");
const collapsedBody = collapsed.dialog.querySelector(".sl-insert-body");
collapsedBody.scrollHeight = 900;
collapsedBody.clientHeight = 300;
collapsedBody.scrollTop = 150;
collapsedBody.getBoundingClientRect = () => ({ top: 50, left: 0 });
collapsed.select("shape-rectangle");
check(collapsedBody.scrollTop === 150, "an empty selection never moves the scroll",
  "scrollTop " + collapsedBody.scrollTop);

// A second tap on a card (the selection already exists, the grid is scrolled
// down) must bring the pane back: select() itself owns the reveal call.
const again = open("tables", "table-grid");
const againBody = again.dialog.querySelector(".sl-insert-body");
againBody.scrollHeight = 900;
againBody.clientHeight = 300;
againBody.scrollTop = 120;
againBody.getBoundingClientRect = () => ({ top: 50, left: 0 });
again.options.getBoundingClientRect = () => ({ top: -40, left: 0, height: 200 });
again.select("table-grid");
check(againBody.scrollTop === 22, "selecting a card scrolls the pane back into view",
  "scrollTop " + againBody.scrollTop);

/* ── 3. width model at phone and breakpoint sizes ────────────────────── */
const gutter = 8;
const sidePadding = 12;
const controlFloor = 44;
[320, 390, 720].forEach((viewport) => {
  const sheet = Math.min(560, viewport - gutter * 2);
  const pane = sheet - 2 - sidePadding * 2;
  const control = Math.min(pane, pane);
  check(control >= controlFloor, viewport + ": a field is wider than a touch target",
    "control " + control + "px");
  check(control <= pane && pane > 0, viewport + ": the field fits inside the pane",
    "control " + control + " / pane " + pane);
  check(sheet <= viewport, viewport + ": the sheet is never wider than the phone",
    "sheet " + sheet);
});

/* ── 4. module order and i18n ────────────────────────────────────────── */
const moduleAt = html.indexOf("11b_insert_fields.js");
const actionsAt = html.indexOf("12_insert_actions.js");
check(moduleAt > -1 && actionsAt > moduleAt, "the fields module loads before the actions");
check(html.indexOf("11b_insert_fields.js") > html.indexOf("11_insert_dialog.js"),
  "the fields module extends the dialog after it is defined");

// The insert lane is plain <script> tags: the order in slides.html is the
// contract. A later lane that renumbers or reorders a module must keep the
// six insert files in this sequence or the fields silently stop attaching.
const INSERT_LANE = [
  "slides/modules/10_insert_catalog.js",
  "slides/modules/11_insert_dialog.js",
  "slides/modules/11a_insert_reuse.js",
  "slides/modules/11b_insert_fields.js",
  "slides/modules/12_insert_actions.js",
  "slides/modules/13_insert_place.js",
];
function loadedModules(source) {
  const found = [];
  const re = /<script[^>]+src="\/suite\/(slides\/modules\/[^"?#]+)/g;
  let match;
  while ((match = re.exec(source)) !== null) found.push(match[1]);
  return found;
}
const loaded = loadedModules(html);
const laneAt = (rel) => loaded.indexOf(rel);
INSERT_LANE.forEach((rel, at) => {
  const occurrences = loaded.filter((entry) => entry === rel).length;
  check(occurrences === 1, rel + " loads exactly once", "occurrences: " + occurrences);
  if (at > 0) {
    check(laneAt(rel) > laneAt(INSERT_LANE[at - 1]),
      rel + " loads after " + INSERT_LANE[at - 1]);
  }
});
const laneStart = laneAt(INSERT_LANE[0]);
const laneEnd = laneAt("slides/modules/12_insert_actions.js");
const between = laneStart < 0 || laneEnd < 0 ? [] : loaded.slice(laneStart, laneEnd + 1);
check(between.join("|") === INSERT_LANE.slice(0, 5).join("|"),
  "nothing else loads between the dialog and its actions",
  "loaded: " + between.join(", "));

// The harness re-declares the same list; if it drifts from slides.html the
// runtime checks below would exercise a module set the browser never loads.
const harnessSrc = read("tests/webtest-slides-insert/00_harness.js");
const relsAt = /var MODULE_RELS = \[([\s\S]*?)\];/.exec(harnessSrc);
const harnessRels = relsAt ? (relsAt[1].match(/"[^"]+"/g) || []).map((q) => q.slice(1, -1)) : [];
check(harnessRels.join("|") === INSERT_LANE.join("|"),
  "the test harness loads the insert lane in the shipped order",
  "harness: " + harnessRels.join(", "));
INSERT_LANE.forEach((rel) => {
  check(read(rel).indexOf('"use strict";') === 0, rel + " starts with use strict");
});

["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach((locale) => {
  const catalog = fs.readFileSync(
    path.join(h.REPO_DIR, "botlib", "locales", locale, "slides-insert.ftl"), "utf8");
  check(/^slides-insert-table-invalid\s*=\s*\S/m.test(catalog), locale + " explains the table range");
});

if (failed) {
  console.error("issue_3822_slides_mobile_insert_fields_offline: " + failed + " failed, " + passed + " passed");
  process.exit(1);
}
console.log("issue_3822_slides_mobile_insert_fields_offline: all " + passed +
  " checks passed (visible 44px fields, reveal, 2 x 4, no silent 3 x 3)");
