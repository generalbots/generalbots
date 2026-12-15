#!/usr/bin/env node
"use strict";

/*
 * #3897 — reopening Page layout reset a Letter landscape sheet to A4 portrait.
 *
 * The dialog was built from A4/portrait/96 literals, so a reopened dialog
 * pre-filled those values and an unchanged Apply wrote them over the document.
 * The page settings now live on the article (dataset + geometry) and travel
 * through the saved body as a hidden marker.
 *
 * Runs the shipped 04_ui_a_page_settings.js and 04_ui_a_layout.js over the
 * shared mini DOM. No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3897_docs_page_layout_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const LOCALES = path.resolve(SUITE, "..", "..", "..", "botlib", "locales");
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
  const guides = { ticks: 0 };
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
    docsT: function (key, fallback) {
      return fallback == null ? key : fallback;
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
  const renderGuides = sandbox.renderPageGuides;
  sandbox.renderPageGuides = function (article, measuredHeight) {
    guides.ticks += 1;
    if (typeof renderGuides === "function") renderGuides(article, measuredHeight);
  };

  function makeArticle(html, docId) {
    const article = document.createElement("article");
    article.className = "docs-doc-view";
    article.setAttribute("contenteditable", "true");
    article.setAttribute("data-doc-id", docId || "doc-3897");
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
    guides: guides,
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

/* 1. #3897 reproduction: first Apply at Letter/landscape/24, reopen, Apply
 * unchanged. The second Apply must not touch the document or save. */
function testReopenApplyIdentical() {
  const env = boot();
  const article = env.open(env.makeArticle());
  dialog(env);
  equal(field(env.document, "pl-size").value, "a4", "a fresh document opens at A4");
  equal(field(env.document, "pl-orient").value, "portrait", "a fresh document opens at portrait");
  equal(field(env.document, "pl-margins").value, "96", "a fresh document opens at the 96 px default");

  setFields(env, "letter", "landscape", "24");
  env.sandbox.applyPageLayout();
  equal(env.saves.length, 1, "a real change saves once");
  equal(env.saves[0].id, "doc-3897", "the save carries the article id");
  check(env.saves[0].body.indexOf("docs-page-setup") !== -1,
    "the saved body carries the page setup marker");
  check(env.saves[0].body.indexOf("<p>Test</p>") !== -1,
    "the saved body still carries the content", env.saves[0].body);
  equal(article.style.width, "1056px", "Letter landscape width");
  equal(article.style.minHeight, "816px", "Letter landscape height");
  equal(article.style.padding, "24px", "custom margin applied");

  dialog(env);
  equal(field(env.document, "pl-size").value, "letter", "reopened dialog reads Letter");
  equal(field(env.document, "pl-orient").value, "landscape", "reopened dialog reads landscape");
  equal(field(env.document, "pl-margins").value, "24", "reopened dialog reads the 24 px margin");

  const before = geometry(article);
  const savesBefore = env.saves.length;
  env.sandbox.applyPageLayout();
  equal(env.saves.length, savesBefore, "unchanged Apply creates no save");
  check(JSON.stringify(geometry(article)) === JSON.stringify(before),
    "unchanged Apply leaves the geometry alone", geometry(article));
  equal(env.document.getElementById("docs-modal-container").innerHTML, "",
    "Apply closes the dialog");
}

/* 2. Every paper/orientation combination round-trips through the dialog with a
 * custom margin, and an unchanged Apply stays silent. */
function testAllCombinations() {
  const combos = [
    { size: "a4", orientation: "portrait", width: "794px", height: "1123px" },
    { size: "a4", orientation: "landscape", width: "1123px", height: "794px" },
    { size: "letter", orientation: "portrait", width: "816px", height: "1056px" },
    { size: "letter", orientation: "landscape", width: "1056px", height: "816px" }
  ];
  combos.forEach(function (combo) {
    const label = combo.size + "/" + combo.orientation;
    const env = boot();
    const article = env.open(env.makeArticle());
    dialog(env);
    setFields(env, combo.size, combo.orientation, "40");
    env.sandbox.applyPageLayout();
    equal(article.style.width, combo.width, label + " width");
    equal(article.style.minHeight, combo.height, label + " height");
    equal(article.style.padding, "40px", label + " margin");

    const saves = env.saves.length;
    dialog(env);
    equal(field(env.document, "pl-size").value, combo.size, label + " reopens on its size");
    equal(field(env.document, "pl-orient").value, combo.orientation, label + " reopens on its orientation");
    equal(field(env.document, "pl-margins").value, "40", label + " reopens on its margin");
    env.sandbox.applyPageLayout();
    equal(env.saves.length, saves, label + " unchanged Apply is not an edit");
  });
}

/* 3. A real change survives save and reload: the saved body's marker restores
 * the paper before the page guides are measured. */
function testChangePersistsAcrossReload() {
  const env = boot();
  const article = env.open(env.makeArticle());
  dialog(env);
  setFields(env, "letter", "landscape", "24");
  env.sandbox.applyPageLayout();
  const saved = env.saves[0].body;

  const reloaded = env.open(env.makeArticle(saved));
  check(reloaded.querySelectorAll(".docs-page-setup").length === 1,
    "the loaded body carries one page setup marker");
  env.sandbox.docsAfterContentLoad(reloaded);
  equal(reloaded.dataset.pageSize, "letter", "reload restores Letter");
  equal(reloaded.dataset.pageOrient, "landscape", "reload restores landscape");
  equal(reloaded.dataset.pageMarginPx, "24", "reload restores the 24 px margin");
  equal(reloaded.style.width, "1056px", "reload restores the page width");
  equal(reloaded.querySelector("p").textContent, "Test", "reload keeps the content text");
  equal(reloaded.querySelectorAll(".docs-page-setup").length, 1,
    "reload normalizes to exactly one marker");

  const saves = env.saves.length;
  dialog(env);
  equal(field(env.document, "pl-size").value, "letter", "dialog reads the restored size");
  equal(field(env.document, "pl-orient").value, "landscape", "dialog reads the restored orientation");
  equal(field(env.document, "pl-margins").value, "24", "dialog reads the restored margin");
  env.sandbox.applyPageLayout();
  equal(env.saves.length, saves, "unchanged Apply after reload is not an edit");
}

/* 4. Validation: unknown size/orientation and a bad margin keep the dialog
 * open with a message and never write or save. */
function testValidation() {
  const env = boot();
  const article = env.open(env.makeArticle());
  dialog(env);
  const before = geometry(article);

  setFields(env, "legal", "portrait", "96");
  env.sandbox.applyPageLayout();
  const error = env.document.getElementById("pl-error");
  equal(error.hidden, false, "an unknown paper size shows the error region");
  check(String(error.textContent).length > 0, "the paper size error has text");
  equal(env.saves.length, 0, "an invalid paper size saves nothing");
  check(JSON.stringify(geometry(article)) === JSON.stringify(before),
    "an invalid paper size changes no geometry");

  setFields(env, "a4", "diagonal", "96");
  env.sandbox.applyPageLayout();
  equal(error.hidden, false, "an unknown orientation shows the error region");
  equal(env.saves.length, 0, "an invalid orientation saves nothing");

  ["", "-4", "abc", "501", "24.5"].forEach(function (margin) {
    setFields(env, "a4", "portrait", margin);
    env.sandbox.applyPageLayout();
    equal(env.saves.length, 0, "margin " + JSON.stringify(margin) + " is rejected");
    check(JSON.stringify(geometry(article)) === JSON.stringify(before),
      "margin " + JSON.stringify(margin) + " changes no geometry");
  });

  setFields(env, "a4", "portrait", "0");
  env.sandbox.applyPageLayout();
  equal(env.saves.length, 1, "the lower bound 0 px is accepted");
  dialog(env);
  // #3898 — the upper bound is the page-aware limit (A4 portrait: 396), not
  // the stored 0..500 format ceiling.
  setFields(env, "a4", "portrait", "396");
  env.sandbox.applyPageLayout();
  equal(env.saves.length, 2, "the page-aware upper bound 396 px is accepted");
}

/* 5. Close cancels pending fields; Apply never writes into another document. */
function testCloseAndOwnership() {
  const env = boot();
  const article = env.open(env.makeArticle());
  dialog(env);
  setFields(env, "letter", "landscape", "24");
  env.sandbox.closePageLayoutDialog();
  equal(env.saves.length, 0, "Close saves nothing");
  check(!article.style.width, "Close leaves the article geometry alone", article.style.width);

  dialog(env);
  setFields(env, "letter", "landscape", "24");
  const other = env.makeArticle("<p>Other</p>", "doc-other");
  env.open(other);
  env.sandbox.applyPageLayout();
  equal(env.saves.length, 0, "Apply after a document switch saves nothing");
  equal(other.dataset.pageSize, undefined, "Apply does not touch the new document");
  check(!other.style.width, "Apply does not change the new document geometry", other.style.width);
}

/* 6. Every locale catalog carries the new dialog keys (i18n rule). */
function testLocaleParity() {
  const keys = [
    "docs-layout-dialog-title", "docs-layout-margins", "docs-layout-apply",
    "docs-layout-invalid-size", "docs-layout-invalid-orientation", "docs-layout-invalid-margin"
  ];
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach(function (locale) {
    const file = path.join(LOCALES, locale, "docs-layout.ftl");
    const text = fs.readFileSync(file, "utf8");
    keys.forEach(function (key) {
      check(new RegExp("^" + key + " = .+$", "m").test(text), locale + " has " + key);
    });
  });
  const pt = fs.readFileSync(path.join(LOCALES, "pt-BR", "docs-layout.ftl"), "utf8");
  check(/^docs-layout-paper = Tamanho do papel$/m.test(pt), "pt-BR keeps 'Tamanho do papel'");
  check(/^docs-layout-orientation = Orientação$/m.test(pt), "pt-BR keeps 'Orientação'");
  check(/^docs-layout-margins = Margens$/m.test(pt), "pt-BR has 'Margens'");
}

function main() {
  testReopenApplyIdentical();
  testAllCombinations();
  testChangePersistsAcrossReload();
  testValidation();
  testCloseAndOwnership();
  testLocaleParity();
  console.log("issue_3897_docs_page_layout_offline: " + passed + " passed, " + failed + " failed");
  if (failed) console.log(failures.join("\n"));
  process.exit(failed === 0 ? 0 : 1);
}

main();
