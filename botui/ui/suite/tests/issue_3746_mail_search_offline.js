#!/usr/bin/env node
"use strict";

/*
 * #3746 — Mail search chips and continuation.
 *
 * The shipped `mail/modules/04_search_accounts.js` runs in a tiny DOM with a
 * captured HTMX stub. It proves:
 *   1. text, sender, folder, unread, attachment, date and account become
 *      independent server parameters — the sender is not folded into `q` and
 *      `folder=inbox` is sent, not dropped;
 *   2. the first Filters click opens the panel (one owner for `hidden` and
 *      `aria-expanded`);
 *   3. reload restores the form, the chips and the same complete request from
 *      the stored active query;
 *   4. page 2 adds `cursor` while keeping every filter, targets
 *      `.search-results` with `beforeend`, and appends past 50;
 *   5. the three-chip row (sender, folder, attachment) survives a category
 *      filter, which owns its own chip row (one host per renderer), and each
 *      chip is removed alone without dropping the others.
 *
 * Run: node botui/ui/suite/tests/issue_3746_mail_search_offline.js
 */

var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function element(doc, id, tag) {
  var node = doc.createElement(tag || "div");
  if (id) {
    node.id = id;
    doc._ids[id] = node;
  }
  return node;
}

function emit(doc, name, detail) {
  (doc._listeners[name] || []).slice().forEach(function (handler) {
    handler({ type: name, detail: detail });
  });
}

function boot() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var calls = [];
  var memory = {};

  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.sessionStorage = {
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(memory, key) ? memory[key] : null;
    },
    setItem: function (key, value) { memory[key] = String(value); },
    removeItem: function (key) { delete memory[key]; },
  };

  var search = element(doc, "email-search", "input");
  var from = element(doc, "filter-from", "input");
  var unread = element(doc, "filter-unread", "input");
  var attachment = element(doc, "filter-has-attachment", "input");
  var date = element(doc, "filter-date", "input");
  unread.type = "checkbox";
  attachment.type = "checkbox";
  var account = element(doc, "mail-account-select", "select");
  var chips = element(doc, "mail-search-chips");
  chips.hidden = true;
  var categoryChips = element(doc, "mail-category-chips");
  categoryChips.hidden = true;
  var filters = element(doc, "search-filters");
  filters.hidden = true;
  filters.style = { display: "block" };
  var toggle = element(doc, null, "button");
  toggle.setAttribute("aria-controls", "search-filters");
  toggle.setAttribute("aria-expanded", "false");
  var activeFolder = element(doc, null, "div");
  activeFolder.className = "nav-item active";
  activeFolder.setAttribute("data-folder", "inbox");
  var list = element(doc, "mail-list");
  var results = element(doc, null, "div");
  results.className = "search-results";
  list.appendChild(results);

  doc.querySelector = function (selector) {
    if (selector === '[aria-controls="search-filters"]') return toggle;
    if (selector === "#mail-folders .nav-item.active") return activeFolder;
    return null;
  };

  // Tiny HTMX: capture the request and apply a beforeend page exactly as the
  // real swap does, so the assertion is about the module's target/swap, not
  // about a browser.
  sandbox.context.htmx = {
    ajax: function (method, url, options) {
      calls.push({ method: method, url: String(url), options: options || {} });
      if (options && options.swap === "beforeend" && options.target === "#mail-list .search-results") {
        var row = doc.createElement("div");
        row.className = "mail-item mail-item-single";
        row.textContent = "page 2 row";
        results.appendChild(row);
        var sentinel = doc.createElement("div");
        sentinel.className = "search-more-wrap";
        results.appendChild(sentinel);
        var detail = {
          elt: search,
          successful: true,
          shouldSwap: true,
          isError: false,
          xhr: { status: 200 },
          requestConfig: { headers: (options && options.headers) || {}, path: String(url) },
          pathInfo: { requestPath: String(url) },
        };
        emit(doc, "htmx:beforeSwap", detail);
        emit(doc, "htmx:afterRequest", detail);
      }
    },
  };

  load("mail/modules/04_search_accounts.js", sandbox);
  load("mail/modules/10b_mail_categories.js", sandbox);

  return {
    doc: doc,
    api: sandbox.context.GBMailSearch,
    categories: sandbox.context.GBMailCategories,
    context: sandbox.context,
    calls: calls,
    search: search,
    from: from,
    unread: unread,
    attachment: attachment,
    date: date,
    account: account,
    chips: chips,
    categoryChips: categoryChips,
    filters: filters,
    toggle: toggle,
    list: list,
    results: results,
    memory: memory,
  };
}

function queryOf(url) {
  return new URLSearchParams(String(url).split("?")[1] || "");
}

function chipText(host) {
  return host.children.map(function (child) { return child.textContent; }).join(" | ");
}

function countItems(node) {
  return node.children.filter(function (child) {
    return (" " + child.className + " ").indexOf(" mail-item ") >= 0;
  }).length;
}

function chipLabels(host) {
  return host.children.map(function (child) { return child.textContent; });
}

function chipStarting(host, prefix) {
  for (var i = 0; i < host.children.length; i += 1) {
    if (host.children[i].textContent.indexOf(prefix) === 0) return host.children[i];
  }
  return null;
}
function appendPageOne(ui, count) {
  for (var i = 0; i < count; i += 1) {
    var row = ui.doc.createElement("div");
    row.className = "mail-item mail-item-single";
    row.textContent = "page 1 row " + i;
    ui.results.appendChild(row);
  }
  var sentinel = ui.doc.createElement("div");
  sentinel.className = "search-more-wrap";
  ui.results.appendChild(sentinel);
  return sentinel;
}

var THREE_CHIP_CURSOR = "2024-01-15T10:30:00.123456Z:8e9d3f37-6d9f-4f2f-9d0d-9e7b46c1a5aa";

function fill(ui) {
  ui.search.value = "invoice";
  ui.from.value = "ana@example.invalid";
  ui.unread.checked = true;
  ui.attachment.checked = true;
  ui.date.value = "2024-01-15";
  ui.account.value = "11111111-1111-1111-1111-111111111111";
}

test("chips serialize sender, folder, attachment, date and unread as real parameters", function () {
  var ui = boot();
  fill(ui);
  ui.api.search("invoice");

  assert(ui.calls.length === 1, "one search request was sent");
  var call = ui.calls[0];
  assert(call.method === "GET", "search is a GET");
  var params = queryOf(call.url);
  assert(params.get("q") === "invoice", "free text is the query: " + call.url);
  assert(params.get("from") === "ana@example.invalid", "sender is its own from parameter");
  assert(params.get("q").indexOf("ana@") < 0, "sender is not folded into the free text");
  assert(params.get("folder") === "inbox", "Inbox is sent explicitly, not dropped: " + call.url);
  assert(params.get("has_attachment") === "true", "attachment uses the agreed true spelling");
  assert(params.get("unread_only") === "true", "unread uses the agreed true spelling");
  assert(params.get("date_from") === "2024-01-15", "the date chip is a date_from parameter");
  assert(params.get("account") === "11111111-1111-1111-1111-111111111111",
    "the account is carried independently");
  assert(params.get("limit") === "50", "the first page requests the documented page size");
  assert(!params.get("cursor"), "the first page has no cursor");

  var labels = chipText(ui.chips);
  assert(ui.chips.hidden === false, "chips are visible");
  assert(labels.indexOf("invoice") >= 0, "the text chip is shown");
  assert(labels.indexOf("From: ana@example.invalid") >= 0, "the sender chip is shown");
  assert(labels.indexOf("Folder: inbox") >= 0, "the folder chip is shown");
  assert(labels.indexOf("Unread") >= 0, "the unread chip is shown");
  assert(labels.indexOf("Has attachment") >= 0, "the attachment chip is shown");
  assert(labels.indexOf("Since 2024-01-15") >= 0, "the date chip is shown");
});

test("the first Filters click opens the panel and mirrors aria-expanded", function () {
  var ui = boot();
  assert(ui.filters.hidden === true, "the panel starts hidden");
  ui.api.toggleFilters();
  assert(ui.filters.hidden === false, "the first click opens the panel");
  assert(ui.toggle.getAttribute("aria-expanded") === "true", "aria-expanded follows the panel");
  ui.api.toggleFilters();
  assert(ui.filters.hidden === true, "the second click closes the panel");
  assert(ui.toggle.getAttribute("aria-expanded") === "false", "aria-expanded follows the panel again");
});

test("reload restores the active query, its chips and the complete request", function () {
  var ui = boot();
  fill(ui);
  ui.api.search("invoice");
  assert(Object.keys(ui.memory).length === 1, "the active query was stored");

  // Reload: controls are fresh, only sessionStorage survives.
  ui.search.value = "";
  ui.from.value = "";
  ui.unread.checked = false;
  ui.attachment.checked = false;
  ui.date.value = "";
  ui.account.value = "";
  while (ui.chips.firstChild) ui.chips.removeChild(ui.chips.firstChild);
  ui.chips.hidden = true;
  ui.calls.length = 0;

  assert(ui.api.restore() === true, "the stored active query is restored");
  assert(ui.search.value === "invoice", "the free text field is restored");
  assert(ui.from.value === "ana@example.invalid", "the sender field is restored");
  assert(ui.unread.checked === true && ui.attachment.checked === true,
    "the boolean filters are restored");
  assert(ui.date.value === "2024-01-15", "the date is restored");
  assert(ui.chips.hidden === false, "the chips render again");
  assert(chipText(ui.chips).indexOf("From: ana@example.invalid") >= 0,
    "the sender chip is rebuilt from the stored model");
  assert(chipText(ui.chips).indexOf("Folder: inbox") >= 0,
    "the folder chip is rebuilt from the stored model");

  assert(ui.calls.length === 1, "the restored query requests results");
  var params = queryOf(ui.calls[0].url);
  assert(params.get("from") === "ana@example.invalid", "the restored sender is sent");
  assert(params.get("folder") === "inbox", "the restored folder is sent");
  assert(params.get("has_attachment") === "true", "the restored attachment filter is sent");
  assert(params.get("unread_only") === "true", "the restored unread filter is sent");
  assert(params.get("date_from") === "2024-01-15", "the restored date is sent");
});

test("page 2 adds a cursor, keeps every filter and appends rows", function () {
  var ui = boot();
  fill(ui);
  ui.api.search("invoice");
  ui.calls.length = 0;

  // Page 1 already appended its 50 rows in the real swap.
  for (var i = 0; i < 50; i += 1) {
    var row = ui.doc.createElement("div");
    row.className = "mail-item mail-item-single";
    row.textContent = "page 1 row " + i;
    ui.results.appendChild(row);
  }
  var sentinel = ui.doc.createElement("div");
  sentinel.className = "search-more-wrap";
  ui.results.appendChild(sentinel);
  var cursor = "2024-01-15T10:30:00.123456Z:8e9d3f37-6d9f-4f2f-9d0d-9e7b46c1a5aa";

  assert(ui.api.loadMore(cursor, sentinel) === true, "the continuation is requested");
  assert(sentinel.parentNode === null, "the old sentinel is removed so page 2 cannot replay");

  assert(ui.calls.length === 1, "one page 2 request was sent");
  var call = ui.calls[0];
  assert(call.options.target === "#mail-list .search-results", "page 2 appends inside the result set");
  assert(call.options.swap === "beforeend", "page 2 appends instead of replacing page 1");
  var params = queryOf(call.url);
  assert(params.get("cursor") === cursor, "the stable cursor is carried: " + call.url);
  assert(params.get("from") === "ana@example.invalid", "the sender survives pagination");
  assert(params.get("folder") === "inbox", "the folder survives pagination");
  assert(params.get("has_attachment") === "true", "the attachment chip survives pagination");
  assert(params.get("unread_only") === "true", "the unread chip survives pagination");
  assert(params.get("date_from") === "2024-01-15", "the date chip survives pagination");
  assert(params.get("limit") === "50", "page 2 asks for the page size");

  assert(countItems(ui.results) === 51, "the extra row is appended after the first 50: " +
    countItems(ui.results));
});

test("three chips stay visible and are removed one at a time", function () {
  var ui = boot();
  ui.from.value = "ana@example.invalid";
  ui.attachment.checked = true;
  ui.api.search("");

  assert(ui.chips.hidden === false, "the chip row is visible");
  var labels = chipLabels(ui.chips);
  assert(labels.length === 4, "sender, folder, attachment and Clear render: " + labels.join(" | "));
  assert(labels[0].indexOf("From: ana@example.invalid") === 0, "the sender chip is first");
  assert(labels[1].indexOf("Folder: inbox") === 0, "the folder chip follows");
  assert(labels[2].indexOf("Has attachment") === 0, "the attachment chip follows");

  var first = queryOf(ui.calls[0].url);
  assert(first.get("from") === "ana@example.invalid", "the search sends the sender");
  assert(first.get("folder") === "inbox", "the search sends the folder");
  assert(first.get("has_attachment") === "true", "the search sends the attachment flag");
  assert(!first.get("q"), "an empty free text is not sent as a query");

  ui.calls.length = 0;
  chipStarting(ui.chips, "Has attachment").click();
  var noAttachment = queryOf(ui.calls[0].url);
  assert(noAttachment.get("from") === "ana@example.invalid", "removing attachment keeps the sender");
  assert(noAttachment.get("folder") === "inbox", "removing attachment keeps the folder");
  assert(!noAttachment.get("has_attachment"), "only the attachment filter was removed");
  assert(chipLabels(ui.chips).length === 3,
    "the other two chips remain: " + chipLabels(ui.chips).join(" | "));

  ui.calls.length = 0;
  chipStarting(ui.chips, "Folder:").click();
  var noFolder = queryOf(ui.calls[0].url);
  assert(noFolder.get("from") === "ana@example.invalid", "the sender stays after the folder is removed");
  assert(noFolder.get("folder") === "inbox", "removing the folder chip falls back to Inbox");
  assert(!noFolder.get("has_attachment"), "the attachment filter stays removed");
  var afterFolder = chipLabels(ui.chips);
  assert(afterFolder.length === 3, "the sender stays and the folder falls back to Inbox: " +
    afterFolder.join(" | "));
  assert(afterFolder[0].indexOf("From: ana@example.invalid") === 0, "the sender chip is still first");
  assert(afterFolder[1].indexOf("Folder: inbox") === 0, "the folder chip now shows the Inbox default");

  ui.calls.length = 0;
  chipStarting(ui.chips, "From:").click();
  assert(ui.chips.hidden === true, "the row hides when nothing is left");
  assert(ui.calls.length === 1 && ui.calls[0].url.indexOf("/api/ui/email/unified-list") === 0,
    "removing the last chip returns to the unified inbox");
});

test("a new search replaces the chip row instead of stacking chips", function () {
  var ui = boot();
  ui.from.value = "ana@example.invalid";
  ui.attachment.checked = true;
  ui.api.search("");
  ui.from.value = "bob@example.invalid";
  ui.api.search("");

  var labels = chipLabels(ui.chips);
  assert(labels.length === 4, "one chip per active filter: " + labels.join(" | "));
  assert(labels.join(" | ").indexOf("ana@") < 0, "the previous sender chip is gone");
  assert(labels[0].indexOf("From: bob@example.invalid") === 0, "the new sender chip is the only one");
});

test("a category chip has its own row and never erases sender, folder or attachment", function () {
  var ui = boot();
  ui.from.value = "ana@example.invalid";
  ui.attachment.checked = true;
  ui.api.search("");
  var before = chipLabels(ui.chips).join(" | ");
  assert(before.indexOf("From: ana@example.invalid") >= 0, "the sender chip is rendered");
  assert(before.indexOf("Folder: inbox") >= 0, "the folder chip is rendered");
  assert(before.indexOf("Has attachment") >= 0, "the attachment chip is rendered");

  ui.calls.length = 0;
  ui.categories.setCategories(["Projects"]);

  assert(chipLabels(ui.chips).join(" | ") === before,
    "applying a category leaves the search chips untouched: " + chipLabels(ui.chips).join(" | "));
  assert(ui.categoryChips.hidden === false, "the category row becomes visible");
  assert(chipLabels(ui.categoryChips).join(" | ").indexOf("Category filter: Projects") >= 0,
    "the category chip names the filter");
  assert(ui.calls.length === 1 && ui.calls[0].url.indexOf("label=Projects") >= 0,
    "the category list request carries the label");

  ui.calls.length = 0;
  var clear = ui.categoryChips.children[ui.categoryChips.children.length - 1];
  clear.click();
  assert(ui.categoryChips.hidden === true, "clearing the category hides its row");
  assert(chipLabels(ui.chips).join(" | ") === before,
    "the sender, folder and attachment chips survive clearing the category");
});

test("page 2 of a three-chip search appends past 50 with the same filters", function () {
  var ui = boot();
  ui.from.value = "ana@example.invalid";
  ui.attachment.checked = true;
  ui.api.search("");
  ui.calls.length = 0;

  var sentinel = appendPageOne(ui, 50);
  assert(ui.api.loadMore(THREE_CHIP_CURSOR, sentinel) === true, "the continuation is requested");
  assert(sentinel.parentNode === null, "the old sentinel is removed so page 2 cannot replay");

  assert(ui.calls.length === 1, "one page 2 request was sent");
  var call = ui.calls[0];
  assert(call.options.target === "#mail-list .search-results", "page 2 appends inside the result set");
  assert(call.options.swap === "beforeend", "page 2 appends instead of replacing page 1");
  var params = queryOf(call.url);
  assert(params.get("cursor") === THREE_CHIP_CURSOR, "the cursor is carried: " + call.url);
  assert(params.get("from") === "ana@example.invalid", "the sender survives pagination");
  assert(params.get("folder") === "inbox", "the folder survives pagination");
  assert(params.get("has_attachment") === "true", "the attachment filter survives pagination");
  assert(!params.get("q"), "the empty free text stays absent");
  assert(params.get("limit") === "50", "page 2 asks for the page size");
  assert(countItems(ui.results) === 51, "one extra row is appended after the first 50: " +
    countItems(ui.results));
});

test("the server query keeps sender, cursor and limit as independent binds", function () {
  var root = path.resolve(__dirname, "../../../..");
  var query = fs.readFileSync(path.join(root, "botserver/crates/botemail/src/search_query.rs"), "utf8");
  var handler = fs.readFileSync(path.join(root, "botserver/crates/botemail/src/search_handler.rs"), "utf8");
  assert(query.indexOf("LOWER(from_address) LIKE $9") >= 0, "sender is a bound SQL filter");
  assert(query.indexOf("received_at < $6") >= 0 && query.indexOf("id < $7") >= 0,
    "the cursor breaks ties with received time and id");
  assert(query.indexOf("LIMIT $8") >= 0 && query.indexOf("LIMIT 50") < 0,
    "the page size is bound, not a hard 50");
  assert(query.indexOf("parse_bool_filter") >= 0 && query.indexOf("\"true\"") >= 0,
    "the agreed true/false boolean encoding is parsed");
  assert(handler.indexOf('.get("from")') >= 0, "the handler reads the from parameter");
  assert(handler.indexOf('params.get("cursor")') >= 0, "the handler reads the cursor parameter");
  assert(handler.indexOf('params.get("limit")') >= 0, "the handler reads the limit parameter");
});

h.finish();
