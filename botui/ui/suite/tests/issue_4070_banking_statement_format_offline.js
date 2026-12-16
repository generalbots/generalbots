#!/usr/bin/env node
"use strict";

/*
 * #4070 — a plain-text statement was downloaded as a .pdf because the UI
 * forced a .pdf suffix and requested format=pdf. Loads the shipped
 * banking/modules/04_pix_statements.js and asserts the downloaded name follows
 * the response content type / Content-Disposition and that New statement asks
 * for the supported text format.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_4070_banking_statement_format_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULE = path.resolve(__dirname, "../banking/modules/04_pix_statements.js");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function boot() {
  const elements = {};
  const toasts = [];
  const requests = [];
  let downloaded = null;
  const document = {
    body: { appendChild() {} },
    getElementById(id) {
      if (!elements[id]) {
        elements[id] = {
          id, value: "", textContent: "", innerHTML: "", style: {},
          hidden: false, disabled: false, focus() {},
        };
      }
      return elements[id];
    },
    createElement(tag) {
      const node = {
        tagName: String(tag).toUpperCase(), href: "", download: "",
        click() { downloaded = { download: this.download, href: this.href }; },
        remove() {},
      };
      return node;
    },
  };
  const app = {
    state: {
      accounts: [{ id: "acc-1", bank: "General Bank", account_number: "12345-6" }],
    },
    esc(value) { return String(value == null ? "" : value); },
    fmtBRL(value) { return "R$ " + value; },
    fmtDate(value) { return String(value || ""); },
    authHeaders(extra) { return Object.assign({}, extra || {}); },
    toast(message) { toasts.push(message); },
    async ensureAccounts() { return this.state.accounts; },
    closeModal() {},
    loadStatements() {},
    api() { return Promise.resolve({}); },
    renderPix() {},
  };
  const sandbox = {
    window: { BankingApp: app },
    document,
    URL: { createObjectURL() { return "blob:statement"; }, revokeObjectURL() {} },
    Blob,
    console,
    setTimeout,
    clearTimeout,
    fetch: async function (url, init) {
      requests.push({ url: String(url), method: (init && init.method) || "GET", body: init && init.body });
      const response = boot.nextResponse;
      return {
        ok: response.ok !== false,
        status: response.status || 200,
        headers: { get(name) { return response.headers[name.toLowerCase()] || null; } },
        blob: async function () { return new Blob(["GENERALBOTS STATEMENT"], { type: response.headers["content-type"] || "text/plain" }); },
        json: async function () { return { id: "statement-new" }; },
      };
    },
  };
  sandbox.window.document = document;
  sandbox.window.gbT = function (key, fallback) { return fallback; };
  sandbox.gbT = sandbox.window.gbT;
  sandbox.window.URL = sandbox.URL;
  sandbox.window.Blob = Blob;
  sandbox.window.fetch = sandbox.fetch;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(MODULE, "utf8"), sandbox, { filename: MODULE });
  document.getElementById("statementAccount");
  document.getElementById("statementPeriod");
  return {
    app, elements, toasts, requests,
    setResponse(response) { boot.nextResponse = response; },
    downloaded() { return downloaded; },
  };
}

(async () => {
  // 1. A text/plain response with an explicit .txt filename keeps the name.
  let run = boot();
  run.setResponse({ headers: { "content-type": "text/plain; charset=utf-8", "content-disposition": 'attachment; filename="statement-fixture.txt"' } });
  await run.app.downloadStatement("s1");
  check(run.downloaded().download === "statement-fixture.txt",
    "text/plain statement keeps the server .txt name (got " + run.downloaded().download + ")");

  // 2. No filename header: the extension follows the content type, not a blind .pdf.
  run = boot();
  run.setResponse({ headers: { "content-type": "text/plain" } });
  await run.app.downloadStatement("s2");
  check(run.downloaded().download === "statement-s2.txt",
    "plain text without a filename becomes .txt (got " + run.downloaded().download + ")");

  // 3. A stale .pdf header on text/plain is corrected.
  run = boot();
  run.setResponse({ headers: { "content-type": "text/plain", "content-disposition": "attachment; filename=wrong.pdf" } });
  await run.app.downloadStatement("s3");
  check(run.downloaded().download === "statement-s3.txt",
    "a .pdf name on a text body is corrected (got " + run.downloaded().download + ")");

  // 4. Real PDF responses keep .pdf.
  run = boot();
  run.setResponse({ headers: { "content-type": "application/pdf" } });
  await run.app.downloadStatement("s4");
  check(run.downloaded().download === "statement-s4.pdf",
    "application/pdf downloads as .pdf (got " + run.downloaded().download + ")");

  // 5. New statement requests the supported text format.
  run = boot();
  run.elements.statementAccount.value = "acc-1";
  run.elements.statementPeriod.value = "2026-08";
  run.app.submitStatement({ preventDefault() {} });
  await new Promise((resolve) => setTimeout(resolve, 0));
  const post = run.requests.find((request) => request.method === "POST" && request.url === "/api/banking/statements");
  check(Boolean(post), "New statement POSTs /api/banking/statements");
  check(JSON.parse(post.body).format === "txt", "New statement asks for the supported txt format");
  check(JSON.parse(post.body).account_id === "acc-1" && JSON.parse(post.body).period === "2026-08",
    "account and period are submitted");

  console.log("issue_4070_banking_statement_format: " + passed + " checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
