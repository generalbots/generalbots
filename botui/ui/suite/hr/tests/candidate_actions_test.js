"use strict";
/*
 * #3526 — offline checks for the side-by-side candidate review.
 *
 * Run: node botui/ui/suite/hr/tests/candidate_actions_test.js
 *
 * No network, no browser and no database: the module runs in a tiny fake DOM
 * and a fake `/api/auth`, so the permission boundary and the three explicit
 * next actions are exercised without a server.
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const root = path.resolve(__dirname, "..");
const source = fs.readFileSync(path.join(root, "modules/07_candidate_actions.js"), "utf8");
const CONTACT = "50000000-0000-4000-8000-000000000001";

// -- Contract at source level ----------------------------------------------

assert.ok(source.includes("hr-restricted-profile") && source.includes("hr-profile-restricted"),
  "a denied caller gets the restricted candidate profile");
assert.ok(source.includes("hr-access-separate"),
  "the pane states that payroll/benefits access stays separate from recruitment");
assert.ok(source.includes("hr-link-hint") && source.includes("hr-request-info-hint") &&
  source.includes("hr-advance-hint"),
  "every next action carries the hint the catalog prepared");
assert.ok(source.includes("actionButton('link'") &&
  source.includes("actionButton('request_info'") &&
  source.includes("actionButton('advance'"),
  "the pane offers link, request information and advance");
assert.ok(source.includes("/api/auth") && source.includes("recheckAccess"),
  "access is re-proved against /api/auth instead of trusting stale session state");
assert.ok(!/INSERT INTO|UPDATE people|DELETE FROM|\/employees/.test(source),
  "reviewing a candidate never creates or rewrites an employee");
assert.ok(!/textarea rows="3" data-hr-detail-reason>[^<]/.test(source),
  "the reason is an empty textarea with a placeholder, not pre-filled text");

// -- Tiny fake DOM ----------------------------------------------------------

function node(text) {
  return { textContent: text };
}

function makeSandbox(role, authRole, reason) {
  const disposition = { value: "", dispatchEvent() {} };
  const card = {
    id: CONTACT,
    classList: { add() {}, remove() {} },
    getAttribute(name) { return name === "data-contact" ? card.id : ""; },
    setAttribute() {},
    removeAttribute() {},
    querySelector(selector) {
      switch (selector) {
        case ".job-title": return node("Ana Souza");
        case ".hr-review-line": return node("Needs review");
        case ".hr-review-detail": return node("");
        case ".hr-review-panel": return { open: false, scrollIntoView() {} };
        case "[data-hr-disposition]": return disposition;
        case "[data-hr-reason]": return { value: "" };
        case "[data-hr-vacancy]": return { focus() {} };
        default: return null;
      }
    },
    querySelectorAll(selector) {
      return selector === ".job-meta span"
        ? [node("Backend Engineer"), node("ana@example.com")]
        : [];
    }
  };
  const detail = {
    hidden: true,
    innerHTML: "",
    status: { textContent: "" },
    reason: { value: reason || "" },
    querySelector(selector) {
      if (selector === "[data-hr-detail-status]") return detail.status;
      if (selector === "[data-hr-detail-reason]") return detail.reason;
      return null;
    }
  };
  const list = { querySelector: () => card, querySelectorAll: () => [card] };
  const listeners = {};
  const calls = [];
  const app = {
    esc(value) {
      return String(value === null || value === undefined ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    },
    escAttr(value) { return app.esc(value); },
    async fetchApi(url, options) { calls.push({ url, options }); return {}; },
    async loadCandidates() {},
    showFeedback(message, type) { calls.push({ feedback: message, type }); }
  };
  const document = {
    readyState: "complete",
    hidden: false,
    addEventListener(name, fn) { listeners[name] = fn; },
    getElementById(id) {
      if (id === "hrCandidateDetail") return detail;
      if (id === "hrCandidateList") return list;
      return null;
    },
    querySelectorAll() { return []; },
    querySelector() { return null; }
  };
  const window = {
    gbT(key, fallback) { return fallback; },
    __gbHr: app,
    __GB_SESSION__: role ? { role } : {}
  };
  const sandbox = {
    window,
    document,
    console,
    fetch: async () => ({ ok: true, json: async () => ({ role: authRole || "" }) }),
    Event: function Event(type) { this.type = type; },
    MutationObserver: undefined
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(source, sandbox, { filename: "07_candidate_actions.js" });
  return { app, detail, card, calls, disposition, listeners, window, sandbox };
}

function flush() {
  return new Promise((resolve) => setImmediate(resolve));
}

(async function run() {
  // A denied caller sees the boundary, never the action buttons.
  const denied = makeSandbox("user", "user");
  await flush();
  denied.app.candidateActions.renderDetail(denied.card);
  assert.ok(denied.detail.innerHTML.includes("Restricted candidate profile"),
    "a non-recruiter sees the restricted profile");
  assert.ok(!denied.detail.innerHTML.includes("data-hr-detail-action="),
    "a non-recruiter gets no next-action buttons");
  assert.strictEqual(denied.app.candidateActions.canDecide(), false,
    "the user role cannot decide");

  // An administrator gets the three explicit next actions and their hints.
  const allowed = makeSandbox("admin", "admin");
  await flush();
  allowed.app.candidateActions.renderDetail(allowed.card);
  for (const action of ["link", "request_info", "advance"]) {
    assert.ok(allowed.detail.innerHTML.includes('data-hr-detail-action="' + action + '"'),
      "the administrator sees the " + action + " action");
  }
  assert.ok(allowed.detail.innerHTML.includes("Advance to a vacancy"),
    "the primary action explains what it needs");
  assert.ok(allowed.detail.innerHTML.includes('placeholder="Why this decision?"'),
    "the reason field carries a placeholder and no default text");
  assert.strictEqual(allowed.app.candidateActions.canDecide(), true,
    "the administrator may decide");

  // A card rendered without the decision form means the review read was
  // denied; the detail stays restricted even for an administrator.
  const originalQuery = allowed.card.querySelector;
  allowed.card.querySelector = (selector) =>
    selector === ".hr-review-panel" ? null : originalQuery.call(allowed.card, selector);
  allowed.app.candidateActions.renderDetail(allowed.card);
  assert.ok(allowed.detail.innerHTML.includes("Restricted candidate profile"),
    "a denied review read keeps the profile restricted");
  allowed.card.querySelector = originalQuery;

  // A missing role fails closed until /api/auth answers.
  const unknown = makeSandbox("", "");
  await flush();
  assert.strictEqual(unknown.app.candidateActions.canDecide(), false,
    "a missing session role is not an implicit permission");
  unknown.app.candidateActions.setAccess(true);
  assert.strictEqual(unknown.app.candidateActions.canDecide(), true,
    "a proved access allowance lifts the restriction");

  // /api/auth is authoritative and updates the session role.
  const rechecked = makeSandbox("", "admin");
  await flush();
  const granted = await rechecked.app.candidateActions.recheckAccess(false);
  assert.strictEqual(granted, true, "the recheck grants an administrator");
  assert.strictEqual(rechecked.window.__GB_SESSION__.role, "admin",
    "the verified role is written back to the session");

  // "Request information" records the disposition with the reviewer's reason.
  const saved = makeSandbox("admin", "admin", "Missing CV");
  await flush();
  saved.app.candidateActions.selectCard(saved.card);
  await saved.app.candidateActions.saveAction("request_info");
  const post = saved.calls.find((call) => call.url === "/candidates/" + CONTACT);
  assert.ok(post, "the action posts one review");
  assert.strictEqual(JSON.parse(post.options.body).disposition, "request_info",
    "the chosen next action is the recorded disposition");
  assert.strictEqual(JSON.parse(post.options.body).reason, "Missing CV",
    "the reviewer's reason is carried to the server");

  // "Advance" never posts without a vacancy: it opens the vacancy picker.
  const advanced = makeSandbox("admin", "admin", "Strong fit");
  await flush();
  advanced.app.candidateActions.selectCard(advanced.card);
  await advanced.app.candidateActions.saveAction("advance");
  assert.ok(!advanced.calls.some((call) => call.url === "/candidates/" + CONTACT),
    "advancing without a vacancy is not sent");
  assert.strictEqual(advanced.disposition.value, "advance",
    "advance opens the disposition picker on the card");

  console.log("[PASS] HR candidate review is side by side, actionable and role-gated");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
