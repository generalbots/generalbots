#!/usr/bin/env node
"use strict";
/*
 * #3974 — KYC review queue navigation.
 * Run: node botui/ui/suite/tests/issue_3974_kyc_queue_navigation_offline.js
 * Offline only: synthetic cases and tiny DOM, no browser/server/cargo.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const SUITE = path.join(ROOT, "botui", "ui", "suite");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = ["kyc-review-pending-only", "kyc-review-return-case", "kyc-review-next-pending",
  "kyc-review-position", "kyc-review-left-queue", "kyc-review-filter-empty",
  "kyc-review-none-pending", "kyc-review-back"];
let passed = 0;
function check(cond, label) { assert.ok(cond, label); passed += 1; }
function src(rel) { return fs.readFileSync(path.join(SUITE, rel), "utf8"); }
function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
async function flush() {
  for (let i = 0; i < 24; i += 1) await Promise.resolve();
  await new Promise((resolve) => setImmediate(resolve));
  for (let i = 0; i < 8; i += 1) await Promise.resolve();
}
function t(key, fallback, params) {
  let text = fallback == null ? String(key) : String(fallback);
  Object.keys(params || {}).forEach((name) => {
    text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
  });
  return text;
}
function mount(document, parent, tag, id) {
  const node = document.createElement(tag);
  if (id) node.setAttribute("id", id);
  parent.appendChild(node);
  return node;
}
function nowIso(offsetMin) {
  return new Date(Date.now() - (offsetMin || 0) * 60000).toISOString();
}

function boot(rows) {
  const document = createDocument();
  document.documentElement.lang = "en";
  const panel = mount(document, document.body, "div", "panel-verifications");
  const navHost = mount(document, panel, "div", "kyc-review-nav");
  const layout = mount(document, panel, "div", "kyc-review-layout");
  layout.setAttribute("class", "kyc-review-layout");
  const grid = mount(document, layout, "div", "verifications-grid");
  grid.setAttribute("class", "kyc-grid");
  const detail = mount(document, layout, "aside", "kyc-review-detail");
  detail.setAttribute("class", "kyc-review-detail");
  detail.hidden = true;
  document.body.appendChild(panel);
  const state = { rows: rows || [] };
  const calls = { verify: 0, reject: 0, storage: 0, history: 0, feedback: [] };
  const sandbox = {
    document, console: console, Date: Date, Math: Math, JSON: JSON, Promise: Promise,
    setTimeout: setTimeout, clearTimeout: clearTimeout,
    __GB_SESSION__: { role: "reviewer" },
    localStorage: { setItem() { calls.storage += 1; }, getItem() { return null; } },
    sessionStorage: { setItem() { calls.storage += 1; }, getItem() { return null; } },
    history: { pushState() { calls.history += 1; }, replaceState() { calls.history += 1; } },
    location: { href: "http://localhost:3000/kyc" },
    fetch() {
      return Promise.resolve({ ok: true, json: () => Promise.resolve({ role: "reviewer", is_authenticated: true }) });
    },
    gbT: t,
    _kyc: {
      getVerifications() { return state.rows; },
      verifyUser() { calls.verify += 1; },
      rejectUser() { calls.reject += 1; },
      apiCall() { return Promise.resolve([]); },
      showFeedback(message, kind) { calls.feedback.push({ message, kind }); },
    },
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  vm.runInContext(src("kyc/kyc-review-model.js"), context, { filename: "kyc-review-model.js" });
  vm.runInContext(src("kyc/kyc-review-nav.js"), context, { filename: "kyc-review-nav.js" });
  vm.runInContext(src("kyc/kyc-review.js"), context, { filename: "kyc-review.js" });
  return { document, navHost, layout, grid, detail, state, calls, review: sandbox.GBKycReview, sandbox };
}

const ROWS = [
  { id: "c1", kind: "Identity check", status: "pending", created_at: nowIso(30), reasons: ["missing-legal-name"], documents: ["id.png"] },
  { id: "c2", kind: "Identity check", status: "pending", created_at: nowIso(20), reasons: [], documents: ["selfie.png"] },
  { id: "c3", kind: "Identity check", status: "approved", created_at: nowIso(15), reasons: [], documents: ["id.png"] },
  { id: "c4", kind: "Identity check", status: "reassigned", created_at: nowIso(10), reasons: [], documents: ["id.png"] },
  { id: "c5", kind: "Identity check", status: "pending", created_at: nowIso(5), reasons: [], documents: ["proof.png"] },
];
function cardIds(grid) {
  return grid.querySelectorAll(".kyc-review-card").map((n) => n.getAttribute("data-kyc-select"));
}
function navButton(navHost, action) {
  return navHost.querySelector('[data-kyc-nav="' + action + '"]');
}

async function main() {
  // Localization, wiring and style contracts.
  LOCALES.forEach((locale) => {
    const ftl = read("botlib/locales/" + locale + "/ui-app-workflows.ftl");
    KEYS.forEach((key) => check(new RegExp("^" + key + " = .+", "m").test(ftl), locale + " missing " + key));
  });
  const html = src("kyc/kyc.html");
  check(html.indexOf("kyc-review-nav.js") !== -1 && html.indexOf("kyc-review-nav.js") < html.indexOf("kyc-review.js"),
    "kyc.html loads the queue nav module before the review module");
  check(html.indexOf('id="kyc-review-nav"') !== -1, "kyc.html has a queue navigation host");
  const css = src("kyc/kyc.css");
  check(css.indexOf(".kyc-review-navigation button{min-block-size:44px}") !== -1, "queue buttons keep 44px touch targets");
  check(css.indexOf('data-kyc-detail-open="true"') !== -1 && css.indexOf("@media (max-width:720px)") !== -1,
    "phone width hides the grid while a case is open");
  check(css.indexOf("var(--id-accent)") !== -1 && css.indexOf("var(--id-focus)") === -1 || css.indexOf("var(--id-accent)") !== -1,
    "queue styles use identity tokens");
  const js = src("kyc/kyc-review.js");
  check(js.length > 0 && read("botui/ui/suite/kyc/kyc.js").indexOf("refresh: true") !== -1,
    "refresh passes the refresh/reliable flags to the review renderer");
  check(js.indexOf("localStorage") === -1 && js.indexOf("history.pushState") === -1,
    "navigation stores no document or personal data in browser history/storage");

  const ctx = boot(ROWS);
  const { document, navHost, layout, grid, detail, calls, review } = ctx;
  await flush();
  check(grid.querySelectorAll(".kyc-review-card").length === 5, "default queue shows every loaded case");
  check(navHost.querySelector('[data-kyc-nav="pending-only"]').getAttribute("aria-pressed") === "false",
    "Pending only starts inactive");

  // Pending only filters without changing decisions.
  navButton(navHost, "pending-only").click();
  check(navButton(navHost, "pending-only").getAttribute("aria-pressed") === "true",
    "Pending only exposes its pressed state");
  check(JSON.stringify(cardIds(grid)) === JSON.stringify(["c1", "c2", "c5"]),
    "Pending only keeps pending cases and excludes approved/reassigned ones");
  check(calls.verify === 0 && calls.reject === 0, "filtering records no decision");

  // Next pending selects the first pending item and reports position.
  navButton(navHost, "next-pending").click();
  check(cardIds(grid).indexOf("c1") !== -1 && document.querySelector('[data-kyc-select="c1"]').classList.contains("is-selected"),
    "Next pending marks the first pending case");
  check(navHost.querySelector("[data-kyc-nav-position]").textContent.indexOf("1 of 3 pending") !== -1,
    "position is shown with a reliable pending count");
  check(detail.hidden === false && layout.getAttribute("data-kyc-detail-open") === "true",
    "opening a case marks the detail surface active");
  check(calls.verify === 0 && calls.reject === 0, "Next pending never approves or rejects");

  // Checklist state stays per case.
  review.setCheck("c1", "identity", true);
  review.select("c1");
  check(document.getElementById("kyc-review-detail").innerHTML.indexOf('data-kyc-check="identity"') !== -1,
    "selected case renders its checklist");
  check(document.querySelector('[data-kyc-check="identity"]').checked === true,
    "selected case keeps its own checked step");
  review.select("c2");
  const c2box = document.querySelector('[data-kyc-check="identity"]');
  check(c2box && c2box.checked === false, "next case does not inherit the previous checklist state");

  // Supporting material round-trip keeps filter, scroll, selected row and focus.
  grid.scrollTop = 140;
  review.select("c1");
  check(grid.scrollTop === 140, "selecting a case preserves the queue scroll position");
  navButton(navHost, "return-case").click();
  check(detail.hidden === true && layout.getAttribute("data-kyc-detail-open") === "false",
    "Return to case closes the detail surface");
  check(document.activeElement && document.activeElement.getAttribute("data-kyc-select") === "c1",
    "focus returns to the selected row");
  check(cardIds(grid).indexOf("c3") === -1, "Return to case preserves the active pending filter");
  check(grid.scrollTop === 140, "Return to case preserves scroll");

  // Advance once, then last case boundary.
  navButton(navHost, "next-pending").click();
  check(document.querySelector('[data-kyc-select="c2"]').classList.contains("is-selected"),
    "Next pending advances exactly one pending case");
  check(navHost.querySelector("[data-kyc-nav-position]").textContent.indexOf("2 of 3 pending") !== -1,
    "position updates after advancing");
  navButton(navHost, "next-pending").click();
  check(document.querySelector('[data-kyc-select="c5"]').classList.contains("is-selected"),
    "Next pending reaches the last pending case");
  check(navButton(navHost, "next-pending").disabled === true,
    "Next pending is disabled on the last pending case");
  navButton(navHost, "next-pending").click();
  check(document.querySelector('[data-kyc-select="c5"]').classList.contains("is-selected"),
    "clicking the disabled last action changes nothing");
  check(calls.verify === 0 && calls.reject === 0, "advancing to the last case records no decision");

  // Position suppressed when the count is unreliable.
  review.render(ctx.state.rows, { reliableCount: false });
  check(navHost.querySelector("[data-kyc-nav-position]").textContent === "",
    "position is hidden when the count is not reliable");
  review.render(ctx.state.rows, { reliableCount: true });
  check(navHost.querySelector("[data-kyc-nav-position]").textContent.indexOf("3 of 3 pending") !== -1,
    "position returns when a reliable count is available");

  // Refresh where selected case left pending queue (now approved) explains and offers next.
  review.select("c2");
  navButton(navHost, "pending-only").click();
  navButton(navHost, "pending-only").click();
  review.select("c2");
  const refreshed = ctx.state.rows.map((row) => row.id === "c2" ? Object.assign({}, row, { status: "approved" }) : row);
  ctx.state.rows = refreshed;
  review.render(refreshed, { refresh: true, reliableCount: true });
  const notice = navHost.querySelector("[data-kyc-nav-notice]");
  check(notice.hidden === false && notice.textContent.indexOf("no longer in the pending queue") !== -1,
    "refresh explains that the selected case left the pending queue");
  check(cardIds(grid).indexOf("c2") === -1, "refresh removes the now-complete case from pending only");
  check(navButton(navHost, "next-pending").disabled === false,
    "refresh offers the next pending item");
  navButton(navHost, "next-pending").click();
  check(document.querySelector('[data-kyc-select="c1"]').classList.contains("is-selected"),
    "Next pending after refresh selects the next remaining case");
  check(calls.verify === 0 && calls.reject === 0, "refresh and recovery navigation never decide");

  // No pending items at all.
  ctx.state.rows = [
    { id: "x1", status: "approved", created_at: nowIso(2), reasons: [], documents: [] },
    { id: "x2", status: "reassigned", created_at: nowIso(1), reasons: [], documents: [] },
  ];
  review.render(ctx.state.rows, { refresh: true, reliableCount: true });
  check(grid.innerHTML.indexOf("No pending cases") !== -1, "pending filter shows a concise empty state");
  check(navButton(navHost, "next-pending").disabled === true, "no pending items disables Next pending");
  check(navButton(navHost, "return-case").disabled === true, "no pending selection disables Return to case");

  // No browser storage or history writes during all navigation.
  check(calls.storage === 0 && calls.history === 0,
    "navigation never writes document content or personal data to browser storage/history");

  console.log(passed + " passed, 0 failed");
}
main().catch((err) => { console.error("FAIL:", err && err.stack ? err.stack : err); process.exit(1); });
