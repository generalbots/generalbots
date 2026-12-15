#!/usr/bin/env node
"use strict";

/*
 * #3912 / #3913 / #3914 — Vibe Database dialog.
 *
 * Loads the shipped dialog-db modules in a Node vm with a tiny DOM and a
 * recording transport. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3912_3913_3914_vibe_db_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const DIR = path.join(SUITE, "vibe", "dialog-db");
let passed = 0;

function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 8); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function El(tag) {
  this.tagName = String(tag || "div").toUpperCase();
  this.id = "";
  this.className = "";
  this.innerHTML = "";
  this.textContent = "";
  this.value = "";
  this.disabled = false;
  this.dataset = {};
  this.style = {};
  this.children = [];
  this.listeners = {};
  this.classList = { add: () => {}, remove: () => {}, toggle: () => {}, contains: () => false };
}
El.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
};
El.prototype.addEventListener = function (type, fn) {
  (this.listeners[type] || (this.listeners[type] = [])).push(fn);
};
El.prototype.click = function () {
  (this.listeners.click || []).forEach((fn) => fn({ target: this }));
};
El.prototype.setAttribute = function (name, value) { this[name] = value; };
El.prototype.remove = function () {};
El.prototype.querySelectorAll = function () { return []; };
El.prototype.querySelector = function () { return null; };
El.prototype.blur = function () {};

function parseCsv(text) {
  const rows = [];
  let row = [];
  let field = "";
  let quoted = false;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (quoted) {
      if (ch === '"' && text[i + 1] === '"') { field += '"'; i += 1; }
      else if (ch === '"') quoted = false;
      else field += ch;
    } else if (ch === '"') quoted = true;
    else if (ch === ",") { row.push(field); field = ""; }
    else if (ch === "\n") { row.push(field); rows.push(row); row = []; field = ""; }
    else field += ch;
  }
  row.push(field);
  rows.push(row);
  return rows;
}

function boot() {
  const ids = {};
  ["vibeDbTableLabel", "vibeDbCtx", "vibeDbGrid", "vibeDbTableList", "vibeDbSql",
    "vibeDbPager", "vibeDbPageInfo", "vibeDbRowCount", "vibeDbPrev", "vibeDbNext",
    "vibeDbInsertBtn", "vibeDbExportBtn", "vibeDbExportPageBtn"].forEach((id) => {
    ids[id] = new El("div");
    ids[id].id = id;
  });
  const fakeBody = new El("body");
  const document = {
    body: fakeBody,
    createElement: (tag) => new El(tag),
    getElementById: (id) => ids[id] || null,
    addEventListener: () => {},
    querySelector: () => null,
    querySelectorAll: () => [],
  };
  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    JSON: JSON,
    Math: Math,
    Date: Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    RegExp: RegExp,
    setTimeout: () => 0,
    clearTimeout: () => {},
    sessionStorage: { getItem: () => null, setItem: () => {}, removeItem: () => {} },
    localStorage: { getItem: () => null, setItem: () => {}, removeItem: () => {} },
    Blob: function (parts) { this.parts = parts; },
    URL: {
      createObjectURL: (blob) => { sandbox.__lastBlob = blob.parts.join(""); return "blob:test"; },
      revokeObjectURL: () => {},
    },
  };
  sandbox.window = sandbox;
  sandbox.gbT = (key, fallback, params) => {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
      text = text.replace(new RegExp("\\{" + name + "\\}", "g"), String(params[name]));
    });
    return text;
  };
  sandbox.GBIcons = { html: () => "" };

  const requests = [];
  sandbox.VibeDialogs = {
    __db: null,
    esc: (value) => String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/'/g, "&#39;"),
    el: (tag, cls, text) => {
      const node = new El(tag);
      if (cls) node.className = cls;
      if (text != null) node.textContent = text;
      return node;
    },
    api: (endpoint, options) => {
      const rec = { endpoint: endpoint, options: options || {}, headers: (options && options.headers) || {} };
      rec.promise = new Promise((resolve, reject) => { rec.resolve = resolve; rec.reject = reject; });
      requests.push(rec);
      return rec.promise;
    },
  };
  sandbox.__downloads = [];
  const origClick = El.prototype.click;
  El.prototype.click = function () {
    if (this.tagName === "A") {
      sandbox.__downloads.push({ filename: this.download, text: sandbox.__lastBlob });
      return;
    }
    origClick.call(this);
  };

  vm.createContext(sandbox);
  ["01_context.js", "04_grid_edit.js", "05_grid.js"].forEach((name) => {
    vm.runInContext(fs.readFileSync(path.join(DIR, name), "utf8"), sandbox, { filename: name });
  });
  sandbox.VibeDialogs.__db.projectId = () => "project-1";
  return { sandbox, ids, requests, M: sandbox.VibeDialogs.__db, document };
}

function deferredDownload(ctx, scope) {
  ctx.sandbox.__downloads = [];
  ctx.sandbox.__lastBlob = "";
  ctx.M.exportCsv(scope);
  return ctx.sandbox.__downloads;
}

async function main() {
  // #3912 — out-of-order table responses and stale failures.
  let ctx = boot();
  let M = ctx.M;
  M.state.env = "production";
  M.state.tables = [
    { name: "apples", row_count: 1 },
    { name: "pears", row_count: 1 },
  ];
  M.state.mode = "table";
  M.state.table = M.state.tables[0];
  M.state.page = 1;
  M.loadTableData();
  const applesReq = ctx.requests[0];
  check(applesReq.endpoint.indexOf("/table/apples/data") !== -1, "loads apples");
  M.state.table = M.state.tables[1];
  M.state.page = 1;
  M.loadTableData();
  const pearsReq = ctx.requests[1];
  check(pearsReq.endpoint.indexOf("/table/pears/data") !== -1, "loads pears");
  pearsReq.resolve({ columns: ["id", "name"], rows: [{ id: 2, name: "pear" }], total_rows: 1, pk_column: "id" });
  await flush();
  check(ctx.ids.vibeDbTableLabel.textContent === "pears — 2 cols", "pears label paints");
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("pear") !== -1, "pears row paints");
  applesReq.resolve({ columns: ["id", "name"], rows: [{ id: 1, name: "apple" }], total_rows: 1, pk_column: "id" });
  await flush();
  check(ctx.ids.vibeDbTableLabel.textContent === "pears — 2 cols", "stale apples success keeps the pears label");
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("apple") === -1, "stale apples row never paints under pears");
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("pear") !== -1, "pears row survives the stale response");

  // A -> B -> A with an old A completing last.
  M.state.table = M.state.tables[0];
  M.loadTableData();
  const oldA = ctx.requests[2];
  M.state.table = M.state.tables[1];
  M.loadTableData();
  const oldB = ctx.requests[3];
  M.state.table = M.state.tables[0];
  M.loadTableData();
  const newA = ctx.requests[4];
  newA.resolve({ columns: ["id", "name"], rows: [{ id: 10, name: "fresh-apple" }], total_rows: 1, pk_column: "id" });
  await flush();
  oldB.resolve({ columns: ["id", "name"], rows: [{ id: 20, name: "stale-pear" }], total_rows: 1, pk_column: "id" });
  oldA.resolve({ columns: ["id", "name"], rows: [{ id: 30, name: "stale-apple" }], total_rows: 1, pk_column: "id" });
  await flush();
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("fresh-apple") !== -1, "A -> B -> A keeps the newest A response");
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("stale-") === -1, "older A and B responses are ignored");

  // A stale failed request never replaces a usable grid.
  M.state.table = M.state.tables[1];
  M.loadTableData();
  const failedReq = ctx.requests[5];
  M.state.table = M.state.tables[0];
  M.loadTableData();
  const goodReq = ctx.requests[6];
  goodReq.resolve({ columns: ["id", "name"], rows: [{ id: 1, name: "usable" }], total_rows: 1, pk_column: "id" });
  await flush();
  failedReq.reject(new Error("slow failure"));
  await flush();
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("usable") !== -1, "a stale failure keeps the usable grid");
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("Load error") === -1, "a stale failure does not paint Load error");

  // #3913 — query results are read-only with their own heading and states.
  ctx.ids.vibeDbSql.value = "SELECT id, name FROM apples";
  M.runQuery();
  const queryReq = ctx.requests[7];
  check(queryReq.endpoint === "/api/database/query", "runQuery posts to the query endpoint");
  check(M.state.mode === "query" && M.state.table === null, "query mode clears the table write target");
  queryReq.resolve({ columns: ["id", "name"], rows: [{ id: 23, name: "Pear" }] });
  await flush();
  check(/^Query result — 2 cols · \d+ ms$/.test(ctx.ids.vibeDbTableLabel.textContent),
    "query results have their own heading with count and duration");
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("Pear") !== -1, "query row renders");
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("vibe-cell") === -1, "query cells are not editable");
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("vibe-del-btn") === -1, "query rows have no delete control");
  check(ctx.ids.vibeDbInsertBtn.disabled === true, "Insert is disabled for query results");
  check(ctx.ids.vibeDbExportBtn.disabled === false, "query results keep export available");
  check(ctx.ids.vibeDbExportPageBtn.disabled === true, "page-only export is disabled for query results");

  const beforeMutations = ctx.requests.length;
  await M.deleteRow({ id: 23, name: "Pear" });
  await M.insertRow();
  const staleCell = new El("input");
  staleCell.dataset = {
    table: "apples", env: "production", project: "project-1", col: "name",
    pk: "23", orig: "Pear",
  };
  staleCell.value = "Apricot";
  M.saveCell(staleCell);
  await flush();
  check(ctx.requests.length === beforeMutations, "no table write is produced from a query result");
  check(M.state.drafts[M.draftKey("apples", "production", "project-1", "23", "name")] === "Apricot",
    "an edit attempted from a result is kept as a draft instead of sent");

  ctx.ids.vibeDbSql.value = "SELECT id FROM apples WHERE false";
  M.runQuery();
  ctx.requests[8].resolve({ columns: ["id"], rows: [] });
  await flush();
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("Query returned no rows.") !== -1, "empty query has its own message");

  ctx.ids.vibeDbSql.value = "SELECT broken";
  M.runQuery();
  ctx.requests[9].resolve({ error: "syntax error" });
  await flush();
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("Query error: syntax error") !== -1, "failed query has its own message");
  check(ctx.ids.vibeDbTableLabel.textContent.indexOf("failed") !== -1, "failed query heading says failed");

  // Query A completing after query B must not replace B.
  ctx.ids.vibeDbSql.value = "SELECT a";
  M.runQuery();
  const queryA = ctx.requests[10];
  ctx.ids.vibeDbSql.value = "SELECT b";
  M.runQuery();
  const queryB = ctx.requests[11];
  queryB.resolve({ columns: ["name"], rows: [{ name: "bee" }] });
  await flush();
  queryA.resolve({ columns: ["name"], rows: [{ name: "ay" }] });
  await flush();
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("bee") !== -1 && ctx.ids.vibeDbGrid.innerHTML.indexOf("ay") === -1,
    "a stale query response cannot replace the latest query");

  // A command reporting affected rows shows that count.
  ctx.ids.vibeDbSql.value = "UPDATE apples SET name='x'";
  M.runQuery();
  ctx.requests[12].resolve({ affected_rows: 3 });
  await flush();
  check(ctx.ids.vibeDbGrid.innerHTML.indexOf("3 rows affected") !== -1, "affected-row command shows its count");

  // Deliberate table selection returns to editable table mode after data loads.
  M.renderTableList();
  const appleRow = ctx.ids.vibeDbTableList.children.find((row) => row.innerHTML.indexOf("apples") !== -1);
  check(!!appleRow, "the table list rendered an apples row");
  appleRow.click();
  const returnReq = ctx.requests[13];
  check(M.state.mode === "table" && M.state.ready === false, "table mode waits for its loaded data");
  check(ctx.ids.vibeDbInsertBtn.disabled === true, "mutations stay disabled until the table is ready");
  returnReq.resolve({ columns: ["id", "name"], rows: [{ id: 1, name: "apple" }], total_rows: 1, pk_column: "id" });
  await flush();
  check(M.state.ready === true && ctx.ids.vibeDbGrid.innerHTML.indexOf("vibe-cell") !== -1,
    "table cells become editable only after the load succeeds");
  check(ctx.ids.vibeDbInsertBtn.disabled === false, "Insert is enabled for a ready table");

  // #3912 edit binding: a blurred stale input does not update the new table.
  const beforeStaleEdit = ctx.requests.length;
  const staleFromB = new El("input");
  staleFromB.dataset = {
    table: "pears", env: "production", project: "project-1", col: "name",
    pk: "1", orig: "pear",
  };
  staleFromB.value = "Pear2";
  M.saveCell(staleFromB);
  await flush();
  check(ctx.requests.length === beforeStaleEdit, "a stale cell edit does not send an update");
  check(M.state.drafts[M.draftKey("pears", "production", "project-1", "1", "name")] === "Pear2",
    "the stale cell draft is preserved");

  // #3914 — shared field resolver and quoted CSV for named and positional rows.
  M.state.mode = "table";
  M.state.table = { name: "apples", row_count: 2 };
  M.state.cols = ["id", "name"];
  M.state.rows = [
    { id: 7, name: 'Café "do Sul"' },
    { id: 8, name: "Pear, sweet" },
  ];
  M.state.pk = "id";
  M.state.total = 2;
  M.state.ready = true;
  deferredDownload(ctx, "all");
  check(ctx.sandbox.__downloads.length === 1 && ctx.sandbox.__downloads[0].filename === "apples.csv", "table export names the table file");
  let rows = parseCsv(ctx.sandbox.__downloads[0].text);
  check(rows[0].join("|") === "id|name", "CSV headers are quoted cleanly");
  check(rows[1][0] === "7" && rows[1][1] === 'Café "do Sul"', "named fields and embedded quotes survive");
  check(rows[2][0] === "8" && rows[2][1] === "Pear, sweet", "commas survive in a quoted field");

  M.state.cols = ["id", "active", "score", "note"];
  M.state.rows = [{ id: 0, active: false, score: 0, note: null }];
  M.state.total = 1;
  deferredDownload(ctx, "all");
  rows = parseCsv(ctx.sandbox.__downloads[0].text);
  check(rows[1].join("|") === "0|false|0|", "zero, false and null are preserved explicitly");

  M.state.mode = "query";
  M.state.cols = ["id", "name"];
  M.state.rows = [
    { c1: 7, c2: 'Café "do Sul"' },
    { c1: 8, c2: "Line\nTwo" },
  ];
  deferredDownload(ctx, "all");
  rows = parseCsv(ctx.sandbox.__downloads[0].text);
  check(rows[1][0] === "7" && rows[1][1] === 'Café "do Sul"', "positional query fields export their values");
  check(rows[2][0] === "8" && rows[2][1] === "Line\nTwo", "multiline values survive CSV quoting");

  M.state.cols = ["c1", "name"];
  M.state.rows = [{ c1: "named-c1", name: "x" }];
  deferredDownload(ctx, "all");
  rows = parseCsv(ctx.sandbox.__downloads[0].text);
  check(rows[1][0] === "named-c1", "a real column named c1 prefers its named value");

  // 201 rows with a 100-row page: all-table export returns all rows, page export only 100.
  const manyRows = [];
  for (let i = 1; i <= 201; i += 1) manyRows.push({ id: i, name: "row-" + i });
  M.state.mode = "table";
  M.state.table = { name: "tickets", row_count: 201 };
  M.state.cols = ["id", "name"];
  M.state.rows = manyRows.slice(0, 100);
  M.state.total = 201;
  M.state.page = 1;
  M.state.pageSize = 100;
  M.state.pk = "id";
  M.state.ready = true;
  ctx.sandbox.__downloads = [];
  ctx.sandbox.__lastBlob = "";
  M.exportCsv("all");
  const allReq = ctx.requests[ctx.requests.length - 1];
  check(allReq.endpoint.indexOf("/table/tickets/data?page=1&page_size=1000") !== -1, "all-table export asks for the whole table");
  allReq.resolve({ columns: ["id", "name"], rows: manyRows, total_rows: 201, pk_column: "id" });
  await flush();
  rows = parseCsv(ctx.sandbox.__downloads[0].text);
  check(rows.length === 202, "all-table export has 201 data rows plus the header");
  check(rows[201][0] === "201", "the last row of the whole table is present");

  deferredDownload(ctx, "page");
  rows = parseCsv(ctx.sandbox.__downloads[ctx.sandbox.__downloads.length - 1].text);
  check(rows.length === 101, "page export has exactly the 100 visible rows plus the header");
  check(ctx.sandbox.__downloads[ctx.sandbox.__downloads.length - 1].filename === "tickets-page-1.csv", "page export names the page");

  // Acknowledged cell edit appears in a second export without reload.
  M.state.table = { name: "pears", row_count: 1 };
  M.state.cols = ["id", "name"];
  M.state.rows = [{ id: 1, name: "Pear" }];
  M.state.total = 1;
  M.state.pk = "id";
  M.state.ready = true;
  const editable = new El("input");
  editable.dataset = {
    table: "pears", env: "production", project: "project-1", col: "name",
    pk: "1", orig: "Pear",
  };
  editable.value = "Apricot";
  M.saveCell(editable);
  const putReq = ctx.requests[ctx.requests.length - 1];
  check(putReq.options.method === "PUT" && putReq.endpoint.indexOf("/table/pears/row/1") !== -1,
    "an edit on the ready table targets its rendered table and key");
  putReq.resolve({ success: true });
  await flush();
  deferredDownload(ctx, "all");
  rows = parseCsv(ctx.sandbox.__downloads[0].text);
  check(rows[1][1] === "Apricot", "a second export includes the acknowledged cell edit");

  const ptBr = fs.readFileSync(path.resolve(SUITE, "../../../botlib/locales/pt-BR/suite-vibe.ftl"), "utf8");
  check(ptBr.indexOf("vibe-db-export-page = Exportar página atual") !== -1,
    "the page-only action is labelled Exportar página atual in pt-BR");

  console.log("issue_3912_3913_3914_vibe_db: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
