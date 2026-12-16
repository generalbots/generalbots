#!/usr/bin/env node
"use strict";

/*
 * #3765 — a failed Mail "Load more" must not remove the only way to resume.
 *
 * The shipped `mail/modules/04_search_accounts.js` runs in the tiny DOM harness
 * with an HTMX stub that records the continuation request but never swaps it.
 * The test drives the real HTMX failure events by hand:
 *   - a 503 keeps all 50 loaded rows, the footer and the same cursor;
 *   - the footer turns into an inline error plus a Retry button;
 *   - Retry requests the same cursor and every filter again, and appends the
 *     final five rows exactly once;
 *   - a network `sendError` behaves like a non-2xx response;
 *   - a failure that arrives after a new search does not paint into it.
 *
 * Run: node botui/ui/suite/tests/issue_3765_mail_load_more_fail_offline.js
 */

var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var CURSOR = "2024-01-15T10:30:00.123456Z:8e9d3f37-6d9f-4f2f-9d0d-9e7b46c1a5aa";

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

function countItems(node) {
  return node.children.filter(function (child) {
    return (" " + child.className + " ").indexOf(" mail-item ") >= 0;
  }).length;
}

function statusOf(footer) {
  var found = null;
  footer.children.forEach(function (child) {
    if (!found && (" " + child.className + " ").indexOf(" search-more-status ") >= 0) found = child;
  });
  return found;
}

function buttonOf(footer) {
  var found = null;
  footer.children.forEach(function (child) {
    if (!found && child.getAttribute && child.getAttribute("data-search-more") != null) found = child;
  });
  return found;
}

function detailsFor(call, successful) {
  var headers = (call.options && call.options.headers) || {};
  return {
    elt: null,
    successful: successful,
    isError: !successful,
    shouldSwap: !!successful,
    xhr: { status: successful ? 200 : 503 },
    requestConfig: { headers: headers, path: call.url },
    pathInfo: { requestPath: call.url },
  };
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
  var activeFolder = element(doc, null, "div");
  activeFolder.className = "nav-item active";
  activeFolder.setAttribute("data-folder", "inbox");
  var list = element(doc, "mail-list");
  var results = element(doc, null, "div");
  results.className = "search-results";
  list.appendChild(results);

  doc.querySelector = function (selector) {
    if (selector === "#mail-folders .nav-item.active") return activeFolder;
    return null;
  };

  // Record each request. The test decides when HTMX reports success/failure so
  // a rejected continuation is not accidentally swapped into the DOM.
  sandbox.context.htmx = {
    ajax: function (method, url, options) {
      calls.push({ method: method, url: String(url), options: options || {} });
    },
  };

  load("mail/modules/04_search_accounts.js", sandbox);

  var ui = {
    doc: doc,
    api: sandbox.context.GBMailSearch,
    context: sandbox.context,
    calls: calls,
    search: search,
    from: from,
    unread: unread,
    attachment: attachment,
    date: date,
    account: account,
    chips: chips,
    list: list,
    results: results,
    memory: memory,
    source: search,
  };
  fill(ui);
  ui.api.search("invoice");
  ui.calls.length = 0;
  seedPageOne(ui);
  return ui;
}

function fill(ui) {
  ui.search.value = "invoice";
  ui.from.value = "ana@example.invalid";
  ui.unread.checked = true;
  ui.attachment.checked = true;
  ui.date.value = "2024-01-15";
  ui.account.value = "11111111-1111-1111-1111-111111111111";
}

function seedPageOne(ui) {
  for (var i = 0; i < 50; i += 1) {
    var row = ui.doc.createElement("div");
    row.className = "mail-item mail-item-single";
    row.textContent = "page 1 row " + i;
    ui.results.appendChild(row);
  }
  var footer = ui.doc.createElement("div");
  footer.className = "search-more-wrap";
  var button = ui.doc.createElement("button");
  button.className = "btn-secondary search-more";
  button.setAttribute("data-search-more", "");
  button.setAttribute("data-cursor", CURSOR);
  button.textContent = "Load more";
  footer.appendChild(button);
  ui.results.appendChild(footer);
  ui.footer = footer;
  ui.button = button;
}

function failCall(ui, call, eventName) {
  var detail = detailsFor(call, false);
  emit(ui.doc, eventName || "htmx:afterRequest", detail);
}

function succeedCall(ui, call) {
  var detail = detailsFor(call, true);
  emit(ui.doc, "htmx:beforeSwap", detail);
  emit(ui.doc, "htmx:afterRequest", detail);
}

function queryOf(url) {
  return new URLSearchParams(String(url).split("?")[1] || "");
}

function assertSameContinuation(first, second) {
  var a = queryOf(first.url);
  var b = queryOf(second.url);
  assert(b.get("cursor") === CURSOR, "retry reuses the failed cursor: " + second.url);
  ["q", "from", "folder", "account", "unread_only", "has_attachment", "date_from", "limit"].forEach(function (name) {
    assert(a.get(name) === b.get(name), "retry keeps the " + name + " filter: " + second.url);
  });
}

test("a 503 keeps the 50 rows and exposes an inline Retry with the same cursor", function () {
  var ui = boot();
  var rowsBefore = countItems(ui.results);
  assert(rowsBefore === 50, "page 1 has 50 rows before loading more");

  assert(ui.api.loadMore(CURSOR, ui.footer) === true, "the continuation starts");
  assert(ui.calls.length === 1, "one continuation request was sent");
  assert(ui.button.disabled === true, "the control is disabled only while the cursor is in flight");
  assert(ui.footer.parentNode === ui.results, "the footer stays while the request is in flight");

  failCall(ui, ui.calls[0]);

  assert(countItems(ui.results) === rowsBefore, "the failed page did not remove the loaded rows");
  assert(ui.footer.parentNode === ui.results, "the failed page did not detach the footer");
  assert(countItems(ui.results) === 50, "the list was not replaced by an error");
  assert(ui.button.getAttribute("data-cursor") === CURSOR, "Retry keeps the same cursor");
  assert(ui.button.disabled === false, "Retry is usable again");
  assert(ui.button.textContent === "Retry", "the control says Retry: " + ui.button.textContent);

  var status = statusOf(ui.footer);
  assert(!!status, "an inline status is present");
  assert(status.getAttribute("role") === "status", "the inline status is announced politely");
  assert(status.getAttribute("aria-live") === "polite", "the inline status is a live region");
  assert((" " + status.className + " ").indexOf(" is-error ") >= 0, "the status is marked as an error");
  assert(status.textContent.length > 0, "the inline error has copy");
  assert(ui.footer.getAttribute("aria-busy") === "false", "the footer is no longer busy");
});

test("Retry reuses the cursor and filters, then appends the final five rows once", function () {
  var ui = boot();
  ui.api.loadMore(CURSOR, ui.footer);
  failCall(ui, ui.calls[0]);
  var failedCall = ui.calls[0];
  assert(statusOf(ui.footer), "the failure state is visible before retry");

  assert(ui.api.loadMore(CURSOR, ui.footer) === true, "Retry starts a continuation");
  assert(ui.calls.length === 2, "Retry sends exactly one more request");
  assertSameContinuation(failedCall, ui.calls[1]);
  assert(statusOf(ui.footer).className.indexOf("is-error") < 0, "retry clears the error styling");
  assert(ui.button.disabled === true, "the retry control is disabled while in flight");

  assert(ui.api.loadMore(CURSOR, ui.footer) === false,
    "rapid repeat clicks issue at most one outstanding request for the cursor");
  assert(ui.calls.length === 2, "the repeat click did not add a request");

  // The successful response appends five rows and its own continuation footer.
  for (var i = 0; i < 5; i += 1) {
    var row = ui.doc.createElement("div");
    row.className = "mail-item mail-item-single";
    row.textContent = "page 2 row " + i;
    ui.results.appendChild(row);
  }
  var nextFooter = ui.doc.createElement("div");
  nextFooter.className = "search-more-wrap";
  ui.results.appendChild(nextFooter);
  succeedCall(ui, ui.calls[1]);

  assert(countItems(ui.results) === 55, "the final five rows are appended exactly once: " +
    countItems(ui.results));
  assert(ui.footer.parentNode === null, "the old footer is removed only after the page swaps");
  assert(nextFooter.parentNode === ui.results, "the server's next footer is kept");
  assert(ui.calls.length === 2, "success does not replay the same cursor");
});

test("a network sendError keeps the rows and the same retry affordance", function () {
  var ui = boot();
  ui.api.loadMore(CURSOR, ui.footer);
  failCall(ui, ui.calls[0], "htmx:sendError");

  assert(countItems(ui.results) === 50, "a network rejection keeps the loaded rows");
  assert(ui.footer.parentNode === ui.results, "a network rejection keeps the footer");
  assert(ui.button.textContent === "Retry", "a network rejection leaves a Retry");
  assert(ui.button.getAttribute("data-cursor") === CURSOR, "Retry still carries the cursor");
  assert(statusOf(ui.footer).textContent.length > 0, "a network rejection shows inline copy");
});

test("a late failure from the old search never paints into the new results", function () {
  var ui = boot();
  ui.api.loadMore(CURSOR, ui.footer);
  var oldCall = ui.calls[0];

  // A new query starts before the old continuation settles and replaces the
  // result set. The old failure must not insert an error or a stale footer.
  ui.search.value = "refund";
  ui.api.search("refund");
  while (ui.results.children.length) ui.results.removeChild(ui.results.children[0]);
  failCall(ui, oldCall);

  assert(ui.results.children.length === 0, "the stale failure leaves the new list empty");
  assert(!statusOf(ui.results), "the stale failure does not add an error status");
  assert(ui.calls.length === 2, "the new search was still requested");
  assert(queryOf(ui.calls[1].url).get("q") === "refund", "the new query is the current request");
});

h.finish();
