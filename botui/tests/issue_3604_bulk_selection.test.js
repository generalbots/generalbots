"use strict";

/*
 * #3604 — one explicit affected set across filters and pages.
 *
 * These checks drive the shipped `bulk-selection.js` offline: the scope label
 * and count, Select this page / Clear selection, off-page rows, filter
 * invalidation, deletion preview, and a three-chunk operation with a denied
 * row, a failed chunk and a retry that only resubmits unresolved rows.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.join(__dirname, "..", "..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/bulk-selection.js");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

function row(id) {
  return '<tr data-id="' + id + '"><td><input type="checkbox" class="opp-select" data-id="' + id + '"></td>' +
    "<td>Record " + id + "</td></tr>";
}

const document = createDocument();
document.readyState = "loading";
document.body.innerHTML =
  '<table><tbody id="rows">' + row("1") + row("2") + row("3") + "</tbody></table>" +
  '<div id="bulkbar">' +
  '  <span id="bulk-count"></span>' +
  '  <input type="checkbox" id="bulk-all">' +
  '  <button data-bulk-select-page>Select this page</button>' +
  '  <button data-bulk-clear>Clear selection</button>' +
  '  <button data-bulk-retry hidden disabled>Retry</button>' +
  "</div>";

const notices = [];
const sandbox = {
  window: null,
  document,
  console,
  String,
  Object,
  Array,
  Math,
  Date,
  JSON,
  RegExp,
  Promise,
  Set,
  Number,
};
sandbox.window = sandbox;
sandbox.gbT = (key, fallback, params) => {
  let text = fallback || key;
  if (params) {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
      text = text.split("{$" + name + "}").join(String(params[name]));
    });
  }
  return text;
};
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: "bulk-selection.js" });

check(!!sandbox.GBBulkSelection && typeof sandbox.GBBulkSelection.create === "function",
  "module exposes GBBulkSelection.create");

(async function main() {

const selection = sandbox.GBBulkSelection.create({
  body: "rows",
  bar: "bulkbar",
  count: "bulk-count",
  selectAll: "bulk-all",
  checkbox: "input.opp-select",
  row: "tr",
  chunkSize: 3,
  notice: (text) => notices.push(text),
});

const count = () => document.getElementById("bulk-count").textContent;
const retry = () => document.querySelector("[data-bulk-retry]");

check(count() === "No rows selected", "empty selection says so explicitly");
check(selection.count() === 0, "nothing is selected initially");

selection.selectPage();
check(selection.count() === 3, "Select this page selects the visible page");
check(selection.ids().join(",") === "1,2,3", "selected ids are the rendered page ids");
check(count() === "3 selected on this page", "scope and count are labelled before acting");
check(notices.indexOf("Selected 3 rows on this page") !== -1, "page selection is announced once");
check(document.getElementById("bulk-all").checked === true, "the page checkbox reflects a full page");

const first = document.querySelector('input[data-id="1"]');
first.checked = false;
first.dispatchEvent({ type: "change", target: first, preventDefault() {}, stopPropagation() {} });
check(selection.count() === 2, "unchecking one row removes only that row");
check(count() === "2 selected on this page", "count follows a row toggle");
check(document.getElementById("bulk-all").indeterminate === true, "a partial page shows the mixed state");

// Page two replaces the body: the old selection is remembered but marked
// as outside the current page instead of being silently expanded.
document.getElementById("rows").innerHTML = row("4") + row("5");
selection.sync();
check(selection.pageIds().join(",") === "4,5", "the rendered page ids are re-read after a swap");
check(selection.count() === 2, "rows from the previous page stay selected");
check(count() === "2 selected, 2 outside this page", "off-page rows are counted out loud");

const preview = selection.previewDelete();
check(/Delete 2 selected records/.test(preview), "delete preview states the count");
check(/2 are outside the current page/.test(preview), "delete preview states the off-page part");
check(/cannot be undone/.test(preview), "delete preview states the irreversible consequence");

selection.filtersChanged();
check(selection.count() === 0, "a filter change clears the selection");
check(count() === "No rows selected", "cleared selection is labelled again");
check(notices.indexOf("Filters changed. Selection cleared — review the new rows before acting.") !== -1,
  "filter invalidation asks for a fresh review");
check(retry().hidden === true, "clearing also clears a failed-row retry");

// A three-page operation with a partial final page, a denied row and a
// failed network chunk.
document.getElementById("rows").innerHTML = row("1") + row("2") + row("3");
selection.sync();
selection.selectPage();
document.getElementById("rows").innerHTML = row("4") + row("5") + row("6");
selection.sync();
selection.selectPage();
document.getElementById("rows").innerHTML = row("7");
selection.sync();
selection.selectPage();
check(selection.count() === 7, "three pages, including a partial last page, are selected");
const submitted = [];
const result = await (async function run() {
  return selection.runBatched(selection.ids(), async (chunk) => {
    submitted.push(chunk.slice());
    if (chunk[0] === "4") return { updated: 2, failed: ["5"] };
    if (chunk[0] === "7") throw new Error("network");
    return { updated: 2, skipped: ["3"] };
  }, 3);
})();

check(submitted.length === 3, "the operation is chunked into three submissions, got " + submitted.length);
check(submitted[2].length === 1, "the final page is partial");
check(result.succeeded === 4, "succeeded total counts updates, got " + result.succeeded);
check(result.skipped === 1, "skipped total counts the denied row, got " + result.skipped);
check(result.failed === 2, "failed total counts the failed chunk, got " + result.failed);
check(selection.summary(result) === "Succeeded 4, skipped 1, failed 2.", "the result summary is one sentence");
check(retry().hidden === false && retry().textContent === "Retry 2 failed", "only failed rows offer a retry");
check(selection.ids().join(",") === "3,5,7", "successful rows leave the selection; denied and failed stay");
check(retry().disabled === false, "retry is enabled while unresolved rows exist");

const retryResult = await selection.retry();
check(submitted.length === 4 && submitted[3].join(",") === "5,7",
  "retry resubmits only unresolved eligible rows, got " + JSON.stringify(submitted));
check(retryResult.succeeded === 2, "retry reports its own success total");
check(selection.ids().join(",") === "3", "retried rows leave the selection; the denied row stays out of the retry");
check(retry().hidden === true, "retry disappears once nothing is unresolved");

console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
})();
