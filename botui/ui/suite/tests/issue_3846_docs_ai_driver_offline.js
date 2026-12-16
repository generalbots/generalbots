#!/usr/bin/env node
"use strict";

/*
 * #3846 — DocsEditor.AI.summarize/improve/simplify posted only {id, action},
 * so /api/docs/ai had no text or instruction and its guard skipped the model
 * call, returning provider guidance instead of a grounded answer.
 *
 * This offline Node/VM regression runs the shipped docs save module over the
 * mini DOM with a recording fetch stub and proves:
 *   1. every action sends the instruction plus the selected text;
 *   2. without a selection the current (possibly unsaved) body is the source;
 *   3. the live document id and revision scope the request, never a stale
 *      caller id or a previous document's text;
 *   4. an empty document is reported as missing input without any request.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3846_docs_ai_driver_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULE = fs.readFileSync(path.join(SUITE, "docs/modules/02_save.js"), "utf8");

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function makeArticle(document, docId, text) {
  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = docId;
  article.dataset.revision = "7";
  article.textContent = text;
  document.body.appendChild(article);
  return article;
}

function boot(options) {
  const opts = options || {};
  const document = createDocument();
  let active = makeArticle(
    document,
    opts.docId || "d1",
    opts.text === undefined ? "Alfa 42" : opts.text
  );
  let selectionText = opts.selectionText || "";

  const requests = [];
  const sandbox = {
    window: null,
    document,
    console,
    Date,
    JSON,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Math,
    Promise,
    Map,
    setTimeout() { return 0; },
    clearTimeout() {},
    docsT(key, fallback) { return fallback || key; },
    getActiveArticle() { return active; },
    getSelectionCharacterOffsets(article) {
      if (!selectionText) return { start: 0, end: 0 };
      const start = String(article.textContent || "").indexOf(selectionText);
      return { start: Math.max(0, start), end: Math.max(0, start) + selectionText.length };
    },
    getSelection() {
      if (!selectionText) return { rangeCount: 0, getRangeAt() { return null; } };
      return {
        rangeCount: 1,
        getRangeAt() {
          return {
            commonAncestorContainer: active.firstChild || active,
            toString() { return selectionText; }
          };
        }
      };
    },
    fetch(url, init) {
      requests.push({
        url,
        body: init && init.body ? JSON.parse(init.body) : null
      });
      return Promise.resolve({
        ok: true,
        status: 200,
        json() { return Promise.resolve({ response: "model result" }); }
      });
    }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.window.addEventListener = function () {};
  sandbox.addEventListener = sandbox.window.addEventListener;
  vm.createContext(sandbox);
  vm.runInContext(MODULE, sandbox, { filename: "02_save.js" });

  return {
    document,
    sandbox,
    driver: sandbox.DocumentAIDriver,
    requests,
    get article() { return active; },
    switchTo(docId, text, selected) {
      active = makeArticle(document, docId, text);
      selectionText = selected || "";
      return active;
    },
    setSelection(value) { selectionText = value || ""; },
    setActive(node) { active = node; }
  };
}

async function main() {
  /* 1. Each action carries the instruction and the selected passage. */
  for (const action of ["summarize", "improve", "simplify"]) {
    const run = boot({ selectionText: "Alfa 42" });
    const result = await run.driver[action]("d1");
    check(result === "model result", action + " returns the model text", result);
    check(run.requests.length === 1, action + " sends exactly one request");
    const body = run.requests[0].body;
    check(run.requests[0].url === "/api/docs/ai", action + " uses the AI endpoint");
    check(body && body.action === action, action + " keeps its action");
    check(body && body.selected_text === "Alfa 42", action + " sends the selection", body && body.selected_text);
    check(body && body.text === "Alfa 42", action + " sends text for the server guard", body && body.text);
    check(body && /summari[sz]e|improve|simplif|simply/i.test(String(body.prompt)), action + " sends a real instruction", body && body.prompt);
    check(body && body.prompt === body.command, action + " uses one instruction for both fields");
    check(body && body.id === "d1" && body.doc_id === "d1" && body.document_id === "d1",
      action + " scopes every id field to the live document");
    check(body && body.revision === "7", action + " carries the document revision");
    check(body && body.scope === "selection", action + " labels the selection scope");
    check(body && body.source && body.source.document_id === "d1" &&
      body.source.selection && body.source.selection.start === 0,
      action + " records the source range", JSON.stringify(body && body.source));
  }

  /* 2. No selection falls back to the current body and includes unsaved text. */
  {
    const run = boot({ text: "Alfa 42" });
    run.article.textContent = "Beta 99 just typed";
    const result = await run.driver.expand("d1", "Add two examples");
    check(result === "model result", "expand returns the model text");
    check(run.requests.length === 1, "expand sends exactly one request");
    const body = run.requests[0].body;
    check(body && body.text === "Beta 99 just typed",
      "expand sends the unsaved body text", body && body.text);
    check(body && body.selected_text === "Beta 99 just typed",
      "the body is the fallback source");
    check(body && body.scope === "document", "no selection is labelled document scope");
    check(body && body.prompt === "Add two examples", "a caller instruction replaces the default");
  }

  /* 3. Switching documents drops the old id and the old text. */
  {
    const run = boot({ selectionText: "Alfa 42" });
    run.switchTo("d2", "Gamma 7", "Gamma 7");
    await run.driver.summarize("d1");
    check(run.requests.length === 1, "the switched document sends one request");
    const body = run.requests[0].body;
    check(body && body.id === "d2" && body.doc_id === "d2" && body.document_id === "d2",
      "a stale caller id is never forwarded", JSON.stringify(body && body.id));
    check(body && body.selected_text === "Gamma 7",
      "the new selection is sent instead of the old passage", body && body.selected_text);
    check(run.requests[0].body && JSON.stringify(run.requests[0].body).indexOf("d1") === -1,
      "the previous id appears nowhere in the request");
    check(JSON.stringify(run.requests[0].body).indexOf("Alfa 42") === -1,
      "the previous document text appears nowhere in the request");
  }

  /* 4. An unset/'current' article id resolves to the open view, not "current". */
  {
    const run = boot({ text: "Epsilon 5" });
    run.switchTo("current", "Epsilon 5");
    const view = run.document.createElement("div");
    view.id = "doc-view";
    view.setAttribute("data-id", "d3");
    run.document.body.appendChild(view);
    await run.driver.summarize("current");
    const body = run.requests[0].body;
    check(body && body.id === "d3" && body.doc_id === "d3" && body.document_id === "d3",
      "'current' resolves to the live viewed document", JSON.stringify(body && body.id));
    check(JSON.stringify(body).indexOf("current") === -1,
      "the placeholder id is never forwarded");
  }

  /* 5. A selection outside the active article is not used as content. */
  {
    const run = boot({ text: "Delta 3", selectionText: "outside" });
    const outside = { rangeCount: 1, getRangeAt() { return { commonAncestorContainer: run.document.body, toString() { return "outside"; } }; } };
    run.sandbox.getSelection = function () { return outside; };
    await run.driver.improve("d1");
    const body = run.requests[0].body;
    check(body && body.text === "Delta 3", "a foreign selection falls back to the document", body && body.text);
    check(body && body.scope === "document", "a foreign selection is not labelled as this document's range");
  }

  /* 6. An empty document is missing input, not an unavailable provider. */
  {
    const run = boot({ text: "   " });
    const result = await run.driver.summarize("d1");
    check(run.requests.length === 0, "an empty document sends no request");
    check(/empty/i.test(result), "an empty document says the content is missing", result);
    check(!/configure an LLM|unavailable/i.test(result),
      "missing input is not reported as a provider failure", result);
  }

  console.log("\nissue #3846 docs AI driver: " + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

main().catch((error) => {
  console.error("issue #3846 docs AI driver crashed:", error);
  process.exit(1);
});
