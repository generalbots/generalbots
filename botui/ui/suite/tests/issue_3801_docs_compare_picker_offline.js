#!/usr/bin/env node
"use strict";

/*
 * #3801 — Compare Documents asked for a document UUID. The second document
 * must be picked from the Drive-backed docs list, the chosen title must be
 * visible, and the real id must be sent. Cancel must close the picker without
 * starting a comparison.
 *
 * Runs the shipped docs review state, dialog shell and compare module in a
 * Node vm over the mini DOM. The docs list and compare request are stubbed.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3801_docs_compare_picker_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var createDocument = require("../../../tests/lib/mini_dom.js").createDocument;

var SUITE = path.resolve(__dirname, "..");
var MODULES = path.join(SUITE, "docs", "modules");
var passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
  console.log("  ok - " + label);
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function readModule(name) {
  return fs.readFileSync(path.join(MODULES, name), "utf8");
}

function byButtonText(document, text) {
  var buttons = document.querySelectorAll("button");
  for (var index = 0; index < buttons.length; index += 1) {
    if (buttons[index].textContent.trim() === text) return buttons[index];
  }
  return null;
}

function requestsTo(world, url) {
  return world.requests.filter(function (request) { return request.url === url; });
}

function boot(opts) {
  var document = createDocument();
  var host = document.createElement("div");
  host.id = "docs-modal-container";
  document.body.appendChild(host);

  var title = document.createElement("input");
  title.id = "docTitle";
  title.value = "Budget May";
  document.body.appendChild(title);

  var view = document.createElement("div");
  view.id = "doc-view";
  view.setAttribute("data-id", "doc-may");
  view.setAttribute("data-title", "Budget May");
  document.body.appendChild(view);

  var article = document.createElement("article");
  article.dataset.docId = "doc-may";
  document.body.appendChild(article);

  var requests = [];
  var sandbox = {
    window: null,
    document: document,
    console: { log: console.log, warn: console.warn, error: console.error, debug: function () {} },
    localStorage: { getItem: function () { return null; } },
    sessionStorage: { getItem: function () { return null; } },
    fetch: function (url, options) {
      requests.push({ url: url, options: options || {} });
      return opts.fetchImpl(url, options || {});
    },
    setTimeout: function (fn) { if (typeof fn === "function") fn(); return 0; },
    clearTimeout: function () {},
    Date: Date,
    JSON: JSON,
    Promise: Promise,
    Math: Math,
    Number: Number,
    String: String,
    Object: Object,
    Array: Array,
    RegExp: RegExp,
    Error: Error,
    isNaN: isNaN,
    crypto: { randomUUID: function () { return "00000000-0000-4000-8000-000000000001"; } },
    docsT: function (key, fallback, params) {
      var text = fallback == null ? key : fallback;
      params = params || {};
      return String(text).replace(/\{\$?\s*(\w+)\s*\}/g, function (all, name) {
        return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : all;
      });
    },
    getActiveArticle: function () { return article; }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  ["49_review_state.js", "56_review_dialogs.js", "53_review_compare.js"].forEach(function (name) {
    vm.runInContext(readModule(name), sandbox, { filename: name });
  });

  return {
    document: document,
    host: host,
    article: article,
    title: title,
    requests: requests,
    sandbox: sandbox,
    NS: sandbox.window.DocsReview
  };
}

function docsList() {
  return [
    { id: "doc-may", title: "Budget May", updated_at: "2026-05-12T10:00:00Z" },
    { id: "doc-june", title: "Budget June", updated_at: "2026-06-02T10:00:00Z" },
    { id: "doc-june-draft", title: "Budget June", folder: "Drafts", updated_at: "2026-06-01T10:00:00Z" }
  ];
}

async function main() {
  console.log("#3801 docs compare picker");
  var world = boot({
    fetchImpl: function (url) {
      if (url === "/api/docs/list") {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: function () { return Promise.resolve(docsList()); }
        });
      }
      if (url === "/api/docs/compare") {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: function () {
            return Promise.resolve({
              comparison: {
                summary: { total_changes: 1, insertions: 0, deletions: 0, modifications: 1 },
                differences: [
                  { diff_type: "modify", position: 4, original_text: "May", modified_text: "June" }
                ]
              }
            });
          }
        });
      }
      throw new Error("unexpected request " + url);
    }
  });

  world.NS.openCompare();
  await flush();
  await flush();

  check(world.document.querySelectorAll('input[type="text"]').length === 0,
    "the picker has no UUID text field");
  check(world.document.querySelector('input[name="modified_doc_id"]').type === "hidden",
    "the selection is kept in a hidden field");
  check(world.host.textContent.indexOf("UUID") < 0 &&
    world.host.textContent.indexOf("document id") < 0,
    "no UUID prompt or implementation field name is shown");
  check(world.host.textContent.indexOf("Budget May") >= 0,
    "the current document is shown by title");

  var cancel = byButtonText(world.document, "Cancel");
  check(!!cancel, "the picker offers an explicit Cancel action");
  cancel.click();
  await flush();
  check(world.document.querySelectorAll(".gb-review-backdrop").length === 0,
    "Cancel closes the picker");
  check(requestsTo(world, "/api/docs/compare").length === 0,
    "Cancel sends no compare request");

  var listRequest = requestsTo(world, "/api/docs/list")[0];
  check(!!listRequest, "the picker lists documents from the docs list endpoint");

  world.NS.openCompare();
  await flush();
  await flush();

  var rows = world.document.querySelectorAll(".gb-review-compare-file");
  check(rows.length === 2, "the pickable list renders the other documents (got " + rows.length + ")");
  check(world.host.textContent.indexOf("Budget June") >= 0,
    "the list shows file titles, not identifiers");
  check(world.host.textContent.indexOf("Drafts") >= 0,
    "duplicate file names also show their folder");

  var june = world.host.querySelector('.gb-review-compare-file[data-doc-id="doc-june"]');
  check(!!june, "each row carries the real document id");
  june.click();

  var hidden = world.document.querySelector('input[name="modified_doc_id"]');
  check(hidden.value === "doc-june", "choosing a file stores its real id");
  check(world.host.textContent.indexOf("Budget June") >= 0,
    "the chosen file title is shown before comparing");

  var compareButton = byButtonText(world.document, "Compare versions");
  check(!!compareButton && !compareButton.disabled,
    "Compare versions becomes available after a valid choice");
  compareButton.click();
  await flush();
  await flush();

  var compareRequest = requestsTo(world, "/api/docs/compare")[0];
  check(!!compareRequest, "choosing a file and confirming sends the compare request");
  var payload = JSON.parse(compareRequest.options.body);
  check(payload.original_doc_id === "doc-may",
    "the original document id is sent");
  check(payload.modified_doc_id === "doc-june",
    "the chosen file id is sent instead of typed text");
  check(world.host.textContent.indexOf("1 change(s)") >= 0,
    "the comparison result is rendered");
  check(world.host.textContent.indexOf("doc-june") < 0,
    "the raw document id is not shown in the result");

  console.log("PASS #3801 (" + passed + " checks)");
}

main().catch(function (error) {
  console.error("FAIL #3801 :: " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
