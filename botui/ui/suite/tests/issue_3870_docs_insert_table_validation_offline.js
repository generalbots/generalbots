#!/usr/bin/env node
"use strict";

/*
 * #3870 — Insert Table silently replaced invalid dimensions with a 3×3 table:
 * parseInt plus `|| 3` coerced empty/non-numeric values and clamped 0, negative
 * and above-maximum values. The dialog must reject those entries with a visible
 * inline message, keep the values in place, focus the first invalid field and
 * neither insert a table nor schedule a save. Valid input inserts exactly the
 * requested body rows and columns (plus the automatic header row).
 *
 * Runs the real docs/modules/09_authoring.js over the shared mini DOM.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3870_docs_insert_table_validation_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULE = "docs/modules/09_authoring.js";

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (!condition) throw new Error(label);
}

function equal(actual, expected, label) {
  if (actual !== expected) {
    throw new Error(label + " (actual=" + JSON.stringify(actual) + ", expected=" + JSON.stringify(expected) + ")");
  }
}

function run(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
  }
}

function readModule() {
  return fs.readFileSync(path.join(SUITE, MODULE), "utf8");
}

function makeEnvironment() {
  const document = createDocument();
  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3870";
  article.innerHTML = "";
  document.body.appendChild(article);
  const modalHost = document.createElement("div");
  modalHost.id = "docs-modal-container";
  document.body.appendChild(modalHost);

  const saves = [];
  const sandbox = {
    console,
    document,
    docsT(key, fallback, params) {
      let text = String(fallback == null ? key : fallback);
      if (params && typeof params === "object") {
        Object.keys(params).forEach(function (param) {
          text = text.replace(new RegExp("\\{\\s*\\$?" + param + "\\s*\\}", "g"), params[param]);
        });
      }
      return text;
    },
    scheduleSave(docId, html) {
      saves.push({ docId: docId, html: html });
    },
    updatePageCount() {},
    getSelection: function () { return null; }
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;

  vm.createContext(sandbox);
  vm.runInContext(readModule(), sandbox, { filename: MODULE });

  function openModal() {
    sandbox.DocsAuthoringCore.openTableModal();
    return {
      host: document.getElementById("docs-modal-container"),
      rows: document.getElementById("tbl-rows"),
      cols: document.getElementById("tbl-cols"),
      error: document.getElementById("tbl-error"),
      apply: document.getElementById("tbl-apply"),
      cancel: document.getElementById("tbl-cancel")
    };
  }

  return {
    document: document,
    article: article,
    modalHost: modalHost,
    saves: saves,
    sandbox: sandbox,
    openModal: openModal
  };
}

function bodyTable(article) {
  return article.children.filter(function (node) {
    return node.tagName === "TABLE";
  })[0] || null;
}

function assertNothingInserted(env, label) {
  equal(bodyTable(env.article), null, label + ": no table may be inserted");
  equal(env.article.children.length, 0, label + ": the article must stay untouched");
  equal(env.saves.length, 0, label + ": no save may be scheduled");
}

const INVALID_CASES = [
  { name: "0 × 0", rows: "0", cols: "0", field: "rows" },
  { name: "13 × 9 above both maxima", rows: "13", cols: "9", field: "rows" },
  { name: "2.5 × 1.5 non-integers", rows: "2.5", cols: "1.5", field: "rows" },
  { name: "both fields empty", rows: "", cols: "", field: "rows" },
  { name: "-1 × 3 negative rows", rows: "-1", cols: "3", field: "rows" },
  { name: "abc × 3 non-numeric rows", rows: "abc", cols: "3", field: "rows" },
  { name: "3 × 2.0 non-integer columns", rows: "3", cols: "2.0", field: "columns" },
  { name: "3 × 9 above column maximum", rows: "3", cols: "9", field: "columns" }
];

INVALID_CASES.forEach(function (testCase) {
  run("rejects " + testCase.name + " without inserting or saving", function () {
    const env = makeEnvironment();
    const ui = env.openModal();
    ui.rows.value = testCase.rows;
    ui.cols.value = testCase.cols;
    ui.apply.onclick();

    assertNothingInserted(env, testCase.name);
    check(env.modalHost.children.length > 0, testCase.name + ": the dialog must stay open");
    check(ui.error.textContent.trim().length > 0, testCase.name + ": an inline message must be visible");
    check(!ui.error.hasAttribute("hidden"), testCase.name + ": the message must not stay hidden");
    equal(ui.rows.value, testCase.rows, testCase.name + ": the row value must be preserved");
    equal(ui.cols.value, testCase.cols, testCase.name + ": the column value must be preserved");
    const expected = testCase.field === "columns" ? ui.cols : ui.rows;
    const other = testCase.field === "columns" ? ui.rows : ui.cols;
    equal(env.document.activeElement, expected, testCase.name + ": the first invalid field must be focused");
    equal(expected.getAttribute("aria-invalid"), "true", testCase.name + ": the invalid field must be marked");
    equal(other.getAttribute("aria-invalid"), "false", testCase.name + ": the valid field must not be marked");
  });
});

run("shows the integer bounds and the automatic header row", function () {
  const env = makeEnvironment();
  const ui = env.openModal();
  const bounds = env.document.getElementById("tbl-bounds");
  check(bounds, "the dialog must show the allowed bounds");
  check(/1–12/.test(bounds.textContent), "the bounds must state 1–12 rows");
  check(/1–8/.test(bounds.textContent), "the bounds must state 1–8 columns");
  check(/header/i.test(bounds.textContent), "the bounds must explain the extra header row");
  equal(ui.rows.getAttribute("min"), "1", "the row input keeps its minimum");
  equal(ui.rows.getAttribute("max"), "12", "the row input keeps its maximum");
  equal(ui.cols.getAttribute("min"), "1", "the column input keeps its minimum");
  equal(ui.cols.getAttribute("max"), "8", "the column input keeps its maximum");
});

[
  { rows: "3", cols: "4" },
  { rows: "1", cols: "1" },
  { rows: "12", cols: "8" }
].forEach(function (valid) {
  run("inserts exactly " + valid.rows + " × " + valid.cols + " body cells plus the header", function () {
    const env = makeEnvironment();
    const ui = env.openModal();
    ui.rows.value = valid.rows;
    ui.cols.value = valid.cols;
    ui.apply.onclick();

    const table = bodyTable(env.article);
    check(table, valid.rows + "×" + valid.cols + ": the table must be inserted");
    equal(env.modalHost.children.length, 0, valid.rows + "×" + valid.cols + ": the dialog must close");
    equal(env.saves.length, 1, valid.rows + "×" + valid.cols + ": the insertion must be saved once");

    const thead = table.children[0];
    const tbody = table.children[1];
    equal(thead.tagName, "THEAD", valid.rows + "×" + valid.cols + ": header section");
    equal(tbody.tagName, "TBODY", valid.rows + "×" + valid.cols + ": body section");
    equal(thead.children[0].children.length, Number(valid.cols), valid.rows + "×" + valid.cols + ": header cells");
    equal(tbody.children.length, Number(valid.rows), valid.rows + "×" + valid.cols + ": body rows");
    tbody.children.forEach(function (tr, index) {
      equal(tr.children.length, Number(valid.cols), valid.rows + "×" + valid.cols + ": body cells in row " + index);
    });
  });
});

run("the exported insertTable refuses any invalid dimension", function () {
  const env = makeEnvironment();
  equal(env.sandbox.DocsAuthoringCore.insertTable(0, 0), false, "0 × 0 must be refused");
  equal(env.sandbox.DocsAuthoringCore.insertTable(13, 9), false, "13 × 9 must be refused");
  equal(env.sandbox.DocsAuthoringCore.insertTable(2.5, 1.5), false, "2.5 × 1.5 must be refused");
  equal(env.sandbox.DocsAuthoringCore.insertTable("", ""), false, "empty dimensions must be refused");
  equal(env.sandbox.DocsAuthoringCore.insertTable(-1, 3), false, "negative rows must be refused");
  equal(env.sandbox.DocsAuthoringCore.insertTable(3, "x"), false, "non-numeric columns must be refused");
  assertNothingInserted(env, "direct insertTable");
});

run("a later valid submission clears the previous error", function () {
  const env = makeEnvironment();
  const ui = env.openModal();
  ui.rows.value = "0";
  ui.cols.value = "3";
  ui.apply.onclick();
  assertNothingInserted(env, "first invalid submission");
  check(ui.error.textContent.trim().length > 0, "the first error must be visible");

  ui.rows.value = "3";
  ui.cols.value = "4";
  ui.apply.onclick();
  check(bodyTable(env.article), "the corrected submission must insert a table");
  equal(env.saves.length, 1, "only the corrected submission may save");
});

console.log("issue #3870 docs insert table validation: " + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
