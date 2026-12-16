#!/usr/bin/env node
"use strict";

/*
 * #4047 — Share announced “Share link copied” even when there was no clipboard,
 * and hid the usable URL. Loads the shipped research/research-inline.js with a
 * synthetic result card, no navigator.clipboard, and a successful share reply.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_4047_research_share_clipboard_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SOURCE = path.resolve(__dirname, "../research/research-inline.js");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function node(tag) {
  const self = {
    tagName: String(tag || "div").toUpperCase(),
    className: "", id: "", type: "", textContent: "", innerText: "", value: "",
    readOnly: false, style: {}, hidden: false, children: [],
    setAttribute(name, value) { this[name] = value; },
    removeAttribute() {},
    addEventListener() {},
    focus() {},
    select() {},
    append() { for (const child of arguments) this.children.push(child); },
    appendChild(child) { this.children.push(child); return child; },
    insertAdjacentElement(_where, child) { this.children.push(child); return child; },
    querySelector(selector) {
      if (selector === ".research-share-link-input") {
        return this.children.find((child) => child.className === "research-share-link-input") || null;
      }
      return null;
    },
  };
  return self;
}

function boot() {
  const byId = {};
  const clicks = [];
  const document = {
    body: node("body"),
    readyState: "complete",
    getElementById(id) {
      if (!byId[id]) byId[id] = node("div");
      return byId[id];
    },
    createElement(tag) { return node(tag); },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    addEventListener(type, handler) { if (type === "click") clicks.push(handler); },
  };
  byId["search-input"] = node("textarea");
  byId["search-input"].value = "Fixture question";

  const answer = node("div");
  answer.innerText = "The answer body";
  const actions = node("div");
  actions.className = "answer-actions";
  const panelHost = {
    className: "research-share-link",
    children: [],
    append() { for (const child of arguments) this.children.push(child); },
    querySelector(selector) {
      if (selector === ".research-share-link-input") {
        return this.children.find((child) => child.className === "research-share-link-input") || null;
      }
      return null;
    },
  };
  const card = {
    className: "result-card",
    children: [answer, actions],
    querySelector(selector) {
      if (selector === ".answer-content") return answer;
      if (selector === ".answer-actions") return actions;
      if (selector === ".research-share-link") return this.children.find((child) => child.className === "research-share-link") || null;
      return null;
    },
    appendChild(child) { this.children.push(child); return child; },
    insertAdjacentElement(_where, child) { this.children.push(child); return child; },
  };
  actions.insertAdjacentElement = function (_where, child) { card.children.push(child); return child; };
  const shareButton = {
    closest(selector) {
      if (selector === ".result-card") return card;
      if (selector.indexOf("share") !== -1) return this;
      return null;
    },
  };

  const requests = [];
  const fetch = async function (url, init) {
    requests.push({ url: String(url), body: init && init.body ? JSON.parse(init.body) : null });
    return { ok: true, status: 200, json: async () => ({ ok: true, share_url: "/test/link" }) };
  };
  const window = {
    location: { origin: "https://research.test", href: "https://research.test/?q=fixture" },
    gbT(key, fallback, params) { return String(fallback == null ? key : fallback); },
    GBAppLifecycle: null,
  };
  const htmx = { on() {}, off() {}, trigger() {}, process() {} };
  const sandbox = {
    window, document, fetch, URL, URLSearchParams, navigator: {}, htmx,
    location: { origin: "https://research.test", href: "https://research.test/?q=fixture", search: "" },
    console, setTimeout, clearTimeout, JSON, Object, String, Array, WeakMap,
    Event: class Event { constructor(type) { this.type = type; } },
  };
  sandbox.window.htmx = htmx;
  sandbox.window.document = document;
  sandbox.window.navigator = sandbox.navigator;
  sandbox.window.fetch = fetch;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: SOURCE });
  return { clicks, requests, card, shareButton, byId, sandbox };
}

(async () => {
  const run = boot();
  check(run.clicks.length > 0, "the research click handler is registered");

  // Simulate the delegated click for Share across all registered handlers.
  const click = () => run.clicks.forEach((handler) => handler({ target: run.shareButton, preventDefault() {} }));
  click();
  await new Promise((resolve) => setTimeout(resolve, 20));

  const shareRequest = run.requests.find((request) => request.url === "/api/ui/research/share");
  check(Boolean(shareRequest), "Share POSTs /api/ui/research/share once");
  check(shareRequest.body.content.indexOf("The answer body") !== -1, "the answer body is shared");

  const panel = run.card.querySelector(".research-share-link");
  check(Boolean(panel), "a manual share panel is created when the clipboard is unavailable");
  const input = panel && panel.querySelector(".research-share-link-input");
  check(Boolean(input) && input.value === "https://research.test/test/link",
    "the usable URL is selectable in the panel (got " + (input && input.value) + ")");
  check(panel.children.some((child) => child.textContent === "Share link"), "the panel is labelled Share link");
  check(panel.children.some((child) => child.textContent === "Copy again"), "the panel offers Copy again");

  const toast = run.byId["research-toast"];
  check(toast && toast.textContent === "Link created. Copy it manually.",
    "the toast says the link was created, not that it was copied (got " + (toast && toast.textContent) + ")");

  // A second Share click reuses the same URL and does not create another link.
  const before = run.requests.length;
  click();
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(run.requests.length === before, "a retry reuses the created link instead of creating another");

  console.log("issue_4047_research_share_clipboard: " + passed + " checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
