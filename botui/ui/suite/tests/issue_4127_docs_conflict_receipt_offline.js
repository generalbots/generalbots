#!/usr/bin/env node
"use strict";

/*
 * #4127 — Docs kept the green "Saved / Written in place" receipt above the red
 * "another editor saved first" warning, and the warning itself was ellipsized
 * mid-word by the status bar's fixed 320 px single-line rule.
 *
 * This regression runs the shipped modules in a Node vm over the tiny DOM:
 *   - docs/modules/02_save.js        (status bar, conflict branch, save queue)
 *   - docs/modules/04_ui_a_layout.js (the generated editor CSS)
 *   - docs/docs-conflict-guard.js    (revision state and settlement)
 *   - js/office-save-outcome.js + js/office-save-notice.js (the green receipt)
 *
 * It proves three things:
 *   1. a conflict replaces the receipt instead of stacking above it;
 *   2. the conflict rule is full-width and wraps (readable at 1366x768 and
 *      1024x768; the old 320 px nowrap rule measured wider than its budget);
 *   3. a later successful write settles the conflict and restores one truthful
 *      green receipt naming the file that was just written.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4127_docs_conflict_receipt_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const SAVE = path.join(SUITE, "docs/modules/02_save.js");
const LAYOUT = path.join(SUITE, "docs/modules/04_ui_a_layout.js");
const GUARD = path.join(SUITE, "docs/docs-conflict-guard.js");
const MERGE = path.join(SUITE, "docs/docs-conflict-merge.js");
const SENDER = path.join(SUITE, "docs/modules/02a_save_conflict.js");
const OUTCOME = path.join(SUITE, "js/office-save-outcome.js");
const NOTICE = path.join(SUITE, "js/office-save-notice.js");
const HTML = path.join(SUITE, "docs/docs.html");

const DOC_ID = "doc-4127";
const CONFLICT_TEXT = "Another editor saved first — your draft is still kept";
const SAVED_TEXT = "All changes saved";
let passed = 0;

function check(condition, label, detail) {
  assert.ok(condition, label + (detail === undefined ? "" : " (" + detail + ")"));
  passed += 1;
}

function read(file) { return fs.readFileSync(file, "utf8"); }

function run(sandbox, file) {
  vm.runInContext(read(file), sandbox, { filename: file });
}

function boot() {
  const document = createDocument();

  // The shipped status bar shape: .docs-status-bar > span > .save-status.
  const bar = document.createElement("div");
  bar.className = "docs-status-bar";
  const barRow = document.createElement("span");
  bar.appendChild(barRow);
  const status = document.createElement("span");
  status.id = "saveStatus";
  status.className = "save-status";
  status.setAttribute("role", "status");
  status.setAttribute("aria-live", "polite");
  barRow.appendChild(status);
  document.body.appendChild(bar);

  // The receipt above the status bar, as docs.html renders it.
  const receipt = document.createElement("div");
  receipt.id = "officeSaveStatus";
  receipt.className = "gb-office-save";
  receipt.hidden = true;
  document.body.appendChild(receipt);

  const article = document.createElement("article");
  article.id = "doc-content";
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = DOC_ID;
  article.dataset.serverVersion = "1";
  article.dataset.serverBase = "1";
  article.innerHTML = "<p>owner base</p>";
  document.body.appendChild(article);

  const fetches = [];
  const drafts = [];
  const banners = [];
  let reply = null;

  const sandbox = {
    window: null,
    document,
    console: { log: console.log, warn: console.warn, error: console.error, debug() {} },
    Date, JSON, Object, Array, String, RegExp, Math, Number, Promise, Map, Error, isFinite,
    setTimeout() { return 0; },
    clearTimeout() {},
    SAVE_DEBOUNCE_MS: 1500,
    SAVE_OK_COLOR: "ok",
    SAVE_ERR_COLOR: "err",
    docsT(key, fallback) { return fallback || key; },
    getActiveArticle() { return article; },
    fetch(url, options) {
      fetches.push({ url, body: JSON.parse(options.body) });
      if (typeof reply === "function") return reply(fetches.length, fetches[fetches.length - 1]);
      return Promise.resolve({ status: 500, ok: false });
    }
  };
  sandbox.window = sandbox;
  sandbox.GBOfflineDraft = {
    save(key, content) { drafts.push([key, content]); return true; },
    clear(key) { drafts.push(["clear", key]); },
    showBanner(text) { banners.push(text); }
  };

  vm.createContext(sandbox);
  run(sandbox, OUTCOME);
  run(sandbox, NOTICE);
  run(sandbox, MERGE);
  run(sandbox, GUARD);
  run(sandbox, SENDER);
  run(sandbox, SAVE);
  run(sandbox, LAYOUT);

  return {
    sandbox, document, status, receipt, article, bar, fetches, drafts, banners,
    setReply(fn) { reply = fn; }
  };
}

function success(previousVersion, nextVersion) {
  return Promise.resolve({
    status: 200,
    ok: true,
    json() {
      return Promise.resolve({
        success: true,
        id: DOC_ID,
        previous_version: previousVersion,
        new_version: nextVersion,
        fidelity: "in_place",
        target: { path: "/docs/report.docx", in_place: true }
      });
    }
  });
}

// A resolution of the shipped CSS: what the browser would apply to #saveStatus.
function rule(css, selector) {
  const at = css.indexOf(selector);
  if (at === -1) return "";
  const open = css.indexOf("{", at);
  const close = css.indexOf("}", open);
  return open === -1 || close === -1 ? "" : css.slice(open + 1, close);
}

function declarations(body) {
  const out = {};
  String(body).split(";").forEach((part) => {
    const at = part.indexOf(":");
    if (at === -1) return;
    out[part.slice(0, at).trim()] = part.slice(at + 1).trim();
  });
  return out;
}

// 6.6 px per character approximates a 12 px UI font; the bar is 16 px padded
// on each side. Used only to show the fixed 320 px column was too narrow.
function textWidth(text) { return String(text).length * 6.6; }

async function firstSaveShowsReceipt(app) {
  app.setReply(() => success(1, 2));
  app.sandbox.scheduleSave(DOC_ID, "<p>owner base</p><p>first local words</p>");
  await app.sandbox.flushDocSave(DOC_ID);

  check(app.status.textContent === SAVED_TEXT,
    "a successful save reports the saved state", app.status.textContent);
  check(!app.status.hasAttribute("data-conflict"),
    "a normal save is not marked as a conflict");
  check(app.receipt.hidden === false, "the green receipt is visible after a save");
  check(app.receipt.textContent.indexOf("Saved") !== -1,
    "the receipt says the write succeeded", app.receipt.textContent);
  check(app.receipt.textContent.indexOf("/docs/report.docx") !== -1,
    "the receipt names the file it wrote", app.receipt.textContent);
  check(app.sandbox.DocsConflictGuard.state(DOC_ID).baseVersion === 2,
    "the accepted write advances the guard base");
  console.log("  first save -> " + JSON.stringify(app.status.textContent));
}

async function nextEditInvalidatesReceipt(app) {
  app.sandbox.scheduleSave(DOC_ID, "<p>owner base</p><p>first local words + two more</p>");
  check(app.receipt.hidden === true,
    "a new edit hides the previous write receipt");
  check(app.receipt.children.length === 0,
    "a new edit removes the previous receipt content");
  check(app.status.textContent === "Saving...",
    "a new edit shows one current status", app.status.textContent);
  console.log("  next edit -> receipt " + (app.receipt.hidden ? "hidden" : "visible"));
}

async function conflictReplacesReceipt(app) {
  app.setReply(() => success(3, 4));
  await app.sandbox.flushDocSave(DOC_ID);

  check(app.status.textContent === CONFLICT_TEXT,
    "the conflict warning is the current status", app.status.textContent);
  check(app.status.hasAttribute("data-conflict"),
    "the conflict warning is marked for the full-width rule");
  check(app.status.style.color === "err", "the conflict warning is an error colour");
  check(app.receipt.hidden === true,
    "the green receipt is hidden while the conflict is current");
  check(app.receipt.children.length === 0,
    "the green receipt content is gone instead of stacking above the warning");
  check(app.bar.textContent.indexOf("Saved") === -1,
    "no stale 'Saved' text remains in the status area", app.bar.textContent);
  check(app.bar.textContent.indexOf("/docs/report.docx") === -1,
    "no stale file location remains in the status area", app.bar.textContent);
  check(app.bar.textContent.indexOf(CONFLICT_TEXT) !== -1,
    "the status area shows the conflict instead");
  check(app.drafts.some((entry) => entry[0] === "docs:" + DOC_ID),
    "the conflicted draft is kept locally");
  console.log("  conflict -> " + JSON.stringify(app.status.textContent));
}

function conflictGeometry(app) {
  app.sandbox.injectEditorStyles();
  const style = app.document.getElementById("docs-editor-styles");
  check(!!style, "the editor CSS is injected before the status bar renders");
  const css = style.textContent;

  const compact = declarations(rule(css, ".save-status{"));
  check(compact["white-space"] === "nowrap",
    "the compact status stays on one line", JSON.stringify(compact));
  check(compact["max-width"] === "320px",
    "the compact status keeps its 320 px column", JSON.stringify(compact));

  const conflict = declarations(rule(css, ".save-status[data-conflict]{"));
  check(conflict["white-space"] === "normal",
    "the conflict warning wraps instead of ellipsizing", JSON.stringify(conflict));
  check(conflict["text-overflow"] === "clip",
    "the conflict warning is not clipped", JSON.stringify(conflict));
  check(conflict["max-width"] === "100%",
    "the conflict warning takes the full status-bar width", JSON.stringify(conflict));
  check(conflict["overflow-wrap"] === "anywhere",
    "a long pt-BR warning breaks anywhere instead of running off the bar",
    JSON.stringify(conflict));

  const bar = declarations(rule(css, ".docs-status-bar{"));
  check(bar["flex-wrap"] === "wrap", "the status bar wraps onto extra lines", JSON.stringify(bar));
  check(bar["flex"] === "0 0 auto", "the status bar keeps its height", JSON.stringify(bar));
  check(declarations(rule(css, "#docs-app .gb-office-save{"))["flex"] === "0 0 auto",
    "the receipt keeps its height above the status bar");

  const needed = textWidth(CONFLICT_TEXT);
  check(needed > 320,
    "the warning is wider than the old 320 px column, so it used to clip",
    Math.round(needed) + "px");
  [1366, 1024].forEach((viewport) => {
    const available = viewport - 32;
    check(needed <= available,
      "the full warning fits across " + viewport + " px once the bar is full width",
      Math.round(needed) + "px <= " + available + "px");
  });

  const html = read(HTML);
  check(/id="saveStatus"[^>]*role="status"[^>]*aria-live="polite"/.test(html),
    "the status region keeps role=status and aria-live=polite");
  check(/id="officeSaveStatus"[^>]*role="status"/.test(html),
    "the receipt region is a status region too");
  console.log("  geometry -> conflict " + Math.round(needed) + "px, compact max 320px");
}

async function resolutionRestoresTruthfulReceipt(app) {
  app.sandbox.scheduleSave(DOC_ID, "<p>owner base</p><p>first local words + two more + resolved</p>");
  check(!app.status.hasAttribute("data-conflict"),
    "the next write drops the conflict-only layout");
  check(app.receipt.hidden === true, "the receipt stays gone until the write lands");

  app.setReply(() => success(4, 5));
  await app.sandbox.flushDocSave(DOC_ID);

  check(app.status.textContent === SAVED_TEXT,
    "the resolved write reports the saved state", app.status.textContent);
  check(!app.status.hasAttribute("data-conflict"),
    "the resolved write is not left marked as a conflict");
  check(app.sandbox.DocsConflictGuard.pending(DOC_ID).length === 0,
    "the conflict is settled, not left pending forever");
  check(app.sandbox.DocsConflictGuard.status(DOC_ID) === "",
    "the guard no longer reports a conflict after the write lands");
  check(app.receipt.hidden === false, "one truthful receipt is visible after resolution");
  check(app.receipt.textContent.indexOf("Saved") !== -1,
    "the restored receipt reports the successful write", app.receipt.textContent);
  check(app.receipt.textContent.indexOf("/docs/report.docx") !== -1,
    "the restored receipt names the current file", app.receipt.textContent);
  check(app.drafts.some((entry) => entry[0] === "clear"),
    "the stored conflict draft is cleared once the write lands");
  check(app.fetches[app.fetches.length - 1].body.expected_version === 4,
    "the resolving write is based on the revision the server named",
    JSON.stringify(app.fetches[app.fetches.length - 1].body));
  console.log("  resolution -> " + JSON.stringify(app.status.textContent));
}

(async () => {
  const app = boot();
  await firstSaveShowsReceipt(app);
  await nextEditInvalidatesReceipt(app);
  await conflictReplacesReceipt(app);
  conflictGeometry(app);
  await resolutionRestoresTruthfulReceipt(app);
  console.log("issue #4127 docs conflict receipt: " + passed + " checks passed, 0 failed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
