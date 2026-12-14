#!/usr/bin/env node
"use strict";

/*
 * #3464 — offline coverage for the HR and People apps. Both pages load into
 * botui/tests/lib/mini_dom.js and their shipped modules run for real: the
 * employee/recruitment load, candidate disposition and advance-to-vacancy,
 * denied/failed HR states, the People directory, filters and service retry.
 * No network, browser or database; assertions read module output, not strings.
 *
 * Run: node botui/ui/suite/tests/issue_3464_hr_people_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require(path.resolve(__dirname, "../../../tests/lib/mini_dom.js"));

const ROOT = path.resolve(__dirname, "../../../..");
const passed = { count: 0 };
const failed = { count: 0, labels: [] };

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function loadModule(sandbox, rel) {
  vm.runInContext(read("botui/ui/suite/" + rel), sandbox, { filename: rel });
}
function check(condition, label) {
  if (condition) {
    passed.count += 1;
    console.log("  ok   " + label);
  } else {
    failed.count += 1;
    failed.labels.push(label);
    console.log("  FAIL " + label);
  }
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
function response(status, body, contentType) {
  const type = contentType || "application/json";
  return {
    ok: status >= 200 && status < 300,
    status: status,
    headers: { get: (name) => String(name).toLowerCase() === "content-type" ? type : null },
    json: async () => body,
    text: async () => (typeof body === "string" ? body : JSON.stringify(body)),
    blob: async () => ({})
  };
}
function storage() {
  const map = new Map();
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
    removeItem: (key) => map.delete(key)
  };
}

/* ── HR ─────────────────────────────────────────────────────────────────── */

function makeHr() {
  const doc = createDocument();
  doc.body.innerHTML = read("botui/ui/suite/hr/hr.html");
  doc.readyState = "loading";
  doc.cookie = "";
  doc.hidden = false;

  const employees = [
    { id: "e1", name: "Ana Employee", email: "ana.employee@example.com", role: "Engineer", department: "engineering", status: "active" },
    { id: "e2", name: "Bia Staff", email: "bia.staff@example.com", role: "Manager", department: "sales", status: "on_leave" },
    { id: "e3", name: "Caio Worker", email: "caio.worker@example.com", role: "Analyst", department: "finance", status: "terminated" }
  ];
  const jobs = [
    { id: "job1", position: "Backend Engineer", department: "engineering", candidates: 2, status: "open", opened_at: "2026-01-02T10:00:00Z" }
  ];
  const directory = [
    { id: "c1", first_name: "Ana", last_name: "Souza", email: "ana@example.com", job_title: "Backend Engineer", source: "legacy-xrm", custom_fields: { legacy_id: "x1" } },
    { id: "c2", first_name: "Bia", last_name: "Lima", email: "bia@example.com", job_title: "Sales", custom_fields: { kind: "candidate", application_id: "a1" } },
    { id: "c4", first_name: "Duda", last_name: "Nunes", email: "duda@example.com", job_title: "Designer", source: "legacy-xrm", custom_fields: { legacy_id: "x4" } }
  ];
  const reviews = [];
  const posts = [];
  const performance = {
    source_updated_at: "2020-01-02T03:04:00Z",
    review_cycles: [
      { id: "cycle-h2", name: "H2 2026 Review", start_date: "2026-07-01", end_date: "2026-12-31", status: "active", completed: 2, total: 5 },
      { id: "cycle-h1", name: "H1 2026 Review", start_date: "2026-01-01", end_date: "2026-06-30", status: "completed", completed: 4, total: 4 }
    ]
  };

  function hrFetch(url, options) {
    const opts = options || {};
    const method = String(opts.method || "GET").toUpperCase();
    const pathname = String(url).split("?")[0];
    if (pathname === "/api/auth") return Promise.resolve(response(200, { role: "admin" }));
    if (pathname === "/api/people/directory") return Promise.resolve(response(200, { items: directory }));
    if (pathname === "/api/hr/employees") return Promise.resolve(response(200, { items: employees }));
    if (pathname === "/api/hr/recruitment" && method === "GET") return Promise.resolve(response(200, { items: jobs }));
    if (pathname === "/api/hr/performance") return Promise.resolve(response(200, performance));
    if (pathname === "/api/hr/candidates" && method === "GET") return Promise.resolve(response(200, { items: reviews.slice() }));
    if (pathname.indexOf("/api/hr/candidates/") === 0 && method === "POST") {
      const contactId = decodeURIComponent(pathname.split("/").pop());
      const body = JSON.parse(opts.body || "{}");
      posts.push({ contactId: contactId, body: body });
      const review = Object.assign({ contact_id: contactId, reviewed_at: "2026-12-14T10:00:00Z" }, body);
      const at = reviews.findIndex((row) => row.contact_id === contactId);
      if (at === -1) reviews.push(review);
      else reviews[at] = review;
      return Promise.resolve(response(200, { ok: true }));
    }
    return Promise.resolve(response(404, { error: "not found" }));
  }

  const win = {
    __gbHr: {},
    gbT: gbT,
    __GB_SESSION__: { role: "admin" },
    location: { href: "" },
    getGBAccessToken: () => null,
    localStorage: storage(),
    GBAppLifecycle: { begin() {} },
    fetch: hrFetch
  };
  win.window = win;
  const sandbox = {
    window: win,
    document: doc,
    console: console,
    fetch: hrFetch,
    localStorage: win.localStorage,
    GBAppLifecycle: win.GBAppLifecycle,
    gbT: gbT,
    gbFormatDateTime: (value) => {
      const date = new Date(value);
      if (!Number.isFinite(date.getTime())) return "invalid";
      return date.toISOString().slice(0, 16).replace("T", " ");
    },
    gbFormatCurrency: (value) => String(value),
    GBModal: { confirm() {}, prompt() {} },
    URL: { createObjectURL: () => "", revokeObjectURL() {} },
    Blob: function Blob() {},
    Event: function Event(type) { this.type = type; },
    setTimeout: () => 0,
    clearTimeout: () => {},
    MutationObserver: undefined
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);

  loadModule(sandbox, "hr/modules/01_state_utils.js");
  loadModule(sandbox, "hr/modules/02_employees_shell.js");
  loadModule(sandbox, "hr/modules/03_tables.js");
  loadModule(sandbox, "hr/modules/04_recruitment.js");
  loadModule(sandbox, "hr/modules/04_candidates.js");
  loadModule(sandbox, "hr/modules/06_boot.js");
  loadModule(sandbox, "hr/modules/07_candidate_actions.js");

  return { app: win.__gbHr, doc: doc, win: win, sandbox: sandbox, employees: employees, jobs: jobs, posts: posts, reviews: reviews, performance: performance };
}

async function runHr() {
  const hr = makeHr();
  const { app, doc, win, posts } = hr;

  doc.readyState = "complete";
  doc.dispatchEvent({ type: "DOMContentLoaded" });
  await flush(10);

  /* Employee directory load */
  const grid = doc.getElementById("employeeGrid");
  check(grid.querySelectorAll(".employee-card").length === 3,
    "HR employee load renders one card per /employees row");
  check(grid.textContent.indexOf("Ana Employee") !== -1 &&
    grid.textContent.indexOf("engineering") !== -1,
    "the employee card carries the name and department");
  check(doc.getElementById("hr-stat-headcount").textContent === "3",
    "loadStats counts the loaded employees");

  /* #3676 — cycle and freshness come from the scoped service payload. */
  check(read("botui/ui/suite/hr/hr.html").indexOf("Q1 2025") === -1,
    "the HR markup no longer hardcodes the Q1 2025 review cycle");
  check(doc.getElementById("hrCycle").textContent === "H2 2026 Review",
    "the declared cycle comes from the active /performance review cycle");
  check(doc.getElementById("hr-stat-reviews").textContent === "3",
    "pending reviews are scoped to the declared cycle (5 total - 2 completed)");
  check(doc.getElementById("hrUpdated").textContent === "2020-01-02 03:04",
    "Updated shows the service source time instead of the local clock");

  /* A failed refresh keeps the prior authorized snapshot and marks it stale. */
  const oldUpdated = doc.getElementById("hrUpdated").textContent;
  const oldHeadcount = doc.getElementById("hr-stat-headcount").textContent;
  const oldReqs = doc.getElementById("hrOpenPositions").textContent;
  const hrRoot = doc.querySelector('[data-gb-app="hr"]');
  const realHrApi = app.fetchApi;
  app.fetchApi = () => Promise.reject(Object.assign(new Error("API error: 503"), { status: 503 }));
  await app.loadStats();
  await flush(8);
  check(doc.getElementById("hrUpdated").textContent === oldUpdated,
    "a failed refresh preserves the prior source time");
  check(doc.getElementById("hr-stat-headcount").textContent === oldHeadcount &&
    doc.getElementById("hrOpenPositions").textContent === oldReqs,
    "a failed refresh keeps the prior dashboard counts");
  check(hrRoot.getAttribute("data-gb-state") === "stale",
    "a failed refresh marks the dashboard stale");
  check(doc.getElementById("hrSyncStatus").textContent.indexOf("Stale") !== -1,
    "a failed refresh explains that the shown data is stale");

  /* A denied refresh is a permission state, not a silent empty dashboard. */
  app.fetchApi = () => Promise.reject(Object.assign(new Error("API error: 403"), { status: 403 }));
  await app.loadStats();
  await flush(8);
  check(hrRoot.getAttribute("data-gb-state") === "permission" &&
    doc.getElementById("hrSyncStatus").textContent.indexOf("Access denied") !== -1,
    "a denied refresh renders the permission state");
  check(doc.getElementById("hrUpdated").textContent === oldUpdated,
    "a denied refresh keeps the last authorized source time");

  /* One failing endpoint is partial, not a complete aggregate. */
  app.fetchApi = (url, options) => String(url) === "/performance"
    ? realHrApi(url, options)
    : Promise.reject(Object.assign(new Error("API error: 503"), { status: 503 }));
  await app.loadStats();
  await flush(8);
  check(hrRoot.getAttribute("data-gb-state") === "partial-error" &&
    doc.getElementById("hrSyncStatus").textContent.indexOf("Partial") !== -1,
    "a partially loaded refresh renders the partial state");
  check(doc.getElementById("hr-stat-headcount").textContent === oldHeadcount,
    "a partial refresh keeps the counts it could not reload");

  app.fetchApi = realHrApi;
  await app.loadStats();
  await flush(8);
  check(hrRoot.getAttribute("data-gb-state") === null,
    "a successful refresh clears the stale/partial/denied state");

  /* Recruitment load through the shipped tab wiring */
  const recTab = doc.querySelectorAll(".tab").find((tab) => tab.dataset.tab === "recruitment");
  check(!!recTab, "the recruitment tab exists");
  recTab.click();
  await flush(8);
  check(doc.getElementById("jobList").textContent.indexOf("Backend Engineer") !== -1,
    "recruitment load renders the /recruitment position");
  check(doc.getElementById("jobList").textContent.indexOf("2 candidates") !== -1,
    "the job card shows its candidate count");
  check(doc.getElementById("pipelineGrid").textContent.indexOf("Applied") !== -1,
    "recruitment load renders the pipeline stages");

  /* Candidate review queue */
  const host = doc.getElementById("hrCandidateList");
  const detail = doc.getElementById("hrCandidateDetail");
  check(host.querySelectorAll(".hr-candidate-card").length === 2,
    "the review queue lists only the two legacy imports");
  const card = host.querySelector('.hr-candidate-card[data-contact="c1"]');
  check(!!card, "the legacy candidate is rendered as a review card");

  app.candidateActions.selectCard(card);
  check(detail.innerHTML.indexOf('data-hr-detail-action="advance"') !== -1,
    "an administrator gets the advance action beside the candidate");
  check(detail.innerHTML.indexOf('data-hr-detail-reason') !== -1,
    "the review pane carries a reason field");

  /* Disposition: request information */
  const reasonField = detail.querySelector("[data-hr-detail-reason]");
  reasonField.value = "Missing CV";
  await app.candidateActions.saveAction("request_info");
  await flush(10);
  const requested = posts.find((post) => post.body.disposition === "request_info");
  check(!!requested && requested.contactId === "c1",
    "request information posts one review for the selected candidate");
  check(!!requested && requested.body.reason === "Missing CV",
    "the disposition carries the reviewer's reason");
  check(host.textContent.indexOf("Information requested") !== -1,
    "the saved disposition is visible on the queue card");

  /* Disposition: advance to a vacancy */
  const cardAfter = host.querySelector('.hr-candidate-card[data-contact="c1"]');
  app.candidateActions.selectCard(cardAfter);
  const beforeAdvance = posts.length;
  const advanceReason = detail.querySelector("[data-hr-detail-reason]");
  advanceReason.value = "Strong fit";
  await app.candidateActions.saveAction("advance");
  await flush(6);
  check(posts.length === beforeAdvance,
    "advance does not post before a vacancy is chosen");
  const openCard = host.querySelector('.hr-candidate-card[data-contact="c1"]');
  const vacancyField = openCard.querySelector("[data-hr-vacancy-field]");
  const vacancy = openCard.querySelector("[data-hr-vacancy]");
  const disposition = openCard.querySelector("[data-hr-disposition]");
  check(!!disposition && disposition.value === "advance",
    "advance opens the disposition picker");
  check(!!vacancyField && vacancyField.hidden === false,
    "choosing advance reveals the vacancy field");
  check(!!vacancy && vacancy.disabled === false,
    "choosing advance enables the vacancy select");

  vacancy.value = "job1";
  openCard.querySelector("[data-hr-save]").click();
  await flush(10);
  const advanced = posts.find((post) => post.body.disposition === "advance");
  check(!!advanced && advanced.body.vacancy_id === "job1",
    "advance posts the chosen vacancy");
  check(!!advanced && advanced.body.reason === "Strong fit",
    "advance keeps the reviewer's reason");
  check(host.textContent.indexOf("Advanced") !== -1,
    "the advanced disposition is visible on the queue card");

  /* Denied review read */
  const realApi = app.fetchApi;
  app.fetchApi = (url, options) => String(url) === "/candidates"
    ? Promise.reject(Object.assign(new Error("API error: 403"), { status: 403 }))
    : realApi(url, options);
  await app.loadCandidates();
  await flush(8);
  check(host.textContent.indexOf("Review states are unavailable") !== -1,
    "a denied review read explains that HR access is required");
  const deniedCard = host.querySelector('.hr-candidate-card[data-contact="c1"]');
  check(!!deniedCard, "a denied review read still lists the candidate");
  app.candidateActions.selectCard(deniedCard);
  check(detail.innerHTML.indexOf("Restricted candidate profile") !== -1,
    "a denied review read opens the restricted profile");
  check(detail.innerHTML.indexOf("data-hr-detail-action=") === -1,
    "a denied review read exposes no decision buttons");
  app.fetchApi = realApi;

  /* Failed directory service */
  const realWinFetch = win.fetch;
  win.fetch = () => Promise.reject(Object.assign(new Error("HTTP 503"), { status: 503 }));
  await app.loadCandidates();
  await flush(8);
  check(host.textContent.indexOf("Service unavailable") !== -1,
    "a failed HR service renders its unavailable state");
  win.fetch = realWinFetch;

  /* Role boundary without a denied read */
  await app.loadCandidates();
  await flush(8);
  win.__GB_SESSION__ = { role: "user" };
  app.candidateActions.selectCard(host.querySelector('.hr-candidate-card[data-contact="c1"]'));
  check(detail.innerHTML.indexOf("Restricted candidate profile") !== -1,
    "a non-recruiter sees the restricted profile");
  check(detail.innerHTML.indexOf("data-hr-detail-action=") === -1,
    "a non-recruiter gets no decision buttons");
  win.__GB_SESSION__ = { role: "admin" };
}
/* ── People ─────────────────────────────────────────────────────────────── */
function makePeople() {
  const doc = createDocument();
  doc.body.innerHTML = read("botui/ui/suite/people/people.html");
  doc.readyState = "loading";
  doc.cookie = "";
  doc.head.append = function append(node) { return this.appendChild(node); };

  const people = [
    { id: "p1", firstName: "Ana", lastName: "Souza", email: "ana@acme.com", phone: "+55 11 9000-0001", company: "Acme", title: "Backend Engineer", department: "engineering", tags: ["vip"] },
    { id: "p2", firstName: "Bia", lastName: "Lima", email: "bia@globex.com", phone: "+55 11 9000-0002", company: "Globex", title: "Sales Manager", department: "sales", tags: ["lead"] },
    { id: "p3", firstName: "Caio", lastName: "Reis", email: "caio@acme.com", phone: "+55 11 9000-0003", company: "Acme", title: "Engineer", department: "engineering", tags: ["vip", "lead"] }
  ];
  let fail = false;

  function peopleFetch(url) {
    if (fail) return Promise.resolve(response(503, "service down", "text/plain"));
    return Promise.resolve(response(200, { items: people }));
  }

  const win = {
    gbT: gbT,
    __gbAppParams__: {},
    localStorage: storage(),
    sessionStorage: storage(),
    GBAppLifecycle: { begin() {} },
    fetch: peopleFetch
  };
  win.window = win;
  const sandbox = {
    window: win,
    document: doc,
    console: console,
    fetch: peopleFetch,
    localStorage: win.localStorage,
    sessionStorage: win.sessionStorage,
    GBAppLifecycle: win.GBAppLifecycle,
    gbT: gbT,
    URLSearchParams: URLSearchParams,
    setTimeout: () => 0,
    clearTimeout: () => {}
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);

  loadModule(sandbox, "js/gb-states.js");
  loadModule(sandbox, "people/modules/people-state/01_state_helpers.js");
  loadModule(sandbox, "people/modules/people-state/02_contacts.js");
  loadModule(sandbox, "people/modules/people-state/02b_contact_profile.js");
  loadModule(sandbox, "people/modules/people-state/04_profile_actions.js");
  loadModule(sandbox, "people/modules/people-state/03_directory_boot.js");

  return {
    scope: win.__peopleScope,
    doc: doc,
    setFail(value) { fail = value; }
  };
}

async function runPeople() {
  const people = makePeople();
  const { scope, doc } = people;

  doc.readyState = "complete";
  doc.dispatchEvent({ type: "DOMContentLoaded" });
  await flush(10);

  const list = doc.getElementById("contacts-list");
  check(list.querySelectorAll(".contact-card").length === 3,
    "People loads the directory and renders one card per person");
  check(list.textContent.indexOf("Ana Souza") !== -1 &&
    list.textContent.indexOf("ana@acme.com") !== -1,
    "a contact card carries the person's name and email");
  check(scope.state.contacts.length === 3,
    "the loaded directory is held in state.contacts");

  /* Directory tab */
  await scope.loadDirectory();
  await flush(6);
  const tree = doc.getElementById("directory-tree");
  check(tree.querySelectorAll(".directory-item").length === 3,
    "the Directory tab renders every person");
  check(tree.textContent.indexOf("Backend Engineer") !== -1,
    "a directory entry shows the person's job title");

  /* Search narrows the Directory tab from the shipped input handler */
  const search = doc.getElementById("people-search");
  search.value = "ana";
  search.dispatchEvent({ type: "input", target: search });
  await flush(2);
  check(tree.querySelectorAll(".directory-item").length === 1 &&
    tree.textContent.indexOf("Ana Souza") !== -1,
    "searching the Directory keeps only the matching person");

  const contactsAfterSearch = list.querySelectorAll(".contact-card").length;
  console.log("[gap] people-search leaves the Contacts list at " + contactsAfterSearch +
    " cards; applyFilters ignores filters.name, so only the server query can narrow it");

  search.value = "backend";
  search.dispatchEvent({ type: "input", target: search });
  await flush(2);
  const titleMatches = tree.querySelectorAll(".directory-item").length;
  console.log("[gap] Directory search for a job title (\"backend\") matched " + titleMatches +
    " rows; loadDirectory normalizes job_title to jobTitle and directoryMatches only reads job_title");

  /* Filter helpers */
  scope.state.filters = { name: "", email: "", company: "Acme", title: "", tags: "", source: "", status: "" };
  const byCompany = scope.applyFilters(scope.state.contacts);
  check(byCompany.length === 2 && byCompany.every((contact) => contact.company === "Acme"),
    "the company filter keeps only matching contacts");
  scope.state.filters = { name: "", email: "", company: "", title: "Engineer", tags: "", source: "", status: "" };
  const byTitle = scope.applyFilters(scope.state.contacts);
  check(byTitle.length === 2, "the title filter matches contacts by role");
  scope.state.filters = { name: "", email: "", company: "", title: "", tags: "vip,lead", source: "", status: "" };
  check(scope.applyFilters(scope.state.contacts).length === 1,
    "the tag filter requires every requested tag");

  /* Query building */
  scope.state.filters = { name: "ana", email: "", company: "Acme", title: "", tags: "", source: "", status: "" };
  const query = scope.contactsQuery();
  check(query.get("search") === "ana" && query.get("company") === "Acme",
    "search and filter values become directory query parameters");
  scope.state.filters = { name: "", email: "", company: "", title: "", tags: "", source: "", status: "" };
  scope.state.activeLetter = "all";

  /* Failed service and retry */
  people.setFail(true);
  await scope.loadContacts();
  await flush(6);
  const errorPanel = list.querySelector(".gb-states-error");
  check(!!errorPanel && list.textContent.indexOf("Contacts could not be loaded") !== -1,
    "a failed People service renders the shared error state");
  const retry = errorPanel && errorPanel.querySelector(".empty-state-action");
  check(!!retry && retry.textContent === "Try again",
    "the failed service offers a retry action");

  people.setFail(false);
  retry.click();
  await flush(12);
  check(list.querySelectorAll(".contact-card").length === 3,
    "the retry re-runs the directory load");
  check(!list.querySelector(".gb-states-error"),
    "the retry replaces the error state with the recovered list");
}
/* ── Runner ─────────────────────────────────────────────────────────────── */
(async function main() {
  await runHr();
  await runPeople();
  console.log("\n" + passed.count + " passed, " + failed.count + " failed");
  if (failed.count) {
    failed.labels.forEach((label) => console.log("  FAILED: " + label));
    process.exitCode = 1;
  }
})().catch((error) => {
  console.error(error);
  console.log("\n" + passed.count + " passed, " + (failed.count + 1) + " failed");
  process.exit(1);
});
