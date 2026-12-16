#!/usr/bin/env node
"use strict";

/*
 * #3707 — Chat response options.
 *
 * Offline DOM contract for the shipped #3706 composer markup and the two
 * shipped controller modules. It proves the observed defects are fixed:
 * Escape closes from the trigger and from descendants, aria-expanded tracks
 * visibility, the media selector is a 44px target, and model + response +
 * usage preferences share one named popover. On a handset the popover is a
 * modal sheet with Tab containment. No jsdom, npm, browser or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3707_chat_options_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert").strict;
var createDocument = require("../../../tests/lib/mini_dom.js").createDocument;

var SUITE = path.resolve(__dirname, "..");
var PASS = 0;
var FAIL = 0;

function test(name, fn) {
  try {
    fn();
    PASS += 1;
    console.log("PASS " + name);
  } catch (error) {
    FAIL += 1;
    console.log("FAIL " + name + " — " + (error && error.message));
  }
}

function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function fire(node, type, props) {
  var event = Object.assign({
    type: type,
    target: node,
    defaultPrevented: false,
    preventDefault: function () { this.defaultPrevented = true; },
    stopPropagation: function () { this._stopped = true; },
  }, props || {});
  node.dispatchEvent(event);
  return event;
}

function fixture() {
  var html = read("partials/chat.html");
  var formMatch = /<form class="input-container chat-composer"[\s\S]*?<\/form>/.exec(html);
  assert(formMatch, "shipped composer form is present");

  var document = createDocument();
  document.body.innerHTML = formMatch[0];
  document.readyState = "complete";

  var modelLabel = document.createElement("span");
  modelLabel.className = "gb-parity-model-btn-label";
  modelLabel.textContent = "Balanced";
  document.getElementById("chatForm").appendChild(modelLabel);
  var modelButton = document.createElement("button");
  modelButton.type = "button";
  modelButton.className = "gb-parity-model-btn";
  modelButton.textContent = "Balanced";
  document.getElementById("chatForm").appendChild(modelButton);

  var writes = 0;
  var storage = Object.create(null);
  var listeners = Object.create(null);
  var keyboard = {
    overlays: [],
    registerOverlay: function (node) {
      if (this.overlays.indexOf(node) < 0) this.overlays.push(node);
      return true;
    },
    unregisterOverlay: function (node) {
      var at = this.overlays.indexOf(node);
      if (at >= 0) this.overlays.splice(at, 1);
      return at >= 0;
    },
    topDialog: function () { return this.overlays[this.overlays.length - 1] || null; },
  };
  var webSearch = {
    enabled: true,
    isEnabled: function () { return this.enabled; },
    setEnabled: function (value) { this.enabled = !!value; },
  };

  var context = {
    console: console,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Date: Date,
    Math: Math,
    document: document,
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null; },
      setItem: function (key, value) { writes += 1; storage[key] = String(value); },
    },
    ChatState: { currentBotId: "bot", currentSessionId: "session" },
    ChatWebSearch: webSearch,
    GBKeyboard: keyboard,
    GBChatAssistantParity: {
      engine: {
        current: function () { return { label: "Balanced", scope: "machine" }; },
        destinationText: function () { return "on this computer"; },
      },
    },
    gbT: function (key, fallback) { return fallback == null ? key : fallback; },
    gbLogError: function () {},
    MutationObserver: function () {
      this.observe = function () {};
      this.disconnect = function () {};
    },
    setTimeout: function (fn) { fn(); return 1; },
    clearTimeout: function () {},
    innerWidth: 1366,
    addEventListener: function (type, fn) {
      (listeners[type] || (listeners[type] = [])).push(fn);
    },
    removeEventListener: function (type, fn) {
      listeners[type] = (listeners[type] || []).filter(function (item) { return item !== fn; });
    },
    dispatchEvent: function () {},
    matchMedia: function (query) {
      return { matches: /max-width:\s*768px/.test(query) && context.innerWidth <= 768 };
    },
  };
  context.window = context;
  context.globalThis = context;

  var sandbox = vm.createContext(context);
  vm.runInContext(read("chat/modules/46_chat_controls_core.js"), sandbox, { filename: "46_chat_controls_core.js" });
  vm.runInContext(read("chat/modules/46_chat_controls.js"), sandbox, { filename: "46_chat_controls.js" });

  var btn = document.getElementById("chatControlsBtn");
  var panel = document.getElementById("chatControlsPanel");
  var form = document.getElementById("chatForm");
  return {
    document: document,
    window: context,
    listeners: listeners,
    keyboard: keyboard,
    webSearch: webSearch,
    writes: function () { return writes; },
    resetWrites: function () { writes = 0; },
    btn: btn,
    panel: panel,
    form: form,
    textarea: document.getElementById("messageInput"),
    openKeyboard: function () { fire(btn, "click", { detail: 0 }); },
    openMouse: function () { fire(btn, "click", { detail: 1 }); },
  };
}

function panelOpen(f) {
  return f.panel.hidden !== true;
}

test("the popup starts closed and the trigger advertises it", function () {
  var f = fixture();
  assert.strictEqual(f.panel.hidden, true, "panel starts hidden");
  assert.strictEqual(f.btn.getAttribute("aria-expanded"), "false", "trigger starts collapsed");
  assert.strictEqual(f.btn.getAttribute("aria-controls"), "chatControlsPanel", "trigger points at the panel");
  assert.strictEqual(f.btn.querySelector(".chat-controls-label").textContent, "Options", "trigger is labelled");
  assert(/Web/.test(f.btn.querySelector(".chat-controls-summary").textContent), "capability summary is visible");
  assert.strictEqual(f.panel.getAttribute("role"), "dialog", "panel keeps its dialog role");
  assert.strictEqual(f.panel.getAttribute("aria-labelledby"), "chatControlsTitle", "panel has a visible name");
});

test("keyboard open focuses the current option and registers the overlay", function () {
  var f = fixture();
  f.openKeyboard();
  assert.strictEqual(panelOpen(f), true, "panel opens");
  assert.strictEqual(f.btn.getAttribute("aria-expanded"), "true", "aria-expanded follows visibility");
  assert.strictEqual(f.keyboard.topDialog(), f.panel, "GBKeyboard owns the open surface");
  assert(f.document.activeElement, "focus moved into the popup");
  assert(f.panel.contains(f.document.activeElement), "focus is inside the popup");
  assert.strictEqual(f.document.activeElement.id, "cc-web", "current option receives focus");
});

test("Escape from the trigger closes and returns focus", function () {
  var f = fixture();
  f.openKeyboard();
  f.btn.focus();
  var event = fire(f.btn, "keydown", { key: "Escape" });
  assert.strictEqual(event.defaultPrevented, true, "Escape is handled");
  assert.strictEqual(panelOpen(f), false, "panel closes");
  assert.strictEqual(f.btn.getAttribute("aria-expanded"), "false", "aria-expanded follows visibility");
  assert.strictEqual(f.document.activeElement, f.btn, "focus returns to the trigger");
  assert.strictEqual(f.keyboard.topDialog(), null, "overlay registration is released");
});

test("Escape from a descendant closes the same panel", function () {
  var f = fixture();
  f.openKeyboard();
  var media = f.panel.querySelector("#cc-media");
  media.focus();
  fire(media, "keydown", { key: "Escape" });
  assert.strictEqual(panelOpen(f), false, "panel closes from a descendant");
  assert.strictEqual(f.document.activeElement, f.btn, "focus returns to the trigger");
});

test("Escape leaves the popup when a nested surface owns focus", function () {
  var f = fixture();
  f.openKeyboard();
  var nested = f.document.createElement("div");
  nested.id = "gbParityUsageDrawer";
  var close = f.document.createElement("button");
  nested.appendChild(close);
  f.document.body.appendChild(nested);
  close.focus();
  fire(close, "keydown", { key: "Escape" });
  assert.strictEqual(panelOpen(f), true, "the lower popup stays open");
  assert.strictEqual(f.keyboard.topDialog(), f.panel, "the popup is still the registered surface");
});

test("outside dismissal keeps the draft and does not force focus back", function () {
  var f = fixture();
  f.openKeyboard();
  f.textarea.value = "keep this draft";
  var outside = f.document.createElement("div");
  f.document.body.appendChild(outside);
  outside.focus();
  fire(outside, "click", {});
  assert.strictEqual(panelOpen(f), false, "outside click closes the popup");
  assert.strictEqual(f.textarea.value, "keep this draft", "the draft is untouched");
  assert.strictEqual(f.document.activeElement, outside, "outside dismissal does not steal focus");
});

test("one control change writes one preference and opening enables nothing", function () {
  var f = fixture();
  var before = f.window.GBChatControls.getState();
  f.resetWrites();
  f.openKeyboard();
  assert.deepStrictEqual(f.window.GBChatControls.getState(), before, "opening keeps every capability as it was");
  assert.strictEqual(f.writes(), 0, "opening writes nothing");
  var web = f.panel.querySelector("#cc-web");
  web.checked = false;
  fire(web, "change", {});
  assert.strictEqual(f.writes(), 1, "one change writes one record");
  assert.strictEqual(f.window.GBChatControls.getState().web, false, "the one preference changes");
});

test("Live generation stays independent of Agent and both toggles persist separately", function () {
  var f = fixture();
  f.window.GBChatControls.setState({ agent: false, appAutomation: false });
  f.openKeyboard();
  var agent = f.panel.querySelector("#cc-agent");
  var app = f.panel.querySelector("#cc-app");
  assert.strictEqual(app.disabled, false, "Live generation remains enabled without Agent");
  assert.strictEqual(app.checked, false, "Live generation starts from its own stored value");
  app.checked = true;
  fire(app, "change", {});
  assert.strictEqual(f.window.GBChatControls.getState().appAutomation, true,
    "Live generation turns on while Agent (VM) is off");
  assert.strictEqual(f.window.GBChatControls.getState().agent, false,
    "toggling Live generation does not turn Agent on");
  agent.checked = true;
  fire(agent, "change", {});
  assert.strictEqual(f.window.GBChatControls.getState().appAutomation, true,
    "toggling Agent does not reset Live generation");
  agent.checked = false;
  fire(agent, "change", {});
  assert.strictEqual(f.window.GBChatControls.getState().appAutomation, true,
    "Agent can be switched off again without losing Live generation");
  assert.strictEqual(f.window.GBChatControls.getState().agent, false,
    "Agent keeps its own stored value");
});

test("the popup groups model, response settings, usage and tools", function () {
  var f = fixture();
  f.openKeyboard();
  var model = f.panel.querySelector("#ccModelDestination");
  var response = f.panel.querySelector("#ccResponseSettings");
  var usage = f.panel.querySelector("#ccUsageSettings");
  var tools = f.panel.querySelector("#ccMoreTools");
  assert(model && response && usage && tools, "all four sections exist");
  assert(f.panel.contains(model) && f.panel.contains(response) &&
    f.panel.contains(usage) && f.panel.contains(tools), "sections live in the popup");
  var order = Array.prototype.map.call(f.panel.children, function (child) { return child.id; });
  assert(order.indexOf("ccModelDestination") < order.indexOf("ccResponseSettings"), "Model precedes Response settings");
  assert(order.indexOf("ccResponseSettings") < order.indexOf("ccUsageSettings"), "Response settings precede Usage");
  assert(order.indexOf("ccUsageSettings") < order.indexOf("ccMoreTools"), "Usage precedes More tools");
  assert(/Balanced · on this computer/.test(f.panel.querySelector("#cc-model-summary").textContent),
    "the current model and destination are visible before submitting");
});

test("Change model closes the popup and focuses the existing model dock", function () {
  var f = fixture();
  f.openKeyboard();
  var change = f.panel.querySelector("#cc-model-change");
  fire(change, "click", {});
  assert.strictEqual(panelOpen(f), false, "the popup closes");
  assert.strictEqual(f.document.activeElement, f.document.querySelector(".gb-parity-model-btn"),
    "focus moves to the existing model dock");
});

test("a handset gets a modal sheet with Tab containment", function () {
  var f = fixture();
  f.window.innerWidth = 390;
  f.openKeyboard();
  assert(f.panel.classList.contains("is-sheet"), "the panel becomes a sheet");
  assert.strictEqual(f.panel.getAttribute("aria-modal"), "true", "the sheet is modal");
  assert.strictEqual(f.document.getElementById("chatControlsScrim").hidden, false, "the scrim is visible");
  var items = f.window.GBChatControlsCore.focusable(f.panel);
  var last = items[items.length - 1];
  last.focus();
  fire(last, "keydown", { key: "Tab" });
  assert.strictEqual(f.document.activeElement, items[0], "Tab wraps inside the sheet");
});

test("Enter inside a control never submits the composer", function () {
  var f = fixture();
  f.openKeyboard();
  var web = f.panel.querySelector("#cc-web");
  var event = fire(web, "keydown", { key: "Enter" });
  assert.strictEqual(event.defaultPrevented, true, "Enter is consumed inside the control");
});

test("44px targets and sheet styling are shipped in CSS", function () {
  var css = read("chat/chat-response-options.css");
  assert(/\.chat-controls-row\s*\{[^}]*min-height:\s*44px/.test(css), "option rows keep 44px");
  assert(/\.chat-controls-row select\s*\{[^}]*min-height:\s*44px/.test(css), "the media selector is 44px");
  assert(/\.chat-controls-model-change\s*\{[^}]*min-height:\s*44px/.test(css), "Change model is 44px");
  assert(/\.chat-controls-panel\.is-sheet\s*\{[^}]*position:\s*fixed/.test(css), "the handset sheet is fixed");
  assert(/\.chat-controls-scrim\s*\{[^}]*z-index:\s*var\(--z-modal-backdrop\)/.test(css),
    "the scrim sits below the modal sheet");
});

test("the controller uses the GB overlay owner and avoids inline display fighting hidden", function () {
  var source = read("chat/modules/46_chat_controls.js");
  assert(/GBKeyboard/.test(source) && /registerOverlay/.test(source) && /unregisterOverlay/.test(source),
    "the existing overlay owner is used");
  assert(!/panel\.style\.display\s*=\s*open/.test(source), "visibility is the hidden attribute");
  assert(/aria-expanded/.test(source), "aria-expanded is kept in sync");
});

test("the usage meta stays a direct panel child so both observers settle", function () {
  var f = fixture();
  var meta = f.document.createElement("div");
  meta.id = "gbParityComposerMeta";
  f.form.appendChild(meta);
  f.openKeyboard();
  var usage = f.panel.querySelector("#ccUsageSettings");
  var tools = f.panel.querySelector("#ccMoreTools");
  assert.strictEqual(meta.parentNode, f.panel, "meta is not nested in a section");
  assert.strictEqual(usage.nextElementSibling, meta, "meta follows the Usage heading");
  assert.strictEqual(meta.nextElementSibling, tools, "meta stays before More tools");
  f.window.GBChatControlsPanel.render();
  assert.strictEqual(meta.parentNode, f.panel, "a later render does not re-parent the meta");
  assert.strictEqual(meta.nextElementSibling, tools, "a later render keeps the order stable");
});

console.log("\n" + "=".repeat(68));
console.log("CHAT RESPONSE OPTIONS #3707 — OFFLINE RESULT");
console.log("=".repeat(68));
console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
console.log("=".repeat(68));
process.exitCode = FAIL > 0 ? 1 : 0;
