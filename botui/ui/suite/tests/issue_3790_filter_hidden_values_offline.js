#!/usr/bin/env node
"use strict";

/*
 * #3790 — the column filter menu rendered only 200 of 1,000 values but kept a
 * selection entry for all of them. Clearing the 200 visible checkboxes then
 * submitted the 800 hidden values without telling the user.
 *
 * This offline Node/VM regression drives the shipped filter modules with a
 * 1,000-value column and proves:
 *   1. opening without a filter shows an explicit "All 1,000 values selected";
 *   2. a page holds 200 rows, Next/Previous reach SKU-1000, and Apply sends all
 *      1,000 values explicitly (never an implicit empty list);
 *   3. clearing the 200 visible boxes leaves 800 explicit selections, shows
 *      "800 of 1,000 selected" and submits exactly those 800 values;
 *   4. reopening keeps the selection, searching reaches a hidden value and
 *      unchecking it excludes it from the next payload;
 *   5. Select none shows 0 of 1,000 and disables Apply (the server has no
 *      match-none filter); Select visible selects only the current page;
 *   6. a failed save keeps the menu and the selection, and retry submits;
 *   7. Clear removes the filter and reopening shows the explicit all-values
 *      state again.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3790_filter_hidden_values_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const FILTER_REL = "botui/ui/suite/sheet/js/modules-sheet-advanced/17_filter.js";
const MENU_REL = "botui/ui/suite/sheet/js/modules-sheet-advanced/17a_filter_menu.js";
const TOTAL = 1000;
const PAGE = 200;

let passed = 0;
const failures = [];

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + label);
    return;
  }
  failures.push(label + (detail ? " — " + detail : ""));
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

function valueAt(index) {
  return "SKU-" + String(index).padStart(4, "0");
}

function settle(rounds) {
  let promise = Promise.resolve();
  for (let i = 0; i < (rounds || 30); i += 1) promise = promise.then(function () {});
  return promise;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

async function run(env) {
  const doc = env.doc;
  const anchor = doc.createElement("button");
  doc.body.appendChild(anchor);
  env.flushTimers();

  function open(values) {
    env.setFilter(values || null);
    env.sandbox.window.SheetFilter.openMenu(0, anchor);
    const menu = doc.querySelector(".ss-filter-menu");
    assert.ok(menu, "the filter menu must open");
    return menu;
  }

  function count(menu) {
    return menu.querySelector("[data-filter-count]");
  }

  function checkedBoxes(menu) {
    return menu.querySelectorAll("input").filter(function (node) { return node.type === "checkbox"; });
  }

  function checkbox(menu, value) {
    const boxes = checkedBoxes(menu);
    for (let i = 0; i < boxes.length; i += 1) {
      if (boxes[i].getAttribute("data-filter-value") === value) return boxes[i];
    }
    return null;
  }

  function change(box, checked) {
    box.checked = checked;
    box.dispatchEvent({ type: "change", target: box, preventDefault() {}, stopPropagation() {} });
  }

  function search(menu, query) {
    const input = menu.querySelector("[data-filter-search]");
    input.value = query;
    input.dispatchEvent({ type: "input", target: input, preventDefault() {}, stopPropagation() {} });
  }

  function action(menu, name) {
    return menu.querySelector('[data-filter-action="' + name + '"]');
  }

  function checkCount(menu, selected, label) {
    const el = count(menu);
    check(el.getAttribute("data-selected") === String(selected), label + ": data-selected=" + selected);
    check(el.getAttribute("data-total") === String(TOTAL), label + ": data-total=" + TOTAL);
  }

  // 1-2. No filter: the all-values state is explicit, pageable and applied.
  let menu = open(null);
  checkCount(menu, TOTAL, "default all values");
  check(/All (1,000|1000) values selected/.test(count(menu).textContent), "default count names all values", count(menu).textContent);
  let boxes = checkedBoxes(menu);
  check(boxes.length === PAGE, "page renders at most 200 values", String(boxes.length));
  check(/Page 1 of 5/.test(menu.querySelector("[data-filter-page]").textContent), "page 1 of 5 shown");
  check(action(menu, "previous").disabled === true, "Previous disabled on first page");
  check(action(menu, "next").disabled === false, "Next enabled on first page");

  for (let i = 0; i < 4; i += 1) action(menu, "next").click();
  check(/Page 5 of 5/.test(menu.querySelector("[data-filter-page]").textContent), "Next reaches page 5");
  boxes = checkedBoxes(menu);
  check(boxes.length === PAGE, "last page renders 200 values");
  check(boxes[boxes.length - 1].getAttribute("data-filter-value") === valueAt(TOTAL), "SKU-1000 is reachable", boxes[boxes.length - 1].getAttribute("data-filter-value"));
  check(action(menu, "next").disabled === true, "Next disabled on last page");
  action(menu, "previous").click();
  check(/Page 4 of 5/.test(menu.querySelector("[data-filter-page]").textContent), "Previous returns to page 4");

  env.clearRequests();
  action(menu, "apply").click();
  await settle();
  let request = env.lastRequest();
  check(request.method === "POST" && request.url === "/api/sheet/filter", "Apply posts the filter endpoint");
  check(request.body.filter_type === "list", "Apply sends an explicit list filter");
  check(request.body.values.length === TOTAL, "Apply sends all 1,000 values explicitly", String(request.body.values.length));
  check(request.body.values[0] === valueAt(1), "all-values payload starts at SKU-0001");
  check(request.body.values[TOTAL - 1] === valueAt(TOTAL), "all-values payload ends at SKU-1000");
  check(doc.querySelector(".ss-filter-menu") === null, "successful Apply closes the menu");

  // 3. The regression: clear the 200 visible boxes, keep the 800 hidden ones
  //    visible in the count and in the payload — never silently.
  menu = open(null);
  checkedBoxes(menu).forEach(function (box) { change(box, false); });
  checkCount(menu, TOTAL - PAGE, "clear 200 visible leaves 800 explicit selections");
  check(/800 of (1,000|1000) selected/.test(count(menu).textContent), "count names 800 of 1,000", count(menu).textContent);
  check(action(menu, "apply").disabled === false, "Apply stays enabled with 800 selections");
  env.clearRequests();
  action(menu, "apply").click();
  await settle();
  request = env.lastRequest();
  check(request.body.values.length === TOTAL - PAGE, "payload contains exactly the 800 explicit values", String(request.body.values.length));
  check(request.body.values[0] === valueAt(PAGE + 1), "payload starts at SKU-0201", request.body.values[0]);
  check(request.body.values[TOTAL - PAGE - 1] === valueAt(TOTAL), "payload ends at SKU-1000");

  // 4. Reopen keeps the user's selection; a hidden value is searchable and
  //    can be excluded from the next payload.
  menu = open(request.body.values);
  checkCount(menu, TOTAL - PAGE, "reopening keeps the 800 selections");
  search(menu, valueAt(PAGE + 1));
  check(checkbox(menu, valueAt(PAGE + 1)) && checkbox(menu, valueAt(PAGE + 1)).checked, "reopened selection keeps SKU-0201 checked");
  search(menu, valueAt(900));
  boxes = checkedBoxes(menu);
  check(boxes.length === 1, "search narrows the list to one value", String(boxes.length));
  check(boxes[0].getAttribute("data-filter-value") === valueAt(900), "search reaches a value beyond the first page");
  check(boxes[0].checked === true, "the hidden value reopens as selected");
  change(boxes[0], false);
  checkCount(menu, TOTAL - PAGE - 1, "excluding the hidden value lowers the count");
  env.clearRequests();
  action(menu, "apply").click();
  await settle();
  request = env.lastRequest();
  check(request.body.values.length === TOTAL - PAGE - 1, "excluded value leaves the payload", String(request.body.values.length));
  check(request.body.values.indexOf(valueAt(900)) === -1, "excluded value is absent from the payload");

  // 5. Select none is explicit and unappliable; Select visible is page-scoped.
  menu = open(null);
  action(menu, "select-none").click();
  checkCount(menu, 0, "Select none selects zero");
  check(/0 of (1,000|1000) selected/.test(count(menu).textContent), "count names 0 of 1,000", count(menu).textContent);
  check(action(menu, "apply").disabled === true, "Apply is disabled when nothing is selected");
  check(/at least one value/.test(menu.querySelector("[data-filter-status]").textContent), "empty selection explains why Apply is disabled");
  env.clearRequests();
  action(menu, "apply").click();
  await settle();
  check(env.requests.length === 0, "disabled Apply sends no match-none request", String(env.requests.length));

  action(menu, "select-visible").click();
  checkCount(menu, PAGE, "Select visible selects the current page only");
  check(checkedBoxes(menu).every(function (box) { return box.checked === true; }), "Select visible checks every rendered row");

  search(menu, valueAt(TOTAL));
  action(menu, "select-visible").click();
  checkCount(menu, 1, "Select visible on a search result selects one value");
  env.clearRequests();
  action(menu, "apply").click();
  await settle();
  request = env.lastRequest();
  check(request.body.values.length === 1 && request.body.values[0] === valueAt(TOTAL), "Selecting only SKU-1000 submits exactly that value");

  // 6. Failed save keeps the menu and the selection; retry works.
  menu = open(null);
  env.setFailNext(true);
  env.clearRequests();
  action(menu, "apply").click();
  await settle();
  check(doc.querySelector(".ss-filter-menu") !== null, "failed save keeps the menu open");
  checkCount(doc.querySelector(".ss-filter-menu"), TOTAL, "failed save keeps the selection");
  check(/Could not save/.test(doc.querySelector("[data-filter-status]").textContent), "failed save announces the failure");
  check(doc.querySelector('[data-filter-action="apply"]').disabled === false, "failed save re-enables Apply");
  env.setFailNext(false);
  action(doc.querySelector(".ss-filter-menu"), "apply").click();
  await settle();
  check(doc.querySelector(".ss-filter-menu") === null, "retry after a failed save succeeds");
  check(env.requests.length === 2, "retry sends a second request", String(env.requests.length));

  // 7. Clear removes the filter; reopening shows the explicit all-values state.
  menu = open([valueAt(1), valueAt(2)]);
  checkCount(menu, 2, "existing filter shows its two values");
  env.clearRequests();
  action(menu, "clear").click();
  await settle();
  request = env.lastRequest();
  check(request.url === "/api/sheet/filter/clear" && request.body.col === 0, "Clear calls the filter-clear endpoint");
  check(doc.querySelector(".ss-filter-menu") === null, "Clear closes the menu");
  menu = open(null);
  checkCount(menu, TOTAL, "clearing the filter reopens with all values explicit");
  check(/All (1,000|1000) values selected/.test(count(menu).textContent), "all-values count is visible after Clear", count(menu).textContent);

  // Outside clicks still close the menu (the click listener delegates to the
  // menu module instead of a stale local reference).
  anchor.dispatchEvent({ type: "pointerdown", target: anchor, preventDefault() {}, stopPropagation() {} });
  check(doc.querySelector(".ss-filter-menu") === null, "outside pointerdown closes the menu");
  menu = open(null);
  action(menu, "apply").dispatchEvent({ type: "pointerdown", target: action(menu, "apply"), preventDefault() {}, stopPropagation() {} });
  check(doc.querySelector(".ss-filter-menu") !== null, "pointerdown inside the menu keeps it open");
}

function makeEnv() {
  const doc = createDocument();
  const cells = new Map();
  for (let row = 1; row <= TOTAL; row += 1) cells.set(row + ",0", { value: valueAt(row) });
  const grid = {
    cells: cells,
    totalRows: TOTAL + 1,
    totalCols: 1,
    colName: function () { return "Product"; },
    visibleRowRange: function () { return { start: 0, end: TOTAL + 1 }; },
    bodyInner: doc.createElement("div"),
    headerRow: doc.createElement("div"),
    render: function () {},
  };
  const requests = [];
  const timers = [];
  let failNext = false;
  const sandbox = {
    console: console,
    document: doc,
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function () {},
    sessionStorage: {
      getItem: function (key) { return key === "sheet_active_index" ? "0" : null; },
      setItem: function () {},
    },
    fetch: function (url, options) {
      requests.push({
        method: options && options.method ? options.method : "GET",
        url: url,
        body: options && options.body ? JSON.parse(options.body) : null,
      });
      const ok = !failNext;
      return Promise.resolve({
        json: function () { return Promise.resolve(ok ? { success: true } : { error: "denied" }); },
      });
    },
    window: null,
  };
  sandbox.window = sandbox;
  sandbox.window.SheetCore = {
    getGrid: function () { return grid; },
    api: function () { return null; },
    currentSheetId: function () { return "sheet-3790"; },
    wsIndex: function () { return 0; },
    filterColumns: function () { return new Set([0]); },
    colX: function () { return 48; },
    colWidth: function () { return 96; },
    refreshFrozen: function () {},
    rehydrateGrid: function () {},
  };
  sandbox.window.__LOADED_SHEET = { id: "sheet-3790", worksheets: [{ name: "Sheet1", filters: {}, data: {} }] };
  sandbox.window.innerWidth = 1280;
  sandbox.window.innerHeight = 900;

  vm.runInNewContext(read(FILTER_REL), sandbox, { filename: FILTER_REL });
  vm.runInNewContext(read(MENU_REL), sandbox, { filename: MENU_REL });

  assert.ok(sandbox.window.SheetFilter && typeof sandbox.window.SheetFilter.openMenu === "function", "SheetFilter.openMenu must be exported");
  assert.ok(sandbox.window.SheetFilterMenu && typeof sandbox.window.SheetFilterMenu.open === "function", "SheetFilterMenu.open must be exported");

  return {
    doc: doc,
    sandbox: sandbox,
    requests: requests,
    setFailNext: function (value) { failNext = !!value; },
    clearRequests: function () { requests.length = 0; },
    lastRequest: function () { return requests[requests.length - 1]; },
    setFilter: function (values) {
      sandbox.window.__LOADED_SHEET.worksheets[0].filters = values === null ? {} : { 0: { filter_type: "list", values: values } };
    },
    flushTimers: function () {
      while (timers.length) {
        const fn = timers.shift();
        fn();
      }
    },
  };
}

(async function main() {
  try {
    await run(makeEnv());
  } catch (error) {
    failures.push("uncaught: " + (error && error.message ? error.message : String(error)));
    console.error(error && error.stack ? error.stack : error);
  }
  console.log("\n" + passed + " passed, " + failures.length + " failed");
  if (failures.length) {
    failures.forEach(function (failure) { console.error("  - " + failure); });
    process.exit(1);
  }
})();
