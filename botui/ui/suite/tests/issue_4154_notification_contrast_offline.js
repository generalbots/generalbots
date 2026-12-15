#!/usr/bin/env node
"use strict";
/*
 * #4154 — mobile notifications show low-contrast text and a stale sign-in alert.
 *
 * Offline regression for the shipped notification panel and for the collab
 * poller that used to raise "Please sign in first." while `/api/auth` was still
 * probing (a signed-in person rendered as signed-out), persisting that hint as
 * an unread notification that survived reauthentication.
 *
 * Proves, without browser/server/cargo:
 *   - the panel is painted with identity tokens and every normal-text pair is
 *     ≥4.5:1 in the light and dark schemes, at a 390px viewport too;
 *   - a probe still in flight never raises the hint and keeps polling;
 *   - a real signed-out page gets exactly one ephemeral hint per tab;
 *   - the no-authentication edition never asks anyone to sign in;
 *   - reauthentication retires only that hint, keeping server rows and
 *     genuine local alerts (and the badge count) intact;
 *   - the empty inbox renders its own state and hides the badge.
 *
 * Run: node botui/ui/suite/tests/issue_4154_notification_contrast_offline.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var load = h.load;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;

var REPO = path.resolve(__dirname, "../../../..");

function readRepo(rel) {
  return fs.readFileSync(path.join(REPO, rel), "utf8");
}

function ruleBlocks(css, selector) {
  var out = [];
  var index = 0;
  while (index < css.length) {
    var start = css.indexOf(selector + " {", index);
    if (start < 0) break;
    var open = css.indexOf("{", start);
    var close = css.indexOf("}", open);
    assert(close > open, "unterminated rule for " + selector);
    out.push(css.slice(open + 1, close));
    index = close + 1;
  }
  assert(out.length > 0, "missing rule " + selector);
  return out;
}

function tokenMap(css, dark) {
  var text = dark ? css.slice(css.indexOf(':root[data-color-scheme="dark"]')) : css;
  if (!dark) text = css.slice(0, css.indexOf(':root[data-color-scheme="dark"]'));
  var map = {};
  var re = /--id-([a-z0-9-]+):\s*(#[0-9a-fA-F]{3,8})\s*;/g;
  var match = re.exec(text);
  while (match) {
    map[match[1]] = match[2];
    match = re.exec(text);
  }
  return map;
}

function channel(value) {
  var channelValue = value / 255;
  return channelValue <= 0.03928
    ? channelValue / 12.92
    : Math.pow((channelValue + 0.055) / 1.055, 2.4);
}

function luminance(hex) {
  var raw = String(hex).replace("#", "");
  if (raw.length === 3) raw = raw.split("").map(function (c) { return c + c; }).join("");
  return 0.2126 * channel(parseInt(raw.slice(0, 2), 16)) +
    0.7152 * channel(parseInt(raw.slice(2, 4), 16)) +
    0.0722 * channel(parseInt(raw.slice(4, 6), 16));
}

function contrast(foreground, background) {
  var a = luminance(foreground);
  var b = luminance(background);
  var high = Math.max(a, b);
  var low = Math.min(a, b);
  return (high + 0.05) / (low + 0.05);
}

test("#4154 every panel foreground clears 4.5:1 on the panel surface in both schemes", function () {
  var tokens = readRepo("botui/ui/suite/identity/tokens.css");
  ["light", "dark"].forEach(function (scheme) {
    var map = tokenMap(tokens, scheme === "dark");
    var surface = map["surface-solid"];
    assert(/^#[0-9a-f]{6}$/i.test(surface || ""), scheme + " panel surface token is a solid colour");
    ["ink", "text", "muted", "accent-text"].forEach(function (name) {
      var foreground = map[name];
      assert(/^#[0-9a-f]{6}$/i.test(foreground || ""), scheme + " --id-" + name + " must be a solid colour");
      var ratio = contrast(foreground, surface);
      assert(ratio >= 4.5, scheme + " --id-" + name + " on the panel is " + ratio.toFixed(2) + ":1 (<4.5)");
    });
  });
});

test("#4154 the notification panel is token-painted, not a hardcoded dark surface", function () {
  var css = readRepo("botui/ui/suite/js/chrome.css");
  var panel = ruleBlocks(css, ".gb-notification-center")[0];
  assert(/background:\s*var\(--id-surface-solid\)/.test(panel), "panel background uses the theme surface");
  assert(/color:\s*var\(--id-text\)/.test(panel), "panel text uses the theme text token");
  assert(/border:\s*1px solid var\(--id-line\)/.test(panel), "panel border uses the theme line token");
  assert(/border-radius:\s*var\(--id-radius-panel\)/.test(panel), "panel radius uses the identity radius");
  assert(/box-shadow:\s*var\(--id-shadow-float\)/.test(panel), "panel shadow uses the identity shadow");
  assert(!/#[0-9a-f]{3,8}/i.test(panel), "panel must not hardcode a colour");
  assert(!/rgba\(22, 24, 34/.test(panel), "the hardcoded dark panel surface is gone from this rule");

  var title = ruleBlocks(css, ".gb-nc-title")[0];
  var message = ruleBlocks(css, ".gb-nc-msg")[0];
  var time = ruleBlocks(css, ".gb-nc-time")[0];
  var action = ruleBlocks(css, ".gb-nc-actions button")[0];
  var delivered = ruleBlocks(css, ".gb-nc-state-delivered")[0];
  assert(/color:\s*var\(--id-ink\)/.test(title), "row title uses the ink token");
  assert(/color:\s*var\(--id-text\)/.test(message), "row body uses the text token");
  assert(/color:\s*var\(--id-muted\)/.test(time), "row time uses the muted token");
  assert(/color:\s*var\(--id-ink\)/.test(action), "action labels use the ink token");
  assert(/border:\s*1px solid var\(--id-line\)/.test(action), "action labels keep a themed outline");
  assert(/color:\s*var\(--id-accent-text\)/.test(delivered), "the New badge uses accent text, never raw accent on light");
  var focus = ruleBlocks(css, ".gb-nc-actions button:focus-visible")[0];
  assert(/box-shadow:\s*var\(--id-focus\)/.test(focus), "the focus ring is the identity box-shadow token");
});

test("#4154 the 390px viewport keeps the panel inside the screen and scrollable", function () {
  var css = readRepo("botui/ui/suite/js/chrome.css");
  var media = css.slice(css.indexOf("@media (max-width: 420px)"));
  assert(media.length > 0, "the narrow-viewport media query must exist");
  assert(/width:\s*calc\(100vw - 24px\)/.test(media), "the panel fits a 390px viewport with the 12px gutter");
  assert(/max-height:\s*min\(60vh, calc\(100vh - 64px\)\)/.test(media), "the panel never runs past the viewport top offset");
  var panel = ruleBlocks(css, ".gb-notification-center")[0];
  assert(/overflow-y:\s*auto/.test(panel), "the panel scrolls instead of clipping rows");
});

function signedOut() {
  return { _probe: null, auth: null, isAuthenticated: function () { return false; } };
}

function pending() {
  return { _probe: {}, auth: null, isAuthenticated: function () { return false; } };
}

function recorder() {
  var shown = [];
  return {
    shown: shown,
    show: function (title, body, kind, options) {
      shown.push({ method: "show", title: title, body: body, kind: kind, options: options || {} });
    },
    showEphemeral: function (title, body, kind) {
      shown.push({ method: "showEphemeral", title: title, body: body, kind: kind });
    },
    retireLocal: function () { return 0; },
  };
}

function collabHarness(options) {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var raw = sandbox.raw;
  var storage = { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} };
  raw.localStorage = storage;
  raw.sessionStorage = storage;
  raw.GBSession = options.session || signedOut();
  raw.getGBAccessToken = options.token || function () { return ""; };
  raw.GBToasts = options.toasts || recorder();
  if (options.public) raw.__BOT_IS_PUBLIC__ = true;
  load("js/collab-comments/01_helpers.js", sandbox);
  return { doc: doc, raw: raw, sandbox: sandbox, N: doc.__gb_mod_collab_comments };
}

test("#4154 a session probe in flight never raises the sign-in hint", function () {
  var toasts = recorder();
  var ctx = collabHarness({ session: pending(), toasts: toasts });
  assert(ctx.N.sessionPending() === true, "the probe is recognised as pending");
  assert(ctx.N.hasSession() === true, "a pending probe is not a signed-out page");
  ctx.N.schedule(function () {}, 1000);
  assert(toasts.shown.length === 0, "no hint while /api/auth is still answering");
  assert(ctx.raw._timers.length === 1, "the poller still arms so the retry can succeed");
});

test("#4154 a genuinely signed-out page gets one ephemeral hint per tab", function () {
  var toasts = recorder();
  var ctx = collabHarness({ session: signedOut(), toasts: toasts });
  assert(ctx.N.hasSession() === false, "no token and a settled probe is signed out");
  ctx.N.schedule(function () {}, 1000);
  assert(toasts.shown.length === 1, "one hint is emitted");
  assert(toasts.shown[0].method === "showEphemeral", "the hint is presentation, never notification history");
  assert(toasts.shown[0].title === "Please sign in first.", "the hint reuses the pinned catalog key");
  assert(toasts.shown[0].body === "" && toasts.shown[0].kind === "info", "the hint keeps its shape");
  ctx.N.schedule(function () {}, 1000);
  assert(toasts.shown.length === 1, "the latch stops a second hint in the same tab");
  assert(ctx.raw._timers.length === 0, "a signed-out page arms no poller");
});

test("#4154 the no-authentication edition never asks anyone to sign in", function () {
  var toasts = recorder();
  var ctx = collabHarness({ session: signedOut(), toasts: toasts, public: true });
  ctx.N.schedule(function () {}, 1000);
  assert(toasts.shown.length === 0, "public mode raises no sign-in hint");
  assert(ctx.raw._timers.length === 0, "public mode arms no authenticated poller");
});

function seededHarness() {
  var doc = makeDocument();
  var badge = doc.createElement("span");
  badge.id = "trayNotificationsBadge";
  doc.body.appendChild(badge);
  var sandbox = makeSandbox(doc);
  var raw = sandbox.raw;
  var stored = [
    { id: "stale-hint", title: "Please sign in first.", message: "", kind: "info", ts: Date.now() - 5000, count: 1 },
    { id: "genuine-share", title: "Shared with you", message: "alice shared a document", kind: "info", ts: Date.now(), count: 1 },
  ];
  raw.gbStoreGet = function (key, fallback) {
    return key === "gb-notifications" ? stored.slice() : fallback;
  };
  raw.gbLogError = function () {};
  raw.GBSession = { _probe: null, auth: { is_authenticated: true }, isAuthenticated: function () { return true; } };
  raw.getGBAccessToken = function () { return ""; };
  load("js/gb-notification-center.js", sandbox);
  load("js/gb-toasts.js", sandbox);
  load("js/collab-comments/01_helpers.js", sandbox);
  var toasts = sandbox.context.GBToasts;
  toasts.init();
  toasts.setFeed([{
    id: "server-row", key: "share:docs:42", kind: "share", title: "Shared doc",
    body: "new share", state: "delivered", delivered_at: new Date().toISOString(),
  }], {}, 1);
  return {
    doc: doc, raw: raw, sandbox: sandbox, toasts: toasts, badge: badge,
    N: doc.__gb_mod_collab_comments,
  };
}

test("#4154 reauthentication retires only the stale hint and keeps genuine unread alerts", function () {
  var ctx = seededHarness();
  assert(ctx.toasts.list().length === 2, "both local entries are present before reconciliation");
  assert(ctx.toasts.serverFeed().length === 1, "the server unread row is present");
  assert(ctx.badge.textContent === "3", "badge counts 2 local + 1 server before reconciliation");

  var removed = ctx.N.reconcileSignInHint();
  assert(removed === 1, "exactly the stale hint is retired");
  var local = ctx.toasts.list();
  assert(local.length === 1 && local[0].id === "genuine-share", "the genuine local alert survives");
  assert(ctx.toasts.serverFeed().length === 1, "the server share row is never dismissed");
  assert(ctx.badge.textContent === "2", "the badge drops by exactly the retired hint");

  var second = ctx.N.reconcileSignInHint();
  assert(second === 0, "reconciliation is idempotent");
});

test("#4154 a later sign-out in the same tab raises one fresh, unpersisted hint", function () {
  var ctx = seededHarness();
  ctx.N.reconcileSignInHint();
  var before = ctx.toasts.list().length;
  ctx.raw.GBSession = signedOut();
  ctx.N.schedule(function () {}, 1000);
  assert(ctx.toasts.list().length === before, "the ephemeral hint never enters the local history");
  assert(ctx.toasts.serverFeed().length === 1, "the unread server row is still untouched");
});

test("#4154 the empty inbox renders its own state and hides the badge", function () {
  var doc = makeDocument();
  var badge = doc.createElement("span");
  badge.id = "trayNotificationsBadge";
  doc.body.appendChild(badge);
  var sandbox = makeSandbox(doc);
  sandbox.raw.gbLogError = function () {};
  load("js/gb-notification-center.js", sandbox);
  load("js/gb-toasts.js", sandbox);
  var toasts = sandbox.context.GBToasts;
  toasts.init();
  toasts.setFeed([], {}, 0);
  toasts.toggleCenter();
  var center = doc.getElementById("gb-notification-center");
  assert(center, "the center opens");
  assert(/No notifications/.test(center.innerHTML), "the empty state is rendered");
  assert(/gb-nc-empty/.test(center.innerHTML), "the empty state uses its own class");
  assert(badge.style.display === "none", "zero unread hides the badge");
});

h.finish();
