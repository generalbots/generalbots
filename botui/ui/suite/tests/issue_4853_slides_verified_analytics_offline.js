#!/usr/bin/env node
"use strict";
/*
 * #4853 — offline regression for verified share-link viewing counts shown
 * separately from local demo analytics. Run with:
 *   node botui/ui/suite/tests/issue_4853_slides_verified_analytics_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.join(__dirname, "..");
const REPO = path.join(SUITE, "..", "..", "..");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(pathname) {
  return fs.readFileSync(pathname, "utf8");
}
function moduleSource(name) {
  return read(path.join(SUITE, "slides", "modules", name));
}
function FakeNode(tag) {
  this.tagName = String(tag || "div").toUpperCase();
  this.children = [];
  this.attributes = {};
  this.className = "";
  this.textContent = "";
  this.listeners = {};
}
FakeNode.prototype.setAttribute = function (key, value) {
  this.attributes[key] = String(value);
};
FakeNode.prototype.getAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
FakeNode.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
};
FakeNode.prototype.addEventListener = function (type, handler) {
  this.listeners[type] = this.listeners[type] || [];
  this.listeners[type].push(handler);
};

function makeSandbox() {
  const doc = {
    readyState: "loading",
    addEventListener: function () {},
    createElement: function (tag) { return new FakeNode(tag); },
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  };
  const store = {};
  const sandbox = {
    console: console,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Math: Math,
    Date: Date,
    RegExp: RegExp,
    Promise: Promise,
    Error: Error,
    isFinite: isFinite,
    isNaN: isNaN,
    parseInt: parseInt,
    encodeURIComponent: encodeURIComponent,
    decodeURIComponent: decodeURIComponent,
    document: doc,
    localStorage: {
      getItem: function (key) {
        return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null;
      },
      setItem: function (key, value) { store[key] = String(value); }
    },
    __SLIDES_PRESENTATION_ID: "deck-4853",
    gbT: function (key, fallback) { return fallback == null ? key : String(fallback); }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.__store = store;
  return vm.createContext(sandbox);
}

const context = makeSandbox();
vm.runInContext(moduleSource("66_analytics_state.js"), context, { filename: "66_analytics_state.js" });
vm.runInContext(moduleSource("67_analytics_compute.js"), context, { filename: "67_analytics_compute.js" });
const A = context.GBSlidesAnalytics;
const baseConsole = function () {};
const baseReport = function () {};
A.panels = { console: baseConsole, report: baseReport };
vm.runInContext(moduleSource("74_analytics_init.js"), context, { filename: "74_analytics_init.js" });

// State/transport boundaries.
check(A.validVerifiedDeckId("deck-4853") === "deck-4853", "real deck id accepted");
check(A.validVerifiedDeckId("current") === "" && A.validVerifiedDeckId("new") === "" &&
  A.validVerifiedDeckId("  ") === "", "placeholder deck ids never query the server");
check(A.verifiedActivityUrl("deck a", "2026-12-27T10:00:00Z").indexOf("/api/activity?") === 0 &&
  A.verifiedActivityUrl("deck a").indexOf("resource_type=slides") >= 0 &&
  A.verifiedActivityUrl("deck a").indexOf("resource_id=deck%20a") >= 0 &&
  A.verifiedActivityUrl("deck a", "cursor").indexOf("before=cursor") >= 0,
  "verified activity URL is scoped to slides and supports cursors");

const stored = A.fresh();
stored.events.push({ type: "open", viewerId: "demo-1", ts: A.BASE_TS, slide: 0, duration: 0 });
context.localStorage.setItem(A.storeKey(), JSON.stringify({
  viewers: stored.viewers,
  events: stored.events,
  verified: { status: "ready", items: [{ action: "view", actor_id: "anonymous-guest", payload: { via: "shared-link" } }] }
}));
const loaded = A.load(context.localStorage);
check(!Object.prototype.hasOwnProperty.call(A.fresh(), "verified"),
  "demo state never owns the verified snapshot");
check(!Object.prototype.hasOwnProperty.call(loaded, "verified"),
  "persisted verified snapshot is ignored on load");
check(A.verified.status === "idle", "verified snapshot starts idle");
A.save(loaded, context.localStorage);
check(read(path.join(SUITE, "slides", "modules", "66_analytics_state.js")).indexOf("persistVerified") < 0 &&
  context.localStorage.getItem(A.storeKey()).indexOf("\"verified\"") < 0,
  "verified counts are not written to local storage");

// Demo analytics remain intact and separate.
const state = A.fresh();
A.seed(state, 20);
const demoOnly = A.compute(state, A.freshVerified());
const verifiedItems = [
  { id: "1", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
    created_at: "2026-12-27T10:00:00Z" },
  { id: "2", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
    created_at: "2026-12-27T11:00:00Z" },
  { id: "3", actor_id: "alice@example.com", action: "view", payload: { via: "shared-link" },
    created_at: "2026-12-27T12:00:00Z" },
  { id: "4", actor_id: "anonymous-guest", action: "share", payload: { via: "shared-link" },
    created_at: "2026-12-27T12:00:00Z" },
  { id: "5", actor_id: "anonymous-guest", action: "view", payload: { via: "demo" },
    created_at: "2026-12-27T12:00:00Z" },
  { id: "6", actor_id: "anonymous-guest", action: "view", payload: null,
    created_at: "2026-12-27T12:00:00Z" },
  { id: "7", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
    created_at: "not-a-date" }
];
const withVerified = A.compute(state, { status: "ready", items: verifiedItems });
check(demoOnly.demo === true && demoOnly.source === "local-demo",
  "demo report is labelled as local demo");
check(withVerified.views === demoOnly.views &&
  withVerified.uniqueViewers === demoOnly.uniqueViewers &&
  withVerified.perSlide.length === demoOnly.perSlide.length,
  "verified rows never change demo metrics");
check(withVerified.verified.available === true && withVerified.verified.verified === true &&
  withVerified.verified.source === "server" && withVerified.verified.views === 3,
  "only anonymous shared-link server views are counted as verified");
check(withVerified.verified.firstView.indexOf("2026-12-27 10:00:00") === 0 &&
  withVerified.verified.lastView.indexOf("2026-12-27 11:00:00") === 0,
  "verified first/last view ignore malformed timestamps");
check(demoOnly.verified.available === false && demoOnly.verified.views === null,
  "unavailable verified source never reports a fake zero");
check(A.compute(state, { status: "ready", items: [] }).verified.views === 0,
  "an empty verified response reports zero only when server-confirmed");
check(A.compute(state, { status: "unavailable", reason: "restricted" }).verified.views === null &&
  A.compute(state, { status: "unavailable", reason: "restricted" }).verified.reason === "restricted",
  "unavailable verified source keeps its reason");

// Panel wrappers keep the verified section in both console and report.
check(A.panels.console !== baseConsole && A.panels.console.__saVerifiedWrapped === true &&
  A.panels.report !== baseReport && A.panels.report.__saVerifiedWrapped === true,
  "analytics console and report panels are wrapped");

// Helpers used to inspect rendered section keys/values.
const seenKeys = [];
const seenValues = [];
A.section = function (key) {
  seenKeys.push(key);
  return new FakeNode("section");
};
A.el = function (tag, cls, key) {
  if (key) seenKeys.push(key);
  const node = new FakeNode(tag);
  node.className = cls || "";
  return node;
};
A.metric = function (key, fallback, value) {
  seenKeys.push(key);
  seenValues.push(value);
  const node = new FakeNode("div");
  node.textContent = String(value);
  return node;
};
A.button = function (key) {
  seenKeys.push(key);
  return new FakeNode("button");
};

const host = new FakeNode("div");
A.verified = { status: "ready", items: verifiedItems, deckId: "deck-4853", fetchedAt: Date.now() };
A.renderVerifiedHost(host);
check(seenKeys.indexOf("slides-analytics-verified-title") >= 0 &&
  seenKeys.indexOf("slides-analytics-verified-note") >= 0 &&
  seenKeys.indexOf("slides-analytics-verified-views") >= 0 &&
  seenValues.indexOf(3) >= 0 &&
  host.getAttribute("data-sa-verified-state") === null &&
  host.children[0].getAttribute("data-sa-verified-state") === "ready",
  "ready section renders separated verified count and timestamps");
seenKeys.length = 0;
seenValues.length = 0;
A.verified = { status: "unavailable", reason: "restricted", items: [], fetchedAt: Date.now() };
const restrictedHost = new FakeNode("div");
A.renderVerifiedHost(restrictedHost);
check(seenKeys.indexOf("slides-analytics-verified-restricted") >= 0 &&
  seenKeys.indexOf("slides-analytics-verified-retry") >= 0 &&
  seenValues.length === 0,
  "restricted section explains access and offers retry instead of zero");

function response(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body); }
  });
}

async function fetchChecks() {
  let calls = [];
  const noDeck = await A.fetchVerified({
    deckId: "current",
    fetch: function (url, opts) { calls.push({ url: url, opts: opts }); return response(200, []); }
  });
  check(noDeck.status === "unavailable" && noDeck.reason === "no-deck" && calls.length === 0,
    "placeholder deck does not call the activity endpoint");

  A.VERIFIED_ACTIVITY_PAGE = 2;
  A.VERIFIED_MAX_PAGES = 5;
  calls = [];
  const pages = [
    response(200, [
      { id: "a", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
        created_at: "2026-12-27T10:00:00Z" },
      { id: "b", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
        created_at: "2026-12-27T09:00:00Z" }
    ]),
    response(200, [
      { id: "c", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
        created_at: "2026-12-27T08:00:00Z" }
    ])
  ];
  let pageIndex = 0;
  const ready = await A.fetchVerified({
    deckId: "deck-4853",
    fetch: function (url, opts) {
      calls.push({ url: url, opts: opts });
      return pages[pageIndex++];
    }
  });
  check(ready.status === "ready" && ready.items.length === 3 && ready.pages === 2 &&
    ready.partial === false, "verified activity paginates to the complete count");
  check(calls.length === 2 && calls[0].url.indexOf("before=") < 0 &&
    calls[1].url.indexOf("before=2026-12-27T09%3A00%3A00Z") >= 0,
    "second page sends the newest cursor");
  check(calls[0].opts.credentials === "same-origin" &&
    calls[0].opts.headers.Accept === "application/json",
    "verified activity uses the cookie session and JSON accept header");

  const restricted = await A.fetchVerified({
    deckId: "deck-4853",
    fetch: function () { return response(403, { error: "forbidden" }); }
  });
  check(restricted.status === "unavailable" && restricted.reason === "restricted" &&
    restricted.items.length === 0, "forbidden activity yields restricted state");
  const signedOut = await A.fetchVerified({
    deckId: "deck-4853",
    fetch: function () { return response(401, { error: "auth" }); }
  });
  check(signedOut.reason === "signin", "unauthenticated activity asks for sign-in");
  const failed = await A.fetchVerified({
    deckId: "deck-4853",
    fetch: function () { return Promise.reject(new Error("offline")); }
  });
  check(failed.status === "unavailable" && failed.reason === "unavailable",
    "network failure yields unavailable, not zero");
  const thrown = await A.fetchVerified({
    deckId: "deck-4853",
    fetch: function () { throw new Error("sync offline"); }
  });
  check(thrown.status === "unavailable" && thrown.reason === "unavailable",
    "synchronous fetch errors yield unavailable instead of leaving analytics loading");
  const malformed = await A.fetchVerified({
    deckId: "deck-4853",
    fetch: function () { return response(200, { error: "not an array" }); }
  });
  check(malformed.status === "unavailable" && malformed.items.length === 0,
    "malformed activity response is rejected");
  A.VERIFIED_ACTIVITY_PAGE = 200;
  A.VERIFIED_MAX_PAGES = 50;
}

async function main() {
  await fetchChecks();

  const sharedLink = read(path.join(REPO, "botserver", "crates", "botslides", "src",
    "handlers", "shared_link.rs"));
  const accessRs = read(path.join(REPO, "botserver", "crates", "botslides", "src", "access.rs"));
  const loadAt = sharedLink.indexOf("load_presentation_from_drive(drive, &owner_id");
  const recordAt = sharedLink.indexOf("record_shared_link_view");
  check(loadAt >= 0 && recordAt > loadAt,
    "shared-link handler records a view only after the deck load call");
  check(sharedLink.indexOf("ConnectInfo(addr)") >= 0 &&
    sharedLink.indexOf("addr.ip().to_string()") >= 0,
    "shared-link handler takes the client address from the socket");
  const accessProduction = accessRs.split("#[cfg(test)]")[0];
  check(accessRs.indexOf("INSERT INTO collab_activity") >= 0 &&
    accessRs.indexOf("SHARED_VIEW_RESOURCE: &str = \"slides\"") >= 0 &&
    accessRs.indexOf("SHARED_VIEW_ACTION: &str = \"view\"") >= 0 &&
    accessRs.indexOf("SHARED_VIEW_VIA: &str = \"shared-link\"") >= 0 &&
    accessRs.indexOf("serde_json::json!({ \"via\": SHARED_VIEW_VIA })") >= 0 &&
    accessProduction.indexOf("\"token\"") < 0 && accessProduction.indexOf("\"content\"") < 0,
    "verified view event is a content-free slides collab_activity row");
  const forbiddenRust = /\.unwrap\(\)|\.expect\(|panic!|#\[allow/;
  const sharedLinkProd = sharedLink.split("#[cfg(test)]")[0];
  const accessTest = accessRs.split("#[cfg(test)]")[1] || "";
  check(!forbiddenRust.test(sharedLinkProd) && !forbiddenRust.test(accessProduction) &&
    !forbiddenRust.test(accessTest),
    "changed Rust production files contain no unwrap/expect/panic/#[allow]");

  const js66 = moduleSource("66_analytics_state.js");
  const js67 = moduleSource("67_analytics_compute.js");
  const js74 = moduleSource("74_analytics_init.js");
  check(js66.indexOf("/api/activity?") >= 0 && js66.indexOf("resource_type=slides") >= 0,
    "analytics state targets the scoped slides activity endpoint");
  check(js74.indexOf("credentials: \"same-origin\"") >= 0 &&
    js74.indexOf("wrapVerifiedPanel(\"console\")") >= 0 &&
    js74.indexOf("wrapVerifiedPanel(\"report\")") >= 0,
    "init fetch uses the session cookie and wraps both report panels");
  check(js67.indexOf("demo: true") >= 0 && js67.indexOf("source: \"local-demo\"") >= 0 &&
    js67.indexOf("verified: A.summarizeVerified(verified)") >= 0,
    "compute exposes demo and verified tracks separately");

  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const keys = [
    "slides-analytics-verified-title",
    "slides-analytics-verified-note",
    "slides-analytics-verified-loading",
    "slides-analytics-verified-views",
    "slides-analytics-verified-first",
    "slides-analytics-verified-last",
    "slides-analytics-verified-none",
    "slides-analytics-verified-empty",
    "slides-analytics-verified-partial",
    "slides-analytics-verified-restricted",
    "slides-analytics-verified-signin",
    "slides-analytics-verified-no-deck",
    "slides-analytics-verified-unavailable",
    "slides-analytics-verified-retry"
  ];
  let localeOk = true;
  locales.forEach(function (locale) {
    const ftl = read(path.join(REPO, "botlib", "locales", locale, "slides-analytics.ftl"));
    keys.forEach(function (key) {
      const matches = ftl.split("\n").filter(function (line) { return line.indexOf(key + " =") === 0; });
      if (matches.length !== 1) {
        localeOk = false;
        console.error("locale " + locale + " key " + key + " count " + matches.length);
      }
    });
  });
  check(localeOk, "all ten slides-analytics locale catalogs contain each verified key once");

  const docs = read(path.join(REPO, "botbook", "src", "07-user-interface", "apps", "slides.md"));
  check(docs.indexOf("Verified share-link views") >= 0 &&
    docs.indexOf("/api/activity?resource_type=slides") >= 0 &&
    docs.indexOf("never mix with browser demo events") >= 0,
    "slides documentation describes the separate verified share-link counts");

  if (failures.length) {
    console.error("#4853 offline checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4853 offline checks passed: " + passed);
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
