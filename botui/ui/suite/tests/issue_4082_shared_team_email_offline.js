#!/usr/bin/env node
"use strict";

/*
 * #4082 — two people can share a team mailbox and still be distinct records.
 * This offline regression runs the shipped People modules over mini_dom: the
 * directory load keeps both rows, the list labels the shared address instead of
 * folding one person into a duplicate, each card opens its own profile, local
 * surname search works in either input order, and only an exact identity
 * signature collapses into duplicate review. It also runs the CSV import path
 * so a new person on the same mailbox is created instead of skipped, and checks
 * the two new strings in every locale catalog.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4082_shared_team_email_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

// The People profile uses the modern DOM append/replaceChildren surface.
if (typeof MiniNode.prototype.replaceChildren !== "function") {
  MiniNode.prototype.replaceChildren = function replaceChildren() { this.innerHTML = ""; };
}
if (typeof MiniNode.prototype.append !== "function") {
  MiniNode.prototype.append = function append(...nodes) { nodes.forEach((node) => this.appendChild(node)); };
}

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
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
    text = text.replace(/\{(\w+)\}/g, (whole, name) =>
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
function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    headers: { get: (name) => String(name).toLowerCase() === "content-type" ? "application/json" : null },
    json: async () => body,
    text: async () => JSON.stringify(body),
    blob: async () => ({}),
  };
}

const ANA = { id: "101", first_name: "Ana", last_name: "Lago", email: "team@example.invalid", phone: "11002" };
const RUI = { id: "102", first_name: "Rui", last_name: "Silva", email: "team@example.invalid", phone: "11008" };

function makePeople(initialRows) {
  const doc = createDocument();
  doc.body.innerHTML = read("botui/ui/suite/people/people.html");
  doc.readyState = "loading";
  doc.cookie = "";
  doc.head.append = function append(node) { return this.appendChild(node); };

  let rows = (initialRows || []).map((row) => Object.assign({}, row));
  const posts = [];
  let nextId = 900;
  doc.fetch = function peopleFetch(url, options) {
    const opts = options || {};
    const method = String(opts.method || "GET").toUpperCase();
    const pathname = String(url).split("?")[0];
    if (pathname === "/api/people/directory" && method === "GET") {
      return Promise.resolve(response(200, { items: rows.map((row) => Object.assign({}, row)) }));
    }
    if (pathname === "/api/xrm/contacts" && method === "POST") {
      const body = JSON.parse(opts.body || "{}");
      posts.push(body);
      rows.push({
        id: String(nextId++),
        first_name: body.first_name || "",
        last_name: body.last_name || "",
        email: body.email || "",
        phone: body.phone || "",
      });
      return Promise.resolve(response(201, { id: rows[rows.length - 1].id }));
    }
    return Promise.resolve(response(404, { error: "not found" }));
  };

  const win = {
    gbT: gbT,
    __gbAppParams__: {},
    localStorage: storage(),
    sessionStorage: storage(),
    GBAppLifecycle: { begin() {} },
    fetch: doc.fetch,
  };
  win.window = win;
  const sandbox = {
    window: win,
    document: doc,
    console: console,
    fetch: doc.fetch,
    localStorage: win.localStorage,
    sessionStorage: win.sessionStorage,
    GBAppLifecycle: win.GBAppLifecycle,
    gbT: gbT,
    URLSearchParams: URLSearchParams,
    setTimeout: () => 0,
    clearTimeout: () => {},
  };
  sandbox.globalThis = sandbox;
  function FakeFileReader() {}
  FakeFileReader.prototype.readAsText = function readAsText() {
    this.onload({ target: { result: sandbox.__csvText || "" } });
  };
  sandbox.FileReader = FakeFileReader;
  win.FileReader = FakeFileReader;
  vm.createContext(sandbox);

  loadModule(sandbox, "people/modules/people-state/01_state_helpers.js");
  loadModule(sandbox, "people/modules/people-state/02_contacts.js");
  loadModule(sandbox, "people/modules/people-state/02b_contact_profile.js");
  loadModule(sandbox, "people/modules/people-state/04_profile_actions.js");
  loadModule(sandbox, "people/modules/people-state/03_directory_boot.js");
  loadModule(sandbox, "people/modules/people-io.js");
  // In a browser window properties are globals; the vm sandbox needs the CSV
  // parser bridged onto its global object for the import callback.
  sandbox.parseCsvLine = win.parseCsvLine;

  return {
    scope: win.__peopleScope,
    doc: doc,
    win: win,
    sandbox: sandbox,
    posts: posts,
    setRows(next) { rows = next.map((row) => Object.assign({}, row)); },
    rows() { return rows; },
  };
}

function resetFilters(app) {
  const filters = app.scope.state.filters;
  Object.keys(filters).forEach((key) => { filters[key] = ""; });
  app.scope.state.activeLetter = "all";
  const search = app.doc.getElementById("people-search");
  if (search) search.value = "";
}

async function load(app) {
  await app.scope.loadContacts();
  await flush(6);
}

async function runSharedMailbox() {
  const app = makePeople([ANA, RUI]);
  const { scope, doc } = app;
  doc.readyState = "complete";
  doc.dispatchEvent({ type: "DOMContentLoaded" });
  await flush(10);

  const list = doc.getElementById("contacts-list");
  check(scope.state.directoryAll.length === 2, "directoryAll keeps both people on the shared mailbox");
  check(scope.state.contacts.length === 2, "contacts keeps both people instead of folding one into a duplicate");
  check(list.querySelectorAll(".contact-card").length === 2, "the rendered list shows two rows");
  check(!!list.querySelector('[data-open-contact="101"]') && !!list.querySelector('[data-open-contact="102"]'),
    "each person gets a separate profile action");
  check(list.querySelectorAll(".duplicate-badge").length === 0,
    "a shared mailbox is not labelled as a duplicate");
  check(list.querySelectorAll(".shared-address-badge").length === 2,
    "both rows are labelled with the shared address");
  check(scope.state.duplicateIndex.get("101") === "101" && scope.state.duplicateIndex.get("102") === "102",
    "the secondary index keeps both stable ids");

  scope.showContact("102");
  let detail = doc.getElementById("contact-detail");
  check(scope.state.currentContact.id === "102" && detail.textContent.indexOf("Rui Silva") !== -1,
    "opening id 102 shows Rui, not the first row");
  check(detail.textContent.indexOf("11008") !== -1, "Rui's profile keeps his own phone number");
  check(!!detail.querySelector(".shared-address-badge"), "Rui's profile labels the shared address");
  const merge = detail.querySelector('[data-action="merge-duplicate"]');
  check(merge && merge.hidden === true, "a shared mailbox offers no merge action for Rui");

  scope.showContact("101");
  detail = doc.getElementById("contact-detail");
  check(scope.state.currentContact.id === "101" && detail.textContent.indexOf("Ana Lago") !== -1,
    "opening id 101 shows Ana, not Rui");
  check(detail.textContent.indexOf("11002") !== -1, "Ana's profile keeps her own phone number");

  /* Reverse the server order, then use the shipped type-ahead and card click. */
  resetFilters(app);
  app.setRows([RUI, ANA]);
  await load(app);
  const search = doc.getElementById("people-search");
  search.value = "lago";
  search.dispatchEvent({ type: "input", target: search });
  await flush(2);
  check(list.querySelectorAll(".contact-card").length === 1 && !!list.querySelector('[data-open-contact="101"]'),
    "surname search finds Ana after the directory order is reversed");
  list.querySelector('[data-open-contact="101"]').click();
  check(scope.state.currentContact.id === "101", "the reversed-order search opens Ana's profile id");

  search.value = "silva";
  search.dispatchEvent({ type: "input", target: search });
  await flush(2);
  check(list.querySelectorAll(".contact-card").length === 1 && !!list.querySelector('[data-open-contact="102"]'),
    "surname search finds Rui after the directory order is reversed");
  list.querySelector('[data-open-contact="102"]').click();
  check(scope.state.currentContact.id === "102", "the reversed-order search opens Rui's profile id");
}

async function runIdentityEdges() {
  const app = makePeople([]);
  const { scope, doc } = app;
  doc.readyState = "complete";
  doc.dispatchEvent({ type: "DOMContentLoaded" });
  await flush(8);
  const list = doc.getElementById("contacts-list");

  /* Same mailbox, same name, conflicting phones: contradictory evidence. */
  resetFilters(app);
  app.setRows([
    { id: "201", first_name: "Ana", last_name: "Lago", email: "team@example.invalid", phone: "11002" },
    { id: "202", first_name: "Ana", last_name: "Lago", email: "team@example.invalid", phone: "11008" },
  ]);
  await load(app);
  check(scope.state.contacts.length === 2, "equal names with conflicting phones stay separate");
  check(list.querySelectorAll(".duplicate-badge").length === 0,
    "conflicting phone numbers are not declared identical");
  check(scope.state.duplicateIndex.get("201") === "201" && scope.state.duplicateIndex.get("202") === "202",
    "conflicting-phone ids stay stable in the secondary index");

  /* Missing names cannot prove two records are the same person. */
  resetFilters(app);
  app.setRows([
    { id: "301", first_name: "", last_name: "", email: "team@example.invalid", phone: "11002" },
    { id: "302", first_name: "Ana", last_name: "Lago", email: "team@example.invalid", phone: "11002" },
  ]);
  await load(app);
  check(scope.state.contacts.length === 2 && scope.state.directoryAll.length === 2,
    "a row without a name is neither dropped nor merged into a named person");

  /* Case, whitespace and formatting variants plus a truly repeated row. */
  resetFilters(app);
  app.setRows([
    { id: "401", first_name: "Ana", last_name: "Lago", email: "team@example.invalid", phone: "11002" },
    { id: "402", first_name: "  Ana ", last_name: " LAGO ", email: " TEAM@example.invalid ", phone: "+1 (1002)" },
    { id: "403", first_name: "Ana", last_name: "Lago", email: "team@example.invalid", phone: "11002" },
  ]);
  await load(app);
  const primary = scope.state.contacts[0];
  check(scope.state.contacts.length === 1 && primary.id === "401",
    "case, whitespace and phone formatting variants collapse to one row");
  check(primary.duplicateIds.indexOf("402") !== -1 && primary.duplicateIds.indexOf("403") !== -1,
    "the genuinely repeated records stay available for duplicate review");
  check(scope.state.duplicateIndex.get("402") === "401" && scope.state.duplicateIndex.get("403") === "401",
    "duplicate ids resolve to the primary in the secondary index");
  check(list.querySelectorAll(".duplicate-badge").length === 1,
    "only an exact identity match shows the duplicate badge");
  scope.showContact("401");
  const detail = doc.getElementById("contact-detail");
  const merge = detail.querySelector('[data-action="merge-duplicate"]');
  check(merge && merge.hidden === false, "an exact duplicate offers the explicit merge action");
  check(detail.textContent.indexOf("Possible duplicate") !== -1,
    "the profile explains the duplicate review");
}

async function runImport() {
  const app = makePeople([ANA, RUI]);
  const { scope, doc } = app;
  doc.readyState = "complete";
  doc.dispatchEvent({ type: "DOMContentLoaded" });
  await flush(10);
  resetFilters(app);

  app.sandbox.__csvText = [
    "first name,last name,email,phone",
    "Nina,Costa,team@example.invalid,11009",
    "Ana,Lago,team@example.invalid,11002",
  ].join("\n");
  await app.win.importCsv({ target: { files: [{ name: "people.csv" }] } });
  await flush(30);

  check(app.posts.length === 1, "import creates only the new person on the shared mailbox");
  check(app.posts[0].first_name === "Nina" && app.posts[0].phone === "11009",
    "import posts Nina rather than skipping her as the shared address");
  check(app.rows().length === 3, "import keeps the repeated Ana row out of the directory");
  check(scope.state.contacts.length === 3 && scope.state.contacts.some((contact) => contact.firstName === "Nina"),
    "the refreshed directory shows Nina beside Ana and Rui");
  const nina = scope.state.contacts.find((contact) => contact.firstName === "Nina");
  check(nina && nina.sharedEmail === true, "Nina is labelled with the shared address after import");
}

function runCatalogs() {
  const english = read("botlib/locales/en/contacts.ftl");
  const portuguese = read("botlib/locales/pt-BR/contacts.ftl");
  check(/^people-shared-address = .+/m.test(english) && /^people-existing-contact = .+/m.test(english),
    "English defines the shared-address and existing-contact keys");
  LOCALES.forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/contacts.ftl");
    check(/^people-shared-address = .+/m.test(catalog) && /^people-existing-contact = .+/m.test(catalog),
      locale + " localizes the shared-address and existing-contact keys");
  });
  check(english.indexOf("people-shared-address = ") !== portuguese.indexOf("people-shared-address = ") &&
    english.split("\n").find((line) => line.startsWith("people-shared-address = ")) !==
      portuguese.split("\n").find((line) => line.startsWith("people-shared-address = ")),
    "pt-BR carries its own shared-address label");
}

(async function main() {
  await runSharedMailbox();
  await runIdentityEdges();
  await runImport();
  runCatalogs();
  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
})().catch((error) => {
  console.error(error);
  console.log("\n" + passed + " passed, " + (failed + 1) + " failed");
  process.exit(1);
});
