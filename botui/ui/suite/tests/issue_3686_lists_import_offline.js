"use strict";
/* #3686 — CSV import classifies included, duplicate, suppressed and invalid
 * rows before writing, with safe reason labels and an undoable result.
 * Run: node botui/ui/suite/tests/issue_3686_lists_import_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;

function loadImport() {
  var doc = h.makeDocument();
  var sandbox = h.makeSandbox(doc);
  sandbox.raw.GBListMembership = {
    t: function (key, fallback, params) {
      var text = fallback == null ? key : String(fallback);
      if (params) Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    esc: function (value) { return String(value == null ? "" : value); },
    request: function () { return Promise.resolve(null); },
    undoStackFor: function () { return []; },
  };
  h.load("lists/modules/09_membership_import.js", sandbox);
  return sandbox.raw.GBListMembership;
}

test("the import review counts included, duplicate, suppressed and invalid rows", function () {
  var M = loadImport();
  assert(typeof M.classifyImport === "function", "the classifier is exported");
  var rows = [
    { name: "Ana", email: "ana@example.com", line: 2 },
    { name: "Ana again", email: "ana@example.com", line: 3 },
    { name: "Bob", email: "bob@example.com", line: 4 },
    { name: "Opted out", email: "opted@example.com", line: 5 },
    { name: "Existing", email: "existing@example.com", line: 6 },
    { name: "Broken", email: "not-an-email", line: 7 },
  ];
  var result = M.classifyImport(rows, {
    "opted@example.com": "suppressed",
    "existing@example.com": "duplicate",
  });
  assert(result.valid.length === 2, "ana and bob are ready, got " + result.valid.length);
  assert(result.valid.map(function (row) { return row.email; }).join(",") ===
    "ana@example.com,bob@example.com", "the ready rows keep their first occurrence");
  assert(result.duplicates.length === 2, "the in-file and existing repeats are duplicates");
  assert(result.duplicates.every(function (row) { return row.reason === "file" || row.reason === "list"; }),
    "duplicates keep a safe reason");
  assert(result.suppressed.length === 1 && result.suppressed[0].reason === "optout",
    "the opted-out contact is suppressed with a safe reason");
  assert(result.invalid.length === 1 && result.invalid[0].line === 7,
    "the invalid address is kept with its line");
});

test("an opted-out contact is never counted as ready or silently imported", function () {
  var M = loadImport();
  var result = M.classifyImport([{ name: "Opt", email: "opt@example.com", line: 2 }], {
    "opt@example.com": "suppressed",
  });
  assert(result.valid.length === 0, "suppressed rows are not ready");
  assert(result.suppressed.length === 1, "suppressed rows have their own count");
});

test("the import review exposes an undo action for only the imported rows", function () {
  var source = fs.readFileSync(path.resolve(__dirname, "../lists/modules/09_membership_import.js"), "utf8");
  assert(/lm-import-undo/.test(source) && /undoImport/.test(source), "an undo button is wired");
  assert(/members\/" \+ encodeURIComponent\(entry\.contactId\)/.test(source) || /entry\.contactId/.test(source),
    "undo deletes the recorded membership ids");
  assert(/M\.undoStackFor\(listId\)\.push/.test(source), "successful rows are recorded for undo");
});

h.finish();
