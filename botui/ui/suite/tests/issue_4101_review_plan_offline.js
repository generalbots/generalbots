#!/usr/bin/env node
"use strict";

/*
 * #4101 — offline regression for the Vault upcoming-review planner.
 *
 * Loads the shipped Vault modules in the shared mini-DOM against a stub of the
 * documented /api/vault/items contract. No browser, network or database: the
 * fixture carries an overdue review, one due in ten days, one in 25, an
 * unassigned record, an unscheduled record, an archived record and a second
 * workspace. Review dates live in a separate planning item, so completing or
 * rescheduling a review must never touch the record expiry.
 *
 * Run: node botui/ui/suite/tests/issue_4101_review_plan_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const { createDocument } = require(path.join(ROOT, "botui/tests/lib/mini_dom.js"));

const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const flush = async (rounds = 8) => { for (let i = 0; i < rounds; i += 1) await tick(); };
const passed = { count: 0 };
const failed = { count: 0, labels: [] };
function check(condition, label) {
  if (condition) { passed.count += 1; console.log("  ok   " + label); }
  else { failed.count += 1; failed.labels.push(label); console.log("  FAIL " + label); }
}

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const REVIEW_KEYS = [
  "vault-review-open", "vault-review-title", "vault-review-hint", "vault-review-group",
  "vault-review-group-owner", "vault-review-group-week", "vault-review-workspace",
  "vault-review-workspace-default",
  "vault-review-section-overdue", "vault-review-section-upcoming",
  "vault-review-section-unassigned", "vault-review-section-unscheduled",
  "vault-review-section-completed", "vault-review-owner", "vault-review-owner-unassigned",
  "vault-review-week", "vault-review-undated", "vault-review-due", "vault-review-expiry",
  "vault-review-no-expiry", "vault-review-unscheduled-date", "vault-review-complete",
  "vault-review-complete-label", "vault-review-completed-badge", "vault-review-date",
  "vault-review-date-label", "vault-review-preview", "vault-review-reschedule", "vault-review-reschedule-label",
  "vault-review-completed", "vault-review-rescheduled", "vault-review-date-required",
  "vault-review-save-error", "vault-review-retry", "vault-review-empty",
  "vault-review-history", "vault-review-history-completed", "vault-review-history-rescheduled",
];

function memoryStorage() {
  const map = new Map();
  return {
    getItem: (key) => (map.has(String(key)) ? map.get(String(key)) : null),
    setItem: (key, value) => map.set(String(key), String(value)),
    removeItem: (key) => map.delete(String(key)),
    clear: () => map.clear(),
  };
}

const base = new Date();
base.setHours(12, 0, 0, 0);
function day(offset) {
  const value = new Date(base);
  value.setDate(value.getDate() + offset);
  return value.getFullYear() + "-" + String(value.getMonth() + 1).padStart(2, "0") +
    "-" + String(value.getDate()).padStart(2, "0");
}
function iso(offset) {
  const value = new Date(base);
  value.setDate(value.getDate() + offset);
  return value.toISOString();
}

const items = [
  { id: "rec-overdue", name: "Northwind archive key", owner_username: "ana", status: "active",
    expires_at: iso(200), metadata: { workspace: "alpha", review_due: day(-5), review_cycle: "2026-Q1" } },
  { id: "rec-ten", name: "Contoso deploy token", owner_username: "bo", status: "active",
    expires_at: iso(120), metadata: { workspace: "alpha", review_due: day(10), review_cycle: "2026-Q1" } },
  { id: "rec-25", name: "Fabrikam mail relay", owner_username: "cy", status: "active",
    expires_at: iso(90), metadata: { workspace: "alpha", review_due: day(25), review_cycle: "2026-Q1" } },
  { id: "rec-unassigned", name: "Tailspin partner portal", owner_username: "", status: "active",
    expires_at: iso(60), metadata: { workspace: "alpha", review_due: day(3), review_cycle: "2026-Q1" } },
  { id: "rec-no-date", name: "Adventure document seal", owner_username: "ana", status: "active",
    expires_at: null, metadata: { workspace: "alpha" } },
  { id: "rec-archived", name: "Legacy archive 2019", owner_username: "ana", status: "archived",
    expires_at: iso(30), metadata: { workspace: "alpha", review_due: day(-30), review_cycle: "2025-Q4" } },
  { id: "rec-beta", name: "Beta payments gateway", owner_username: "dee", status: "active",
    expires_at: iso(150), metadata: { workspace: "beta", review_due: day(10), review_cycle: "2026-Q1" } },
  { id: "rec-protected", name: "Protected prod credential", owner_username: "ana", status: "active",
    username: "root-do-not-render", url: "https://secret.example/do-not-render",
    notes: "DO-NOT-RENDER notes", expires_at: iso(75),
    metadata: { workspace: "beta", review_due: day(12), review_cycle: "2026-Q1" } },
];

function boot(storage) {
  const document = createDocument();
  document.body.innerHTML = read("botui/ui/suite/vault/vault.html");
  const sandbox = {
    console, JSON, Date, Math, Object, Array, String, Number, Boolean, Error, RegExp,
    Promise, Map, Set, Intl, parseInt, isNaN, setTimeout, clearTimeout, document,
    localStorage: storage, sessionStorage: memoryStorage(),
    gbT: (key, fallback) => fallback,
    gbLogError() {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = function () {};
  sandbox.dispatchEvent = function () {};
  sandbox.fetch = (url) => Promise.resolve({
    ok: true,
    status: 200,
    json: () => Promise.resolve(url.indexOf("/health") !== -1 ? { state: "ok" } : { items: items }),
  });
  vm.createContext(sandbox);
  [
    "01_state.js", "02_render.js", "03_events.js", "05_triage_access.js",
    "06_review_plan.js", "07_review_plan_render.js", "99_init.js",
  ].forEach((file) => {
    vm.runInContext(read("botui/ui/suite/vault/modules/" + file), sandbox, { filename: file });
  });
  return { document, sandbox, storage, Vault: sandbox.Vault };
}

function findRow(document, key) {
  return document.querySelector('[data-vault-review-key="' + key + '"]');
}
function count(document, kind) {
  const node = document.querySelector('[data-vault-review-count="' + kind + '"]');
  return node && node.querySelector("strong") ? Number(node.querySelector("strong").textContent) : -1;
}
function sectionRows(document, kind) {
  const section = document.querySelector('[data-vault-review-section="' + kind + '"]');
  return section ? section.querySelectorAll("[data-vault-review-key]").length : -1;
}
function saved(storage) {
  const raw = storage.getItem("vault.reviewPlans.v1");
  return raw ? JSON.parse(raw) : {};
}

async function run() {
  /* Catalog and markup contract */
  REVIEW_KEYS.forEach((key) => {
    const missing = LOCALES.filter((lang) =>
      !new RegExp("^" + key + " = ", "m").test(read("botlib/locales/" + lang + "/vault.ftl")));
    check(missing.length === 0, "catalog " + key + " exists in all ten locales");
  });
  const html = read("botui/ui/suite/vault/vault.html");
  check(html.indexOf('id="vault-review-open"') !== -1 &&
    html.indexOf('aria-controls="vault-review-panel"') !== -1 &&
    html.indexOf('id="vault-review-panel"') !== -1,
    "the header toggle controls the upcoming-review panel");
  check(html.indexOf("06_review_plan.js") !== -1 && html.indexOf("07_review_plan_render.js") !== -1,
    "the review planner modules load before 99_init");
  check(/id="vault-review-summary"[^>]*role="status"[^>]*aria-live="polite"/.test(html) &&
    /id="vault-review-error"[^>]*role="alert"/.test(html),
    "counts announce politely and save failures alert");
  const css = read("botui/ui/suite/vault/vault.css");
  check(/\.vault-review-agenda\s*\{[^}]*minmax\(min\(100%,\s*17rem\)/.test(css),
    "the agenda is a list-first responsive grid");
  check(/\.vault-review-actions \.vault-btn[^{]*\{[^}]*min-height:\s*44px/s.test(css),
    "review actions keep 44px touch targets");
  check(/@media \(max-width: 600px\)[\s\S]*?\.vault-review-agenda\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)/.test(css),
    "the agenda folds to one column at 390px without page scroll");

  /* Month boundaries and local dates */
  const storage = memoryStorage();
  const env = boot(storage);
  await flush();
  const { document, Vault } = env;
  const planner = Vault.reviewPlanner;
  check(planner.localDay(new Date(2026, 0, 31, 23, 59)) === "2026-01-31",
    "local dates keep the local day across the UTC boundary");
  check(planner.bucket({ dueDate: "2026-01-31", owner: "ana", status: "open" }, "2026-02-01") === "overdue",
    "a review on the last local day of January is overdue on 1 February");
  check(planner.bucket({ dueDate: "2026-02-01", owner: "ana", status: "open" }, "2026-02-01") === "upcoming",
    "a review due today is upcoming, not overdue");
  check(planner.bucket({ dueDate: "2026-03-03", owner: "ana", status: "open" }, "2026-02-01") === "upcoming" &&
    planner.bucket({ dueDate: "2026-03-04", owner: "ana", status: "open" }, "2026-02-01") === "later",
    "the 30-day horizon is inclusive and later reviews stay out of the agenda");
  check(planner.bucket({ dueDate: "2026-02-01", owner: "", status: "open" }, "2026-02-01") === "unassigned" &&
    planner.bucket({ dueDate: "", owner: "ana", status: "open" }, "2026-02-01") === "unscheduled",
    "missing owner and missing date get their own sections");
  const seeded = planner.rows([{
    id: "rec-seed", name: "Seeded review", owner_username: "ana", status: "active",
    expires_at: iso(12), metadata: {},
  }], planner.localDay(new Date()));
  check(seeded.rows[0].dueDate === planner.localDay(new Date(iso(12))) &&
    seeded.rows[0].expiry === iso(12),
    "a record without a review date seeds the plan from expiry and keeps both columns");
  check(saved(storage)["default/rec-seed/current"] === undefined,
    "the seeded review date is a suggestion, not a saved planning item");

  /* Opening the agenda for the current workspace */
  check(document.getElementById("vault-review-panel").hidden === true,
    "the upcoming-review panel starts closed");
  document.getElementById("vault-review-open").click();
  await flush(2);
  check(document.getElementById("vault-review-panel").hidden === false &&
    document.getElementById("vault-review-open").getAttribute("aria-expanded") === "true",
    "the toggle opens the panel and exposes its state");
  check(count(document, "overdue") === 1 && count(document, "upcoming") === 2 &&
    count(document, "unassigned") === 1 && count(document, "unscheduled") === 1 &&
    count(document, "completed") === 0,
    "the agenda shows exact counts for each section");
  check(sectionRows(document, "overdue") === 1 && sectionRows(document, "upcoming") === 2 &&
    sectionRows(document, "unassigned") === 1 && sectionRows(document, "unscheduled") === 1,
    "each section lists exactly its group");
  check(!document.getElementById("vault-review-agenda").textContent.includes("Legacy archive 2019"),
    "archived records stay out of every section");
  check(document.getElementById("vault-review-agenda").textContent.includes("Northwind archive key"),
    "the display label is rendered");

  /* Owner and week grouping */
  const ownerHeadings = () => document.querySelector('[data-vault-review-section="upcoming"]')
    .querySelectorAll("h4").map((node) => node.textContent);
  check(ownerHeadings().indexOf("bo") !== -1 && ownerHeadings().indexOf("cy") !== -1,
    "owner grouping uses the permitted owner label");
  const group = document.getElementById("vault-review-group");
  group.value = "week";
  group.dispatchEvent({ type: "change", target: group });
  await flush(2);
  const weekHeadings = document.querySelector('[data-vault-review-section="upcoming"]')
    .querySelectorAll("h4").map((node) => node.textContent);
  check(weekHeadings.length > 0 && weekHeadings.every((text) => /^Week of /.test(text)),
    "week grouping labels each week locally");

  /* Workspace switching keeps each workspace's filters on return */
  const search = document.getElementById("vault-search");
  search.value = "Northwind";
  const workspace = document.getElementById("vault-review-workspace");
  workspace.value = "beta";
  workspace.dispatchEvent({ type: "change", target: workspace });
  await flush(2);
  check(document.querySelectorAll("[data-vault-review-key]").length === 2 &&
    count(document, "upcoming") === 2 && count(document, "overdue") === 0,
    "the agenda is scoped to the selected workspace");
  check(group.value === "owner", "a workspace without saved filters opens with the owner grouping");
  workspace.value = "alpha";
  workspace.dispatchEvent({ type: "change", target: workspace });
  await flush(2);
  check(group.value === "week" && count(document, "overdue") === 1,
    "returning to a workspace restores its grouping");
  check(search.value === "Northwind", "opening and switching the agenda preserves the list filters");

  /* Completing a review preserves the record expiry */
  const tenKey = "alpha/rec-ten/2026-Q1";
  const tenExpiry = Vault.state.items.filter((item) => item.id === "rec-ten")[0].expires_at;
  findRow(document, tenKey).querySelector('[data-vault-review-action="complete"]').click();
  await flush(2);
  const tenPlan = saved(storage)[tenKey];
  check(tenPlan && tenPlan.status === "completed" && tenPlan.history.length === 1 &&
    tenPlan.history[0].action === "completed",
    "completing a review stores one planning item with history");
  check(Vault.state.items.filter((item) => item.id === "rec-ten")[0].expires_at === tenExpiry,
    "completing a review leaves the underlying expiry unchanged");
  check(!findRow(document, tenKey) || findRow(document, tenKey).getAttribute("data-vault-review-status") === "completed",
    "the completed review leaves the open sections");
  check(count(document, "completed") === 1 && count(document, "upcoming") === 1,
    "the completed counter moves once and the open count drops");
  check(document.getElementById("vault-review-status").textContent.indexOf("expiry is unchanged") !== -1,
    "completion announces that the expiry is unchanged");

  /* Rescheduling updates one item and keeps history; invalid input is rejected */
  const relayKey = "alpha/rec-25/2026-Q1";
  const relayExpiry = Vault.state.items.filter((item) => item.id === "rec-25")[0].expires_at;
  const relayRow = findRow(document, relayKey);
  const relayInput = relayRow.querySelector("[data-vault-review-date]");
  relayInput.value = day(20);
  relayInput.dispatchEvent({ type: "input", target: relayInput });
  const preview = relayRow.querySelector("[data-vault-review-preview]");
  check(preview.hidden === false && preview.textContent.indexOf("Expiry stays") !== -1 &&
    preview.textContent.indexOf(planner.formatDay(day(20))) !== -1 &&
    saved(storage)[relayKey] === undefined,
    "a date change previews the new review date and the unchanged expiry before saving");
  relayRow.querySelector('[data-vault-review-action="reschedule"]').click();
  await flush(2);
  const relayPlan = saved(storage)[relayKey];
  check(relayPlan && relayPlan.dueDate === day(20) && relayPlan.history.length === 1 &&
    relayPlan.history[0].action === "rescheduled" && relayPlan.history[0].from === day(25),
    "rescheduling updates the same planning item and retains history");
  check(Vault.state.items.filter((item) => item.id === "rec-25")[0].expires_at === relayExpiry,
    "rescheduling a review leaves the underlying expiry unchanged");
  check(Object.keys(saved(storage)).filter((key) => key.indexOf("alpha/rec-25/") === 0).length === 1,
    "a record and due cycle keep exactly one planning item");
  const overdueRow = findRow(document, "alpha/rec-overdue/2026-Q1");
  overdueRow.querySelector("[data-vault-review-date]").value = "";
  overdueRow.querySelector('[data-vault-review-action="reschedule"]').click();
  await flush(2);
  check(document.getElementById("vault-review-error").textContent.indexOf("Choose a review date") !== -1 &&
    saved(storage)["alpha/rec-overdue/2026-Q1"] === undefined,
    "an invalid date is rejected without saving");

  /* A failed save is retryable and never shows a false success */
  let failNext = true;
  const originalSet = storage.setItem;
  storage.setItem = function (key, value) {
    if (failNext) { failNext = false; throw new Error("quota"); }
    return originalSet.call(storage, key, value);
  };
  const overdueKey = "alpha/rec-overdue/2026-Q1";
  findRow(document, overdueKey).querySelector('[data-vault-review-action="complete"]').click();
  await flush(2);
  check(saved(storage)[overdueKey] === undefined && document.getElementById("vault-review-retry").hidden === false,
    "a failed save keeps the change pending with a retry action");
  check(document.getElementById("vault-review-error").textContent.indexOf("was not saved") !== -1 &&
    document.getElementById("vault-review-status").textContent.indexOf("Review completed") === -1,
    "a failed save reports the failure instead of a false success");
  document.getElementById("vault-review-retry").click();
  await flush(2);
  check(saved(storage)[overdueKey].status === "completed" &&
    document.getElementById("vault-review-error").hidden === true &&
    document.getElementById("vault-review-retry").hidden === true,
    "retry applies the pending change and clears the failure");

  /* No duplicate reminders and no protected content */
  for (let index = 0; index < 3; index += 1) Vault.reviewPlanner.render();
  await flush(2);
  check(document.querySelectorAll('[data-vault-review-key="' + tenKey + '"]').length === 1,
    "repeated renders never duplicate a review row");
  check(saved(storage)[overdueKey].history.length === 1,
    "retrying once appends history once");
  workspace.value = "beta";
  workspace.dispatchEvent({ type: "change", target: workspace });
  await flush(2);
  const panelText = document.getElementById("vault-review-panel").textContent +
    document.getElementById("vault-review-status").textContent;
  check(!/DO-NOT-RENDER|root-do-not-render|secret\.example/.test(panelText),
    "previews, labels and announcements exclude protected content");
  const betaRow = findRow(document, "beta/rec-protected/2026-Q1");
  check(!!betaRow && betaRow.querySelector('[data-vault-review-action="complete"]')
    .getAttribute("aria-label").indexOf("Protected prod credential") !== -1,
    "review actions carry an accessible label built from the display label");
}

(async function main() {
  await run();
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
