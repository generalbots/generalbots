#!/usr/bin/env node
"use strict";

/*
 * #4083 — merging duplicate People profiles is a reviewed comparison.
 *
 * Runs the shipped People modules over mini_dom with an in-memory contact
 * service: two same-name/same-mailbox records with conflicting phones and notes
 * open a comparison sheet, Cancel writes nothing, every conflict must be chosen
 * before Merge, the chosen phone and joined notes reach the update once, tags
 * are unioned, an unrelated third record is never written, a stale record
 * blocks the write and reopens the comparison, and a failed removal retries
 * without repeating the committed update. All 10 catalogs must carry the keys.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4083_merge_preview_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require(path.resolve(__dirname, "../../../tests/lib/mini_dom.js"));

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "people-merge-title", "people-merge-scope", "people-merge-pick-duplicate",
  "people-merge-kept-record", "people-merge-deleted-record", "people-merge-record-id",
  "people-merge-conflict-intro", "people-merge-no-conflict", "people-merge-choice-kept",
  "people-merge-choice-deleted", "people-merge-choice-joined", "people-merge-joined-preview",
  "people-merge-result", "people-merge-pending", "people-merge-tags", "people-merge-no-tags",
  "people-merge-delete-note", "people-merge-conflict-required", "people-merge-saving",
  "people-merge-removing", "people-merge-partial", "people-merge-retry",
  "people-merge-apply", "people-merge-stale", "people-merge-unverified",
];
let passed = 0;
let failed = 0;

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function loadModule(sandbox, rel) {
  vm.runInContext(read("botui/ui/suite/" + rel), sandbox, { filename: rel });
}
function check(condition, label) {
  if (condition) {
    passed += 1;
    console.log("PASS " + label);
    return;
  }
  failed += 1;
  console.error("FAIL " + label);
}
function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 8); i += 1) {
    chain = chain.then(() => new Promise((resolve) => setImmediate(resolve)));
  }
  return chain;
}
function gbT(key, fallback, params) {
  let text = String(fallback === undefined ? key : fallback);
  if (params) {
    text = text.replace(/\{\s*\$?(\w+)\s*\}/g, (whole, name) =>
      Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : whole);
  }
  return text;
}
function storage() {
  const map = new Map();
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
    removeItem: (key) => map.delete(key),
  };
}
function response(status, body, contentType) {
  const type = contentType || "application/json";
  return {
    ok: status >= 200 && status < 300,
    status: status,
    headers: { get: (name) => String(name).toLowerCase() === "content-type" ? type : null },
    json: async () => body,
    text: async () => (typeof body === "string" ? body : JSON.stringify(body)),
    blob: async () => ({}),
  };
}
function camel(record) {
  return {
    id: record.id,
    firstName: record.first_name,
    lastName: record.last_name,
    email: record.email,
    phone: record.phone,
    company: record.company,
    title: record.job_title,
    notes: record.notes,
    tags: (record.tags || []).slice(),
    updatedAt: record.updated_at,
  };
}
function occurrences(text, needle) {
  return String(text || "").split(needle).length - 1;
}

const SEED = {
  101: {
    id: "101", first_name: "Ana", last_name: "Lago", email: "ana@example.invalid",
    phone: "11002", company: "Acme", job_title: "Analyst", notes: "First notes",
    tags: ["alpha"], updated_at: "2026-12-15T10:00:00Z",
  },
  102: {
    id: "102", first_name: "Ana", last_name: "Lago", email: "ana@example.invalid",
    phone: "11008", company: "Acme", job_title: "Analyst", notes: "Other notes",
    tags: ["beta", "alpha"], updated_at: "2026-12-15T10:05:00Z",
  },
  103: {
    id: "103", first_name: "Ana", last_name: "Lago", email: "ana@example.invalid",
    phone: "11012", company: "Acme", job_title: "Analyst", notes: "Third notes",
    tags: ["gamma"], updated_at: "2026-12-15T10:10:00Z",
  },
};

function makePeople() {
  const doc = createDocument();
  doc.body.innerHTML = '<div id="contact-detail"></div>' +
    '<p class="people-status" id="people-status" role="status" aria-live="polite"></p>';
  doc.readyState = "complete";
  doc.cookie = "";
  doc.head.append = function append(node) { return this.appendChild(node); };
  const baseCreate = doc.createElement.bind(doc);
  doc.createElement = function createElement(tag) {
    const node = baseCreate(tag);
    if (String(tag).toLowerCase() === "dialog") {
      node.open = false;
      node.showModal = function showModal() { this.open = true; };
      node.close = function close() { this.open = false; };
    }
    return node;
  };

  const store = {};
  Object.keys(SEED).forEach((id) => { store[id] = JSON.parse(JSON.stringify(SEED[id])); });
  const writes = [];
  const behavior = { stale: false, putFails: false, deleteFails: 0, getFails: false };
  let deleteAttempts = 0;

  function fakeFetch(url, options) {
    const opts = options || {};
    const method = String(opts.method || "GET").toUpperCase();
    const id = decodeURIComponent(String(url).split("/api/xrm/contacts/")[1] || "");
    if (method === "GET") {
      if (behavior.getFails) return Promise.resolve(response(503, "unavailable", "text/plain"));
      if (behavior.stale && id === "101") {
        return Promise.resolve(response(200, Object.assign({}, store[id], {
          phone: "11099", updated_at: "2026-12-15T21:00:00Z",
        })));
      }
      if (!store[id]) return Promise.resolve(response(404, "missing", "text/plain"));
      return Promise.resolve(response(200, store[id]));
    }
    if (method === "PUT") {
      const body = JSON.parse(opts.body || "{}");
      writes.push({ method: method, id: id, body: body });
      if (behavior.putFails) return Promise.resolve(response(500, "write failed", "text/plain"));
      store[id] = Object.assign({}, store[id], body, { updated_at: "2026-12-15T20:00:00Z" });
      return Promise.resolve(response(200, store[id]));
    }
    if (method === "DELETE") {
      writes.push({ method: method, id: id });
      deleteAttempts += 1;
      if (behavior.deleteFails && deleteAttempts === behavior.deleteFails) {
        return Promise.resolve(response(500, "delete failed", "text/plain"));
      }
      delete store[id];
      return Promise.resolve(response(204, null, "text/plain"));
    }
    return Promise.resolve(response(400, "bad method", "text/plain"));
  }

  const win = {
    gbT: gbT,
    __gbAppParams__: {},
    localStorage: storage(),
    sessionStorage: storage(),
    GBAppLifecycle: { begin() {} },
    fetch: fakeFetch,
  };
  win.window = win;
  const sandbox = {
    window: win,
    document: doc,
    console: console,
    fetch: fakeFetch,
    localStorage: win.localStorage,
    sessionStorage: win.sessionStorage,
    GBAppLifecycle: win.GBAppLifecycle,
    gbT: gbT,
    URLSearchParams: URLSearchParams,
    setTimeout: () => 0,
    clearTimeout: () => {},
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  loadModule(sandbox, "people/modules/people-state/01_state_helpers.js");
  loadModule(sandbox, "people/modules/people-state/04_profile_actions.js");
  loadModule(sandbox, "people/modules/people-state/07_merge_preview.js");
  loadModule(sandbox, "people/modules/people-state/07b_merge_preview_dialog.js");

  const scope = win.__peopleScope;
  const keep = camel(SEED[101]);
  const second = camel(SEED[102]);
  const third = camel(SEED[103]);
  keep.duplicateIds = ["102", "103"];
  scope.state.directoryAll = [keep, second, third];
  scope.state.contacts = [keep, second, third];
  scope.state.currentContact = keep;
  return { scope: scope, doc: doc, writes: writes, behavior: behavior, store: store, keep: keep };
}

function choose(doc, field, value) {
  const input = doc.querySelector('input[data-merge-choice="' + field + '"][value="' + value + '"]');
  if (!input) return false;
  input.checked = true;
  input.dispatchEvent({ type: "change", target: input });
  return true;
}
function submit(doc) {
  const form = doc.querySelector("[data-merge-form]");
  form.dispatchEvent({ type: "submit", target: form, preventDefault() { this.defaultPrevented = true; } });
}
function open(app) {
  app.scope.mergeDuplicate();
  return app.scope.getMergeOperation();
}

async function runMain() {
  const app = makePeople();
  const { scope, doc, writes } = app;
  const op = open(app);
  const dialog = doc.getElementById("people-merge-modal");
  const submitButton = doc.getElementById("people-merge-submit");
  check(!!op && !!dialog && dialog.open === true, "Merge duplicate opens the comparison dialog");
  check(!writes.length, "opening the comparison performs no write");
  check(submitButton.disabled === true, "Merge stays disabled before every conflict is chosen");
  const scopeLine = doc.getElementById("people-merge-scope").textContent;
  check(scopeLine.indexOf("(101)") !== -1 && scopeLine.indexOf("(102)") !== -1 &&
    scopeLine.indexOf("(103)") === -1, "the sheet names exactly the pair in scope");
  const select = doc.getElementById("people-merge-duplicate");
  check(select.children.length === 2, "three candidates expose the two duplicates to pick from");
  check(doc.querySelector('[data-merge-field="phone"]') &&
    doc.querySelector('[data-merge-field="notes"]'), "conflicting phone and notes are listed");

  choose(doc, "phone", "deleted");
  check(submitButton.disabled === true, "choosing only the phone leaves Merge disabled");
  choose(doc, "notes", "joined");
  check(submitButton.disabled === false, "choosing every conflict enables Merge");
  const joined = doc.querySelector('[data-merge-joined="notes"]');
  check(joined && joined.hidden === false &&
    occurrences(joined.textContent, "First notes") === 1 &&
    occurrences(joined.textContent, "Other notes") === 1,
    "the joined-notes preview shows both texts once");
  const result = doc.querySelector("[data-merge-result-list]").textContent;
  check(result.indexOf("11008") !== -1 && result.indexOf("First notes") !== -1 &&
    result.indexOf("Other notes") !== -1, "the final result previews the chosen phone and notes");

  submit(doc);
  await flush(20);
  const put = writes.find((write) => write.method === "PUT" && write.id === "101");
  const del = writes.find((write) => write.method === "DELETE" && write.id === "102");
  check(!!put && put.body.phone === "11008", "the update keeps the chosen phone 11008");
  check(!!put && occurrences(put.body.notes, "First notes") === 1 &&
    occurrences(put.body.notes, "Other notes") === 1,
    "the update preserves both note texts exactly once");
  check(!!put && put.body.tags.length === 2 && put.body.tags.indexOf("alpha") !== -1 &&
    put.body.tags.indexOf("beta") !== -1, "the update unions the tags");
  check(!!del, "the reviewed duplicate 102 is removed");
  check(writes.every((write) => write.id !== "103"), "the unrelated candidate 103 is never written");
  check(app.store["103"] && app.store["103"].phone === "11012",
    "the unrelated candidate keeps its own record");
  check(scope.getMergeOperation() === null && dialog.open === false,
    "a completed merge closes the comparison");
}

async function runCancel() {
  const app = makePeople();
  open(app);
  const dialog = app.doc.getElementById("people-merge-modal");
  dialog.querySelector("[data-merge-cancel]").click();
  check(app.writes.length === 0, "Cancel performs no write");
  check(app.scope.getMergeOperation() === null && dialog.open === false,
    "Cancel closes the comparison without merging");
  open(app);
  dialog.querySelector("[data-merge-close]").click();
  check(app.writes.length === 0, "Close performs no write");
}

async function runStale() {
  const app = makePeople();
  app.behavior.stale = true;
  open(app);
  choose(app.doc, "phone", "deleted");
  choose(app.doc, "notes", "joined");
  submit(app.doc);
  await flush(20);
  const op = app.scope.getMergeOperation();
  const status = app.doc.getElementById("people-merge-status").textContent;
  check(app.writes.length === 0, "a changed source blocks every write");
  check(status.indexOf("changed") !== -1, "the stale record is disclosed");
  check(!!op && op.keep.phone === "11099", "the comparison reopens with the service's current values");
  check(app.doc.getElementById("people-merge-submit").disabled === true,
    "the reopened comparison asks for a fresh choice");
}

async function runPartial() {
  const app = makePeople();
  app.behavior.deleteFails = 1;
  open(app);
  choose(app.doc, "phone", "deleted");
  choose(app.doc, "notes", "joined");
  submit(app.doc);
  await flush(20);
  const submitButton = app.doc.getElementById("people-merge-submit");
  const status = app.doc.getElementById("people-merge-status").textContent;
  check(app.writes.filter((write) => write.method === "PUT").length === 1,
    "the first attempt updates the survivor once");
  check(app.writes.filter((write) => write.method === "DELETE").length === 1,
    "the first attempt tries the removal once");
  check(status.indexOf("still exists") !== -1 && submitButton.textContent === "Retry removal",
    "a failed removal is reported and offers a retry");
  submit(app.doc);
  await flush(20);
  check(app.writes.filter((write) => write.method === "PUT").length === 1,
    "the retry does not repeat the committed update");
  check(app.writes.filter((write) => write.method === "DELETE").length === 2,
    "the retry removes the duplicate");
  check(app.scope.getMergeOperation() === null, "the retry finishes the merge");
}

async function runUnverified() {
  const app = makePeople();
  open(app);
  choose(app.doc, "phone", "deleted");
  choose(app.doc, "notes", "joined");
  app.behavior.getFails = true;
  submit(app.doc);
  await flush(20);
  const status = app.doc.getElementById("people-merge-status").textContent;
  check(app.writes.length === 0, "an unverifiable source blocks the write");
  check(status.indexOf("Could not verify") !== -1, "the unverifiable source is disclosed");
}

function runCatalogs() {
  LOCALES.forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/contacts.ftl");
    KEYS.forEach((key) => {
      check(new RegExp("^" + key + " = ", "m").test(catalog), locale + " carries " + key);
    });
  });
}

(async function main() {
  await runMain();
  await runCancel();
  await runStale();
  await runPartial();
  await runUnverified();
  runCatalogs();
  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
})().catch((error) => {
  console.error(error);
  console.log("\n" + passed + " passed, " + (failed + 1) + " failed");
  process.exit(1);
});
