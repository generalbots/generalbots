#!/usr/bin/env node
"use strict";

/*
 * #3755 — a background Chat reconnect warning became a fixed .gb-toast in the
 * top-right corner of the desktop. With a maximized Sheet window that toast
 * covered the whole title-bar control group (App actions, Minimize,
 * Fullscreen, Close): every pointer hit landed on the warning instead of the
 * control.
 *
 * This offline contract loads the shipped Chat reconnect path in the shared
 * tiny DOM, seeds the synthetic "Disconnected from chat server" status and
 * proves:
 *   1. no desktop toast is created; the warning is a child of #chat-app, so it
 *      is clipped to the Chat window and can never enter another window's
 *      stacking context;
 *   2. the Chat banner CSS no longer uses fixed positioning and never takes
 *      pointer input;
 *   3. with a Sheet at (62,14) 1260x840 — the reproduction placement — the
 *      four header control centres still resolve to their own element or a
 *      descendant (the issue's elementFromPoint assertion);
 *   4. repeated reconnect attempts reuse one banner (dedupe), and reconnect
 *      hides it again;
 *   5. nothing is inert and the banner is a polite status region, not a modal.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3755_chat_reconnect_banner_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var h = require("./shared_ui_harness");
var assert = require("assert").strict;
var test = h.test;

var { createDocument } = require("../../../tests/lib/mini_dom.js");

var SUITE = path.resolve(__dirname, "..");
var ROOT = path.resolve(__dirname, "../../../..");

var CHAT_PARTIAL = path.join(SUITE, "partials/chat.html");
var CHAT_CSS = path.join(SUITE, "chat/chat-window.css");
var WS_A = path.join(SUITE, "chat/chat-websocket_a.js");

var VIEWPORT = { width: 1363, height: 936 };
var CONTROLS = [
  { label: "App actions", x: 1263 },
  { label: "Minimize", x: 1292 },
  { label: "Fullscreen", x: 1302 },
  { label: "Close", x: 1312 },
];
var CONTROL_Y = 31.5;

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function rect(left, top, width, height) {
  return {
    left: left,
    top: top,
    width: width,
    height: height,
    right: left + width,
    bottom: top + height,
    x: left,
    y: top,
  };
}

function inside(bounds, x, y) {
  return !!bounds && x >= bounds.left && x <= bounds.right && y >= bounds.top && y <= bounds.bottom;
}

function installRects(doc, bannerHost, placement) {
  // Reproduction geometry: Sheet at (62,14) 1260x840 over a Chat window that
  // sits behind it. The Sheet header controls are at the right edge of the
  // viewport, exactly where the old toast was painted.
  var sheetSpec = placement || { left: 62, top: 14, width: 1260, height: 840, controlY: CONTROL_Y };
  var chat = rect(8, 48, 620, 780);
  var sheet = rect(sheetSpec.left, sheetSpec.top, sheetSpec.width, sheetSpec.height);
  var chatWindow = doc.getElementById("window-chat");
  var sheetWindow = doc.getElementById("window-sheet");
  chatWindow._rect = chat;
  sheetWindow._rect = sheet;
  doc.getElementById("chat-app")._rect = rect(chat.left + 1, chat.top + 34, chat.width - 2, chat.height - 35);

  var controls = doc.querySelectorAll(".window-dot-controls [aria-label]");
  assert.strictEqual(controls.length, CONTROLS.length, "the Sheet header has four controls");
  controls.forEach(function (control, index) {
    var spec = CONTROLS[index];
    control._rect = rect(spec.x - 8, sheetSpec.controlY - 8, 16, 16);
  });

  if (bannerHost) {
    bannerHost._rect = rect(chat.left + 13, chat.top + 42, chat.width - 26, 34);
  }

  // A browser gives the topmost window the hit first. A body-level fixed toast
  // would sit above every window, so it is modelled at its CSS position.
  doc.elementFromPoint = function (x, y) {
    var banner = doc.querySelector(".chat-reconnect-banner");
    var bannerBounds = null;
    var bannerOnTop = false;
    if (banner) {
      bannerOnTop = !banner.closest("#chat-app");
      bannerBounds = bannerOnTop
        ? rect(VIEWPORT.width - 16 - 280, 16, 280, 56)
        : banner._rect;
    }
    // A body-level fixed toast sits above every window (--z-toast), so it wins
    // the hit even though the Sheet is the active window.
    if (bannerOnTop && inside(bannerBounds, x, y)) return banner;
    if (inside(sheet, x, y)) {
      for (var i = 0; i < controls.length; i += 1) {
        if (inside(controls[i]._rect, x, y)) return controls[i];
      }
      return sheetWindow;
    }
    if (inside(chat, x, y)) {
      if (inside(bannerBounds, x, y)) return banner;
      return chatWindow;
    }
    if (inside(bannerBounds, x, y)) return banner;
    return doc.body;
  };

  return { chat: chat, sheet: sheet, controls: controls };
}

function buildDocument() {
  var doc = createDocument();
  doc.body.innerHTML = [
    '<main id="desktop-content" class="workspace-v15">',
    '  <div id="window-chat" class="window-element-glass" style="z-index:101">',
    '    <div class="window-header-glass"><div class="window-title">Chat</div></div>',
    '    <div id="window-body-chat" class="window-body-glass">',
    '      <div class="gb-window-content">',
    '        <div class="chat-layout gb-app" id="chat-app" data-gb-app="chat">',
    '          <div class="chat-content-wrapper" id="chatContentWrapper">',
    '            <div class="connection-status connecting" id="connectionStatus" style="display:none" role="status" aria-live="polite">',
    '              <span class="connection-status-dot"></span>',
    '              <span class="connection-text">Connecting...</span>',
    '            </div>',
    '            <section id="messages" role="log" aria-live="polite"></section>',
    '          </div>',
    '        </div>',
    '      </div>',
    '    </div>',
    '  </div>',
    '  <div id="window-sheet" class="window-element-glass" style="z-index:102">',
    '    <div class="window-header-glass">',
    '      <div class="window-dot-controls">',
    '        <button class="window-sanity-btn" aria-label="App actions"></button>',
    '        <div class="window-dot window-dot-minimize" aria-label="Minimize"></div>',
    '        <div class="window-dot window-dot-fullscreen" aria-label="Fullscreen"></div>',
    '        <div class="window-dot window-dot-close" aria-label="Close"></div>',
    '      </div>',
    '    </div>',
    '    <div id="window-body-sheet" class="window-body-glass"><div class="gb-window-content">Sheet</div></div>',
    '  </div>',
    "</main>",
  ].join("\n");
  var status = doc.getElementById("connectionStatus");
  status.style.display = "none";
  return doc;
}

function loadChat(doc, spies) {
  var sandbox = {
    document: doc,
    console: { info: function () {}, warn: function () {}, error: function () {}, log: function () {} },
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    Promise: Promise,
  };
  sandbox.window = sandbox;
  sandbox.fetch = function () {
    return Promise.reject(new Error("offline"));
  };
  sandbox.gbT = function (key, fallback) { return fallback; };
  sandbox.GBAlerts = {
    warning: function (title, message) { spies.alerts.push([title, message]); },
    info: function (title, message) { spies.alerts.push([title, message]); },
  };
  sandbox.GBToasts = {
    show: function (title, message, kind) { spies.toasts.push([title, message, kind]); },
  };
  vm.createContext(sandbox);
  vm.runInContext(read(WS_A), sandbox, { filename: WS_A });
  return sandbox;
}

function controlHits(doc, controls) {
  return controls.map(function (control) {
    var r = control.getBoundingClientRect();
    var hit = doc.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
    return {
      label: control.getAttribute("aria-label"),
      hit: hit,
      ok: !!hit && control.contains(hit),
    };
  });
}

test("the reconnect warning is scoped to the Chat window, not a desktop toast", function () {
  var partial = read(CHAT_PARTIAL);
  var chatAt = partial.indexOf('id="chat-app"');
  var statusAt = partial.indexOf('id="connectionStatus"');
  assert.ok(chatAt >= 0 && statusAt > chatAt, "partials/chat.html keeps the status region inside #chat-app");

  var doc = buildDocument();
  var spies = { alerts: [], toasts: [] };
  var sandbox = loadChat(doc, spies);
  var geometry = installRects(doc, doc.getElementById("connectionStatus"));

  assert.strictEqual(doc.getElementById("connectionStatus").style.display, "none", "the banner starts hidden");
  sandbox.updateConnectionStatus("disconnected");
  sandbox.notify("Disconnected from chat server", "error");

  var status = doc.getElementById("connectionStatus");
  assert.strictEqual(spies.alerts.length, 0, "the reconnect status does not go through GBAlerts");
  assert.strictEqual(spies.toasts.length, 0, "the reconnect status does not create a desktop toast");
  assert.strictEqual(doc.body.querySelectorAll(".gb-toast").length, 0, "no fixed toast is appended to <body>");
  assert.strictEqual(doc.querySelectorAll(".gb-toast").length, 0, "no fixed toast exists anywhere in the document");
  assert.ok(doc.getElementById("chat-app").contains(status), "the visible warning is a descendant of #chat-app");
  assert.strictEqual(status.style.display, "flex", "the Chat window shows the warning");
  assert.ok(/reconnecting/i.test(status.textContent), "the warning keeps the reconnect message");
  assert.strictEqual(status.getAttribute("role"), "status", "the banner is a polite status region");
  assert.strictEqual(status.getAttribute("aria-modal"), null, "the banner is not a modal");

  // No full-desktop inert state: the Sheet and its controls stay interactive.
  assert.notStrictEqual(doc.getElementById("window-sheet").inert, true, "the Sheet window is not inert");
  geometry.controls.forEach(function (control) {
    assert.notStrictEqual(control.inert, true, control.getAttribute("aria-label") + " is not inert");
  });

  // The #3755 assertion: every control centre resolves to its own element or a
  // descendant, with the warning on screen and the Sheet in front.
  var hits = controlHits(doc, geometry.controls);
  hits.forEach(function (result) {
    assert.ok(result.ok, result.label + " stays hit-testable while the banner shows (hit: " +
      (result.hit && (result.hit.getAttribute("aria-label") || result.hit.className || result.hit.tagName)) + ")");
  });
  assert.ok(inside(geometry.chat, status._rect.left, status._rect.top) &&
    inside(geometry.chat, status._rect.right, status._rect.bottom),
    "the scoped banner stays inside the Chat window bounds");
  geometry.controls.forEach(function (control) {
    var r = control.getBoundingClientRect();
    assert.ok(!inside(status._rect, r.x + r.width / 2, r.y + r.height / 2),
      control.getAttribute("aria-label") + " is not covered by the Chat banner");
  });
});

test("both reported Sheet placements keep the four controls hit-testable", function () {
  // The issue measured the same failure at (62,14)/(y 31.5) and (60,55)/(y 72.5).
  [
    { left: 62, top: 14, width: 1260, height: 840, controlY: 31.5 },
    { left: 60, top: 55, width: 1260, height: 840, controlY: 72.5 },
  ].forEach(function (placement) {
    var doc = buildDocument();
    var spies = { alerts: [], toasts: [] };
    var sandbox = loadChat(doc, spies);
    var geometry = installRects(doc, doc.getElementById("connectionStatus"), placement);

    sandbox.updateConnectionStatus("disconnected");
    sandbox.notify("Disconnected from chat server", "error");
    sandbox.notify("Disconnected from chat server", "error");

    var label = placement.left + "," + placement.top;
    assert.strictEqual(doc.body.querySelectorAll(".gb-toast").length, 0, label + ": no desktop toast exists");
    controlHits(doc, geometry.controls).forEach(function (result) {
      assert.ok(result.ok, label + ": " + result.label + " stays hit-testable while the banner shows");
    });
  });
});

test("the scoped banner CSS drops fixed positioning and pointer capture", function () {
  var css = read(CHAT_CSS);
  var start = css.indexOf("#chat-app .connection-status");
  assert.ok(start >= 0, "chat-window.css scopes the connection status to #chat-app");
  var block = css.slice(start, css.indexOf("}", start));
  assert.ok(/position:\s*relative/.test(block), "the scoped status stays in the Chat window flow");
  assert.ok(!/position:\s*fixed/.test(block), "the scoped status is no longer fixed to the viewport");
  assert.ok(/transform:\s*none/.test(block), "the off-screen translate is removed");
  assert.ok(/pointer-events:\s*none/.test(block), "an informational band never captures pointer input");
  assert.ok(/z-index:\s*var\(--z-base\)/.test(block), "the banner is below windows in the stacking scale");
});

test("repeated reconnect attempts dedupe and reconnect dismisses the warning", function () {
  var doc = buildDocument();
  var spies = { alerts: [], toasts: [] };
  var sandbox = loadChat(doc, spies);
  var geometry = installRects(doc, doc.getElementById("connectionStatus"));

  sandbox.updateConnectionStatus("disconnected");
  sandbox.notify("Disconnected from chat server", "error");
  sandbox.notify("Disconnected from chat server", "error");
  sandbox.notify("Failed to connect to chat server", "error");

  assert.strictEqual(doc.querySelectorAll(".chat-reconnect-banner").length, 1,
    "repeated attempts reuse one banner instead of stacking notices");
  assert.strictEqual(doc.body.querySelectorAll(".gb-toast").length, 0,
    "dedupe never falls back to a desktop toast");
  assert.strictEqual(spies.toasts.length, 0, "no toast is shown across repeated attempts");

  sandbox.updateConnectionStatus("connected");
  var status = doc.getElementById("connectionStatus");
  assert.strictEqual(status.style.display, "none", "reconnect hides the Chat warning");
  assert.strictEqual(status.getAttribute("data-gb-connection"), null, "reconnect clears the reconnecting state");
  assert.ok(!status.classList.contains("chat-reconnect-banner"), "reconnect releases the banner class");

  // The controls remain hit-testable after recovery too.
  controlHits(doc, geometry.controls).forEach(function (result) {
    assert.ok(result.ok, result.label + " stays hit-testable after reconnect");
  });
});

test("a localized reconnect notice is routed by flag, not by an English substring", function () {
  var doc = buildDocument();
  var spies = { alerts: [], toasts: [] };
  var sandbox = loadChat(doc, spies);
  installRects(doc, doc.getElementById("connectionStatus"));

  sandbox.notify("Desconectado do servidor de chat", "error", { reconnect: true });
  var status = doc.getElementById("connectionStatus");
  assert.strictEqual(doc.body.querySelectorAll(".gb-toast").length, 0,
    "a translated reconnect notice creates no desktop toast");
  assert.strictEqual(spies.alerts.length, 0, "a translated reconnect notice does not use GBAlerts");
  assert.strictEqual(spies.toasts.length, 0, "a translated reconnect notice does not use GBToasts");
  assert.ok(doc.getElementById("chat-app").contains(status), "the translated warning stays in #chat-app");
  assert.ok(status.textContent.indexOf("Desconectado") >= 0,
    "the localized warning text is preserved in the Chat banner");
});

test("a chat without the static status region still never creates a desktop toast", function () {
  var doc = buildDocument();
  var status = doc.getElementById("connectionStatus");
  status.remove();
  var spies = { alerts: [], toasts: [] };
  var sandbox = loadChat(doc, spies);
  installRects(doc, null);

  sandbox.notify("Disconnected from chat server", "error");
  var banner = doc.querySelector(".chat-reconnect-banner");
  assert.ok(!!banner, "the fallback banner is created");
  assert.ok(doc.getElementById("chat-app").contains(banner), "the fallback banner stays inside #chat-app");
  assert.strictEqual(banner.style.display, "flex", "the fallback banner is visible");
  assert.strictEqual(doc.body.querySelectorAll(".gb-toast").length, 0, "no desktop toast is created");
  assert.strictEqual(spies.toasts.length, 0, "GBToasts.show is never called");

  sandbox.updateConnectionStatus("connected");
  assert.strictEqual(doc.querySelectorAll(".chat-reconnect-banner").length, 0,
    "reconnect removes the fallback banner");
});

h.finish();
