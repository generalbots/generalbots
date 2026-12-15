#!/usr/bin/env node
"use strict";

/*
 * #3898 — Page layout turned a zero margin into 96 px and accepted margins
 * wider than the page.
 *
 * #3897 moved the dialog onto the document's real settings, so zero is no
 * longer a "missing" value. What remained was the stored 0..500 ceiling being
 * used as the Apply bound: on A4 portrait (794 x 1123) a margin of 397 px or
 * more leaves no text area (2 * 397 = 794), yet Apply accepted it.
 *
 * Runs the shipped 04_ui_a_page_settings.js and 04_ui_a_layout.js over the
 * shared mini DOM. No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3898_docs_page_margin_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "docs", "modules");

let passed = 0;
let failed = 0;
const failures = [];

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  failures.push(label + (detail === undefined ? "" : " :: " + JSON.stringify(detail)));
  console.log("FAIL: " + label + (detail === undefined ? "" : " :: " + JSON.stringify(detail)));
}
function equal(actual, expected, label) {
  check(actual === expected, label, { actual: actual, expected: expected });
}
function readModule(name) {
  return fs.readFileSync(path.join(MODULES, name), "utf8");
}

function boot() {
  const document = createDocument();
  const editorHost = document.createElement("div");
  editorHost.id = "docs-content";
  document.body.appendChild(editorHost);
  const modalHost = document.createElement("div");
  modalHost.id = "docs-modal-container";
  document.body.appendChild(modalHost);

  const saves = [];
  let active = null;

  const sandbox = {
    console: console,
    Date: Date,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    RegExp: RegExp,
    Math: Math,
    Number: Number,
    Promise: Promise,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    document: document,
    docsT: function (key, fallback, params) {
      let text = fallback == null ? key : String(fallback);
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.split("$" + name).join(String(params[name]));
        });
      }
      return text;
    },
    getComputedStyle: function () {
      return { position: "relative" };
    },
    getActiveArticle: function () {
      return active;
    },
    scheduleSave: function (id, body) {
      saves.push({ id: id, body: body });
    }
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  ["04_ui_a_page_settings.js", "04_ui_a_layout.js"].forEach(function (name) {
    vm.runInContext(readModule(name), context, { filename: name });
  });

  function makeArticle(html, docId) {
    const article = document.createElement("article");
    article.className = "docs-doc-view";
    article.setAttribute("contenteditable", "true");
    article.setAttribute("data-doc-id", docId || "doc-3898");
    article.innerHTML = html == null ? "<p>Test</p>" : html;
    return article;
  }
  function open(article) {
    if (active && active.parentNode) active.parentNode.removeChild(active);
    editorHost.appendChild(article);
    active = article;
    return article;
  }

  return {
    document: document,
    sandbox: sandbox,
    saves: saves,
    makeArticle: makeArticle,
    open: open,
    active: function () { return active; }
  };
}

function field(document, id) {
  return document.getElementById(id);
}
function setFields(env, size, orientation, marginPx) {
  field(env.document, "pl-size").value = size;
  field(env.document, "pl-orient").value = orientation;
  field(env.document, "pl-margins").value = marginPx;
}
function dialog(env) {
  env.sandbox.openPageLayoutModal();
}
function geometry(article) {
  return {
    width: article.style.width,
    height: article.style.minHeight,
    padding: article.style.padding
  };
}
function validA4PortraitLimit(env) {
  return env.sandbox.docsPageMarginLimit({ size: "a4", orientation: "portrait", marginPx: 0 });
}

/* 1. An explicit zero is a value. Apply keeps it, the saved body carries it,
 * and a reload restores 0 instead of the 96 px default. */
function testZeroMarginIsPreserved() {
  const env = boot();
  const article = env.open(env.makeArticle());
  dialog(env);
  equal(field(env.document, "pl-margins").value, "96", "a fresh document opens at 96 px");

  setFields(env, "a4", "portrait", "0");
  equal(field(env.document, "pl-error").hidden, true, "zero raises no validation error");
  env.sandbox.applyPageLayout();
  equal(article.style.padding, "0px", "zero stays zero on the article");
  equal(article.dataset.pageMarginPx, "0", "zero is stored as 0 in the dataset");
  equal(env.saves.length, 1, "zero is a real change and saves once");

  const saved = env.saves[0].body;
  check(saved.indexOf('data-page-margin="0"') !== -1,
    "the saved marker carries margin 0", saved.slice(0, 160));

  dialog(env);
  equal(field(env.document, "pl-margins").value, "0", "reopening the dialog keeps 0");

  const reloaded = env.open(env.makeArticle(saved));
  env.sandbox.docsAfterContentLoad(reloaded);
  equal(reloaded.style.padding, "0px", "reload restores the zero margin");
  equal(reloaded.dataset.pageMarginPx, "0", "reload keeps the stored 0");
  dialog(env);
  equal(field(env.document, "pl-margins").value, "0", "the reloaded dialog still reads 0");
}

/* 2. A margin that reaches half of the shorter side is refused before any
 * style changes; twice the limit equals the shorter side exactly. */
function testPageWidthOverflowIsRejected() {
  const env = boot();
  const article = env.open(env.makeArticle());
  dialog(env);
  const before = geometry(article);
  const limit = validA4PortraitLimit(env);
  equal(limit, 396, "A4 portrait allows at most 396 px");
  equal(field(env.document, "pl-margins").getAttribute("max"), "396",
    "the field advertises the page-aware ceiling");

  // 2 * 397 = 794 = A4 portrait width: rejected. 408 on Letter portrait is the
  // same equality on the other paper size.
  ["397", "408", "500", "1000"].forEach(function (margin) {
    setFields(env, "a4", "portrait", margin);
    env.sandbox.applyPageLayout();
    const error = field(env.document, "pl-error");
    equal(error.hidden, false, "margin " + margin + " shows a visible reason");
    check(String(error.textContent).length > 0, "margin " + margin + " has explanation text");
    equal(field(env.document, "pl-margins").getAttribute("aria-invalid"), "true",
      "margin " + margin + " marks the field invalid");
    equal(env.saves.length, 0, "margin " + margin + " queues no save");
    check(JSON.stringify(geometry(article)) === JSON.stringify(before),
      "margin " + margin + " leaves the page untouched", geometry(article));
    check(env.document.getElementById("docs-modal-container").innerHTML !== "",
      "margin " + margin + " keeps the dialog open");
  });

  setFields(env, "a4", "portrait", "397");
  env.sandbox.applyPageLayout();
  check(field(env.document, "pl-error").textContent.indexOf("396") !== -1,
    "the reason names the page-aware maximum",
    field(env.document, "pl-error").textContent);

  setFields(env, "letter", "portrait", "408");
  env.sandbox.applyPageLayout();
  check(field(env.document, "pl-error").textContent.indexOf("407") !== -1,
    "Letter portrait refuses 408 and names 407",
    field(env.document, "pl-error").textContent);

  setFields(env, "a4", "portrait", "396");
  env.sandbox.applyPageLayout();
  equal(env.saves.length, 1, "the page-aware limit 396 is accepted");
  equal(article.style.padding, "396px", "the accepted limit reaches the article");
}

/* 3. Blank, negative and fractional entries are still refused with a reason
 * and no queued save. */
function testInvalidShapesAreRejected() {
  const env = boot();
  const article = env.open(env.makeArticle());
  dialog(env);
  const before = geometry(article);

  ["", "-5", "24.5"].forEach(function (margin) {
    setFields(env, "letter", "landscape", margin);
    env.sandbox.applyPageLayout();
    equal(field(env.document, "pl-error").hidden, false,
      "margin " + JSON.stringify(margin) + " shows the error region");
    equal(field(env.document, "pl-margins").getAttribute("aria-invalid"), "true",
      "margin " + JSON.stringify(margin) + " marks the field");
    equal(env.saves.length, 0, "margin " + JSON.stringify(margin) + " saves nothing");
    equal(article.style.padding, before.padding,
      "margin " + JSON.stringify(margin) + " keeps the previous padding");
  });
}

/* 4. A normal change applies, saves once and survives a reload. */
function testNormalMarginPersists() {
  const env = boot();
  const article = env.open(env.makeArticle());
  dialog(env);
  setFields(env, "letter", "landscape", "40");
  env.sandbox.applyPageLayout();
  equal(article.style.padding, "40px", "a normal margin is applied");
  equal(article.style.width, "1056px", "Letter landscape keeps its width");
  equal(article.style.minHeight, "816px", "Letter landscape keeps its height");
  equal(env.saves.length, 1, "a normal change saves once");

  const reloaded = env.open(env.makeArticle(env.saves[0].body));
  env.sandbox.docsAfterContentLoad(reloaded);
  equal(reloaded.style.padding, "40px", "reload restores the normal margin");
  equal(reloaded.dataset.pageMarginPx, "40", "reload keeps the stored margin");
  dialog(env);
  equal(field(env.document, "pl-margins").value, "40", "the dialog reads the restored margin");
  const saves = env.saves.length;
  env.sandbox.applyPageLayout();
  equal(env.saves.length, saves, "unchanged Apply after reload is not an edit");
}

function main() {
  testZeroMarginIsPreserved();
  testPageWidthOverflowIsRejected();
  testInvalidShapesAreRejected();
  testNormalMarginPersists();
  console.log("issue_3898_docs_page_margin_offline: " + passed + " passed, " + failed + " failed");
  if (failed) console.log(failures.join("\n"));
  process.exit(failed === 0 ? 0 : 1);
}

main();
