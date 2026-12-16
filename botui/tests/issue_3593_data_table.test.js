"use strict";

/*
 * #3593 — a grid must stay named and its header/row context must survive
 * sorting, filtering and re-rendering.
 *
 * The shipped `data-table.js` is loaded against an offline DOM with two
 * grids, a repeated column title, a restricted cell and an empty result set.
 * The checks pin the computed name, header relationships, sortable controls
 * with announced direction, one result-count announcement per grid, row
 * actions scoped to their row and focus restoration after a body swap.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.join(__dirname, "..", "..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/data-table.js");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

const document = createDocument();
document.readyState = "loading";
const observers = [];
class MutationObserver {
  constructor(callback) { this.callback = callback; observers.push(this); }
  observe() {}
  disconnect() {}
}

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
};
sandbox.window = sandbox;
sandbox.setTimeout = (fn) => { fn(); return 0; };
sandbox.MutationObserver = MutationObserver;
sandbox.gbT = (key, fallback, params) => {
  const map = {
    "tables.invoices": "Faturas abertas",
    "table-result-count": "{ $count } results",
    "table-sort-ascending": "Sorted by { $column }, ascending",
    "table-sort-descending": "Sorted by { $column }, descending",
  };
  let text = Object.prototype.hasOwnProperty.call(map, key) ? map[key] : fallback;
  if (params) {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
    });
  }
  return text;
};
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: "data-table.js" });

check(!!sandbox.GBDataTable && typeof sandbox.GBDataTable.init === "function", "module exposes GBDataTable.init");

document.body.innerHTML = [
  '<table id="invoices" data-gb-table data-gb-table-label="Open invoices">',
  "  <thead><tr>",
  '    <th class="sortable" data-unit="BRL">Amount</th>',
  "    <th>Customer</th>",
  "    <th>Actions</th>",
  "  </tr></thead>",
  '  <tbody id="invoices-body">',
  '    <tr data-id="inv-1"><td>100.00</td><td>Acme</td><td><span data-sensitive>secret</span><button id="pay-1">Pay</button></td></tr>',
  '    <tr data-id="inv-2"><td>250.00</td><td>Globex</td><td><button id="pay-2">Pay</button></td></tr>',
  "  </tbody>",
  "</table>",
  '<table id="quotes" data-gb-table data-i18n-aria-label="tables.invoices">',
  "  <thead><tr>",
  '    <th class="sortable">Amount</th>',
  "    <th>Customer</th>",
  "    <th>Actions</th>",
  "  </tr></thead>",
  '  <tbody id="quotes-body">',
  '    <tr data-id="q-1"><td>9.00</td><td>Initech</td><td><button id="quote-1">Open</button></td></tr>',
  '    <tr><td colspan="3">No quotes</td></tr>',
  "  </tbody>",
  "</table>",
].join("\n");

sandbox.GBDataTable.init(document);

const invoices = document.getElementById("invoices");
const quotes = document.getElementById("quotes");

check(invoices.getAttribute("aria-label") === "Open invoices", "explicit grid name becomes its computed name");
check(quotes.getAttribute("aria-label") === "Faturas abertas", "localized key becomes the computed table name");
check(invoices.getAttribute("aria-label") !== quotes.getAttribute("aria-label"), "two grids on one screen stay distinguishable");
check(invoices.classList.contains("gb-data-table"), "enhanced grid carries the shared class");
check(invoices.querySelectorAll("thead th").every((th) => th.getAttribute("scope") === "col"),
  "every header cell is scoped to its column");

const amountHeader = invoices.querySelector("thead th.sortable");
check(amountHeader.getAttribute("aria-sort") === "none", "sortable header starts with an explicit sort state");
const sorter = amountHeader.querySelector(".gb-table-sort");
check(!!sorter && sorter.tagName === "BUTTON", "sortable header exposes a real button");
check(amountHeader.querySelector(".gb-table-sort-label").getAttribute("data-unit") === null,
  "unit is not left as an unread attribute on the label");
check(/\(BRL\)/.test(amountHeader.textContent), "header units are included for assistive reading");

const invoiceStatus = invoices.nextElementSibling;
check(invoiceStatus && invoiceStatus.classList.contains("gb-table-status"), "each grid gets its own polite status region");
check(invoiceStatus && invoiceStatus.getAttribute("role") === "status" && invoiceStatus.getAttribute("aria-live") === "polite",
  "status region is announced once, politely");
check(invoiceStatus && invoiceStatus.textContent === "2 results", "initial result count is announced once");

const quoteStatus = quotes.nextElementSibling;
check(quoteStatus && quoteStatus !== invoiceStatus, "the second grid owns a separate status region");
check(quoteStatus && quoteStatus.textContent === "1 result", "count ignores the empty-state colspan row");

sorter.click();
check(amountHeader.getAttribute("aria-sort") === "ascending", "clicking the header sorts ascending");
check(invoiceStatus.textContent === "Sorted by Amount, ascending", "sort direction is announced with the column");
check(invoices.querySelectorAll("thead th")[1].getAttribute("aria-sort") === null, "only the active header carries a sort state");
sorter.click();
check(amountHeader.getAttribute("aria-sort") === "descending", "a second click flips the direction");
check(invoiceStatus.textContent === "Sorted by Amount, descending", "descending direction is announced");

const quoteSorter = quotes.querySelector("thead th.sortable .gb-table-sort");
quoteSorter.click();
check(quoteSorter.closest("th").getAttribute("aria-sort") === "ascending", "repeated column title sorts in its own grid");
check(amountHeader.getAttribute("aria-sort") === "descending", "sorting one grid does not change the other grid");
check(invoiceStatus.textContent === "Sorted by Amount, descending", "the other grid keeps its own announcement");

const pay = document.getElementById("pay-1");
const describedBy = (pay.getAttribute("aria-describedby") || "").split(/\s+/).filter(Boolean);
const rowLabel = describedBy.map((id) => document.getElementById(id)).filter(Boolean)[0];
check(!!rowLabel, "row action points at a row label");
check(rowLabel && /inv-1|100\.00/.test(rowLabel.textContent) && /Acme/.test(rowLabel.textContent),
  "row action carries the visible row context");
check(rowLabel && !/secret/.test(rowLabel.textContent), "restricted cell text is never spoken in the row label");
check(document.getElementById("pay-2").getAttribute("aria-describedby") !== pay.getAttribute("aria-describedby"),
  "each row action is scoped to its own row");

check(invoices.querySelectorAll("tbody td").every((cell) => !cell.hasAttribute("tabindex")),
  "read-only cells add no extra keyboard stops");

// A refresh replaces the body: focus on the same record's action is restored.
const body = document.getElementById("invoices-body");
invoices.dispatchEvent({ type: "focusin", target: pay, preventDefault() {}, stopPropagation() {} });
body.innerHTML = [
  '<tr data-id="inv-1"><td>100.00</td><td>Acme</td><td><button id="pay-1-new">Pay</button></td></tr>',
  '<tr data-id="inv-2"><td>250.00</td><td>Globex</td><td><button id="pay-2-new">Pay</button></td></tr>',
  '<tr data-id="inv-3"><td>300.00</td><td>Umbrella</td><td><button id="pay-3">Pay</button></td></tr>',
].join("");
const invoiceObserver = invoices.__gbTableObserver;
check(!!invoiceObserver, "grid observes its body for re-renders");
if (invoiceObserver) invoiceObserver.callback();
const restored = document.activeElement;
const restoredRow = restored && (restored.getAttribute("data-id") === "inv-1" ? restored : restored.closest("tr"));
check(!!restoredRow && restoredRow.getAttribute("data-id") === "inv-1",
  "focus returns to the same record after a refresh");
check(invoiceStatus.textContent === "3 results", "updated result count is announced once after the refresh");

// Empty results are announced distinctly, and the row count is not guessed.
body.innerHTML = '<tr><td colspan="3">No invoices</td></tr>';
invoiceObserver.callback();
check(invoiceStatus.textContent === "No results", "empty result set is announced as no results");

console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
