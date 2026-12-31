#!/usr/bin/env node
"use strict";
/*
 * #4853 — offline regression for verified share-link viewing counts shown
 * separately from local demo analytics. Covers the shared Rust/WASM
 * summarize_slide_counts summarizer and Web Worker/client fallback, opaque
 * session/event dedupe and slide-enter events, deck measurement enablement and
 * disabled state, aggregate-only owner access without raw IP exposure, and the
 * restored Slides documentation. Helpers live beside this file so each module
 * stays inside the repository line limit. Run with:
 *   node botui/ui/suite/tests/issue_4853_slides_verified_analytics_offline.js
 */

const support = require("./issue_4853_slides_verified_analytics_support.js");
const { summarizerChecks } = require("./issue_4853_slides_verified_analytics_summarizer.js");
const { sourceChecks } = require("./issue_4853_slides_verified_analytics_sources.js");
const { activityPanelChecks } = require("./issue_4853_slides_activity_panel.js");
const check = support.check;
const read = support.read;
const FakeNode = support.FakeNode;
const SUITE = support.SUITE;
const aggregate = support.aggregate;
const fixtureAggregate = support.fixtureAggregate;
const fixtureRows = support.fixtureRows;

async function main() {
  const env = support.createHarness();
  const A = env.A;
  const context = env.context;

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
    viewers: stored.viewers, events: stored.events,
    verified: { status: "ready", items: [{ action: "view", actor_id: "anonymous-guest", payload: { via: "shared-link" } }] }
  }));
  const loaded = A.load(context.localStorage);
  check(!Object.prototype.hasOwnProperty.call(A.fresh(), "verified"), "demo state never owns verified snapshot");
  check(!Object.prototype.hasOwnProperty.call(loaded, "verified"), "persisted verified snapshot is ignored on load");
  check(A.verified.status === "idle", "verified snapshot starts idle");
  A.save(loaded, context.localStorage);
  check(read(SUITE + "/slides/modules/66_analytics_state.js").indexOf("persistVerified") < 0 &&
    context.localStorage.getItem(A.storeKey()).indexOf("\"verified\"") < 0,
    "verified counts are not written to local storage");

  // Demo analytics remain intact and separate.
  const state = A.fresh();
  A.seed(state, 20);
  const demoOnly = A.compute(state, A.freshVerified());
  const withVerified = A.compute(state, { status: "ready", items: fixtureRows });
  check(demoOnly.demo === true && demoOnly.source === "local-demo", "demo report is labelled as local demo");
  check(withVerified.views === demoOnly.views && withVerified.uniqueViewers === demoOnly.uniqueViewers &&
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
  const aggregateReport = A.compute(state, { status: "ready", aggregate: fixtureAggregate() });
  check(aggregateReport.views === demoOnly.views && aggregateReport.uniqueViewers === demoOnly.uniqueViewers &&
    aggregateReport.verified.views === 2 && aggregateReport.verified.opens === 2 &&
    aggregateReport.verified.sessions === 2 && aggregateReport.verified.slideEntries === 1 &&
    aggregateReport.verified.perSlide[1].slide_id === "slide-2" &&
    aggregateReport.verified.perSlide[1].entries === 1,
    "aggregate verified summary exposes sessions and ordered per-slide totals separately");
  const disabledReport = A.compute(state, { status: "disabled", aggregate: aggregate("disabled", 0, 0, 0, []) });
  check(disabledReport.verified.status === "disabled" && disabledReport.verified.disabled === true &&
    disabledReport.verified.available === false && disabledReport.verified.views === null &&
    disabledReport.views === demoOnly.views, "disabled measurement is explicit and separate from demo");

  // Panel wrappers keep the verified section in both console and report.
  check(A.panels.console !== env.baseConsole && A.panels.console.__saVerifiedWrapped === true &&
    A.panels.report !== env.baseReport && A.panels.report.__saVerifiedWrapped === true,
    "analytics console and report panels are wrapped");

  const seenKeys = [];
  const seenValues = [];
  A.section = function (key) { seenKeys.push(key); return new FakeNode("section"); };
  A.el = function (tag, cls, key) { if (key) seenKeys.push(key); const node = new FakeNode(tag); node.className = cls || ""; return node; };
  A.metric = function (key, fallback, value) {
    seenKeys.push(key); seenValues.push(value);
    const node = new FakeNode("div"); node.textContent = String(value); return node;
  };
  A.button = function (key) { seenKeys.push(key); return new FakeNode("button"); };
  A.listRow = function (cells) { const row = new FakeNode("div"); row.className = "sa-list-row"; row.children = cells; return row; };
  A.text = function (cls, value) { const node = new FakeNode("span"); node.className = cls || ""; node.textContent = String(value); return node; };

  const host = new FakeNode("div");
  A.verified = { status: "ready", aggregate: fixtureAggregate(), deckId: "deck-4853", fetchedAt: Date.now() };
  A.renderVerifiedHost(host);
  check(seenKeys.indexOf("slides-analytics-verified-title") >= 0 &&
    seenKeys.indexOf("slides-analytics-verified-note") >= 0 &&
    seenKeys.indexOf("slides-analytics-verified-views") >= 0 &&
    seenKeys.indexOf("slides-analytics-verified-sessions") >= 0 &&
    seenKeys.indexOf("slides-analytics-verified-slide-entries") >= 0 &&
    seenValues.indexOf(2) >= 0 && seenValues.indexOf(1) >= 0 &&
    host.getAttribute("data-sa-verified-state") === null &&
    host.children[0].getAttribute("data-sa-verified-state") === "ready",
    "ready section renders separated verified totals and per-slide rows");
  seenKeys.length = 0;
  seenValues.length = 0;
  A.verified = { status: "unavailable", reason: "restricted", items: [], fetchedAt: Date.now() };
  const restrictedHost = new FakeNode("div");
  A.renderVerifiedHost(restrictedHost);
  check(seenKeys.indexOf("slides-analytics-verified-restricted") >= 0 &&
    seenKeys.indexOf("slides-analytics-verified-retry") >= 0 && seenValues.length === 0,
    "restricted section explains access and offers retry instead of zero");
  seenKeys.length = 0;
  seenValues.length = 0;
  A.verified = { status: "disabled", aggregate: aggregate("disabled", 0, 0, 0, []), deckId: "deck-4853", fetchedAt: Date.now() };
  const disabledHost = new FakeNode("div");
  A.renderVerifiedHost(disabledHost);
  check(seenKeys.indexOf("slides-analytics-verified-disabled") >= 0 && seenValues.length === 0 &&
    disabledHost.children[0].getAttribute("data-sa-verified-state") === "disabled",
    "disabled section explains measurement is off instead of reporting zero");

  function response(status, body) {
    return Promise.resolve({ ok: status >= 200 && status < 300, status: status,
      json: function () { return Promise.resolve(body); } });
  }

  let calls = [];
  const noDeck = await A.fetchVerified({ deckId: "current",
    fetch: function (url, opts) { calls.push({ url: url, opts: opts }); return response(200, []); } });
  check(noDeck.status === "unavailable" && noDeck.reason === "no-deck" && calls.length === 0,
    "placeholder deck does not call the activity endpoint");
  calls = [];
  const ready = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function (url, opts) {
      calls.push({ url: url, opts: opts });
      return response(200, Object.assign({
        resource_type: "slides", resource_id: "deck-4853", status: "ready",
        measurement_enabled: true, sessions: 2, views: 2, opens: 2, slideEntries: 1,
        firstView: "2026-12-27T10:00:00Z", lastView: "2026-12-27T11:00:00Z",
        slides: [{ slide_id: "slide-1", order: 0, entries: 0, sessions: 0 },
          { slide_id: "slide-2", order: 1, entries: 1, sessions: 1 }]
      }, {}));
    } });
  check(ready.status === "ready" && ready.aggregate && ready.aggregate.sessions === 2 &&
    ready.aggregate.slides.length === 2 && calls.length === 1 &&
    calls[0].url.indexOf("/api/activity?") === 0 &&
    calls[0].opts.credentials === "same-origin" &&
    calls[0].opts.headers.Accept === "application/json",
    "verified aggregate fetch uses the cookie session and JSON accept header");
  const summary = A.summarizeVerified(ready);
  check(summary.views === 2 && summary.sessions === 2 && summary.slideEntries === 1 &&
    summary.firstView.indexOf("2026-12-27 10:00:00") === 0,
    "fetched aggregate keeps ordered totals and timestamps");
  const disabled = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function () { return response(200, { status: "disabled", measurement_enabled: false,
      opens: 0, sessions: 0, slides: [] }); } });
  check(disabled.status === "disabled", "disabled activity response yields explicit disabled state");
  const empty = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function () { return response(200, { status: "empty", measurement_enabled: true,
      opens: 0, sessions: 0, slideEntries: 0, slides: [] }); } });
  check(empty.status === "ready" && A.summarizeVerified(empty).views === 0 &&
    A.summarizeVerified(empty).empty === true, "enabled empty aggregate reports zero");
  const forbidden = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function () { return response(403, { error: "forbidden" }); } });
  check(forbidden.status === "unavailable" && forbidden.reason === "restricted" &&
    forbidden.items.length === 0, "forbidden activity yields restricted state");
  const signedOut = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function () { return response(401, { error: "auth" }); } });
  check(signedOut.reason === "signin", "unauthenticated activity asks for sign-in");
  const failed = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function () { return Promise.reject(new Error("offline")); } });
  check(failed.status === "unavailable" && failed.reason === "unavailable",
    "network failure yields unavailable, not zero");
  const thrown = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function () { throw new Error("sync offline"); } });
  check(thrown.status === "unavailable" && thrown.reason === "unavailable",
    "synchronous fetch errors yield unavailable instead of leaving analytics loading");
  const malformed = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function () { return response(200, { error: "not an array" }); } });
  check(malformed.status === "unavailable" && malformed.items.length === 0,
    "malformed activity response is rejected");
  A.VERIFIED_ACTIVITY_PAGE = 2;
  A.VERIFIED_MAX_PAGES = 5;
  let pageIndex = 0;
  const pages = [
    response(200, [fixtureRows[0], fixtureRows[1]]),
    response(200, [fixtureRows[2]])
  ];
  calls = [];
  const legacy = await A.fetchVerified({ deckId: "deck-4853",
    fetch: function (url) { calls.push(url); return pages[pageIndex++]; } });
  check(legacy.status === "ready" && legacy.items.length === 3 && legacy.pages === 2 &&
    legacy.partial === false && calls.length === 2 &&
    calls[1].indexOf("before=2026-12-27T11%3A00%3A00Z") >= 0,
    "legacy activity pages remain supported and cursor-paginated");

  await activityPanelChecks();
  await summarizerChecks(env);
  await sourceChecks();

  if (support.failures.length) {
    console.error("#4853 offline checks failed: " + support.failures.length +
      " (passed " + support.passedCount() + ")");
    process.exit(1);
  }
  console.log("#4853 offline checks passed: " + support.passedCount());
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
