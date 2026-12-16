#!/usr/bin/env node
"use strict";

/*
 * #4065 — the CSV importer split on commas and stripped quotes, so a company
 * name with a comma shifted the columns and lost literal quotation marks.
 * Loads the shipped database/modules/04_actions.js and runs processImport with
 * a CRLF fixture produced in the exporter's own quoted format.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_4065_database_csv_roundtrip_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULE = path.resolve(__dirname, "../database/modules/04_actions.js");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function boot(csv, holdFirst) {
  const posted = [];
  let releaseFirst = null;
  const elements = {
    "db-import-file": { files: [{ name: "fixture.csv", size: csv.length, lastModified: 1 }] },
    "db-import-status": { textContent: "" },
  };
  const document = {
    getElementById(id) { return elements[id] || (elements[id] = { style: {}, textContent: "" }); },
    querySelector(selector) {
      if (selector === ".db-import-run") return { disabled: false, textContent: "Import" };
      return null;
    },
    querySelectorAll() { return []; },
  };
  const DB = {
    API: "/api/database",
    columns: [{ name: "id" }, { name: "company" }, { name: "city" }],
    importJob: {
      table: "companies", accepted: 0, failed: 0, uncertain: 0, pending: 0,
      total: 0, rows: null, completed: false, canceled: false, running: false,
    },
    currentTable: "companies",
    fetchJson: function (url, init) {
      posted.push({ url, body: JSON.parse(init.body) });
      if (holdFirst && posted.length === 1) {
        return new Promise((resolve) => { releaseFirst = () => resolve({ ok: true }); });
      }
      return Promise.resolve({ ok: true });
    },
    loadTableData() {},
    renderTableList() {},
    tables: [],
  };
  const window = {
    DB,
    gbT(key, fallback, params) {
      return String(fallback == null ? key : fallback).replace(/\{(\w+)\}/g, (m, name) =>
        params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : m);
    },
  };
  class FileReaderStub {
    readAsText() {
      const self = this;
      setTimeout(function () { self.onload({ target: { result: csv } }); }, 0);
    }
  }
  const sandbox = {
    window, document, DB, console, setTimeout, clearTimeout,
    FileReader: FileReaderStub,
    JSON, Object, String, Array, Error, RegExp, Number, encodeURIComponent,
  };
  sandbox.window.FileReader = FileReaderStub;
  sandbox.window.document = document;
  sandbox.window.DB = DB;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(MODULE, "utf8"), sandbox, { filename: MODULE });
  return { app: sandbox.window.DBApp, DB, posted, elements, release: () => releaseFirst && releaseFirst() };
}

(async () => {
  // The exporter's own format: CRLF, a comma inside quotes, doubled quotes.
  const csv = 'id,company,city\r\n' +
    '1,"Acme, Inc.","São Paulo"\r\n' +
    '2,"Quotes ""A""","Rio"\r\n';
  let run = boot(csv);
  await run.app.processImport();
  await new Promise((resolve) => setTimeout(resolve, 20));

  check(run.posted.length === 2, "two data rows were submitted (got " + run.posted.length + ")");
  check(run.posted[0].body.company === "Acme, Inc.",
    "a quoted comma stays inside company (got " + JSON.stringify(run.posted[0] && run.posted[0].body) + ")");
  check(run.posted[0].body.city === "São Paulo", "the city column did not shift");
  check(run.posted[1].body.company === 'Quotes "A"',
    "doubled quotes become one literal quote (got " + JSON.stringify(run.posted[1] && run.posted[1].body) + ")");
  check(run.posted.every((row) => Object.keys(row.body).length === 3),
    "every submitted row has exactly the three header columns");
  check(run.elements["db-import-status"].textContent.includes("Imported 2 rows"),
    "success reports two imported rows (got " + run.elements["db-import-status"].textContent + ")");

  // Validation: a short row must stop the import before any write.
  run = boot('id,company,city\r\n1,"Acme, Inc."\r\n');
  await run.app.processImport();
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(run.posted.length === 0, "a malformed row submits nothing");
  check(/2 columns; expected 3/.test(run.elements["db-import-status"].textContent),
    "the validation error names the column mismatch (got " + run.elements["db-import-status"].textContent + ")");

  // #4067 — a second Import click while the first batch is in flight must not
  // start a second writer for the same file.
  const twoRows = 'id,company,city\r\n1,"Acme, Inc.","São Paulo"\r\n2,"Quotes ""A""","Rio"\r\n';
  run = boot(twoRows, true);
  const firstImport = run.app.processImport();
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(run.posted.length === 1, "the first row request is in flight");
  await run.app.processImport();
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(run.posted.length === 1, "a second Import click adds no writer while the job is running");
  run.release();
  await firstImport;
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(run.posted.length === 2, "the batch completes with two attempts, not four (got " + run.posted.length + ")");
  check(run.posted.every((row) => row.url.includes("/table/companies/row")),
    "every attempt still targets the job's own table");

  // #4063 — cancelling and switching tables must not redirect later rows.
  const threeRows = 'id,company,city\r\n1,"A1","X"\r\n2,"A2","Y"\r\n3,"A3","Z"\r\n';
  run = boot(threeRows, true);
  const alphaImport = run.app.processImport();
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(run.posted.length === 1 && run.posted[0].url.includes("/table/companies/row"),
    "the first row targets Alpha");
  run.app.hideImportModal();
  run.DB.currentTable = "Beta";
  run.release();
  await alphaImport;
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(run.posted.length === 1, "cancel stops the remaining rows (got " + run.posted.length + " attempts)");
  check(run.posted.every((row) => row.url.includes("/table/companies/row")),
    "no later row is redirected to the newly selected table");
  check(/canceled/i.test(run.elements["db-import-status"].textContent),
    "the status says the import was canceled (got " + run.elements["db-import-status"].textContent + ")");

  console.log("issue_4065_database_csv_roundtrip: " + passed + " checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
