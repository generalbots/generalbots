/*
 * #3060 / #4853 — the shared Activity panel must survive the aggregate-only
 * Slides `/api/activity` response shape (no `.map is not a function`) while
 * keeping the raw row list for Docs and legacy array responses.
 */
"use strict";

const path = require("path");
const vm = require("vm");
const support = require("./issue_4853_slides_verified_analytics_support.js");
const check = support.check;
const read = support.read;
const SUITE = support.SUITE;

function loadActivityPanel(body) {
  const calls = [];
  const list = {
    innerHTML: "",
    insertAdjacentHTML: function (position, html) {
      this.innerHTML = position === "beforeend" ? this.innerHTML + html : html;
    }
  };
  const more = { style: {}, addEventListener: function () {} };
  const title = { textContent: "" };
  const close = { addEventListener: function () {} };
  const panel = {
    id: "",
    innerHTML: "",
    style: {},
    classList: { add: function () {}, remove: function () {} },
    setAttribute: function () {},
    querySelector: function (selector) {
      if (selector === ".gba-list") return list;
      if (selector === ".gba-more") return more;
      if (selector === ".gba-title") return title;
      if (selector === ".gba-close") return close;
      return null;
    }
  };
  const document = {
    cookie: "",
    head: { appendChild: function () {} },
    body: { appendChild: function () {} },
    createElement: function (tag) {
      if (tag === "style") return { id: "", textContent: "" };
      return panel;
    },
    getElementById: function () { return null; }
  };
  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    isFinite: isFinite,
    parseInt: parseInt,
    encodeURIComponent: encodeURIComponent,
    decodeURIComponent: decodeURIComponent,
    fetch: function (url, options) {
      calls.push({ url: url, options: options || {} });
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () { return Promise.resolve(body); }
      });
    },
    gbT: function (key, fallback) { return fallback === undefined ? key : fallback; }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(path.join(SUITE, "js", "collab-activity.js")), sandbox, {
    filename: "collab-activity.js"
  });
  sandbox.GBCollabActivity.open({
    resourceType: "slides",
    resourceId: "deck-3060",
    title: "Activity on deck"
  });
  return new Promise(function (resolve) {
    setTimeout(function () { resolve({ list: list, more: more, calls: calls }); }, 0);
  });
}

async function activityPanelChecks() {
  const aggregate = await loadActivityPanel({
    resource_type: "slides",
    resource_id: "deck-3060",
    aggregate: true,
    status: "ready",
    views: 3,
    opens: 3,
    sessions: 2,
    slideEntries: 4,
    slides: [
      { slide_id: "slide-1", order: 0, entries: 3, sessions: 2 },
      { slide_id: "slide-2", order: 1, entries: 1, sessions: 1 }
    ]
  });
  check(aggregate.calls.length === 1 && aggregate.calls[0].url.indexOf("/api/activity?") === 0,
    "slides activity panel requests the scoped activity endpoint");
  check(aggregate.list.innerHTML.indexOf("Verified share-link views") >= 0 &&
    aggregate.list.innerHTML.indexOf("Verified sessions") >= 0 &&
    aggregate.list.innerHTML.indexOf("slide-2") >= 0 &&
    aggregate.list.innerHTML.indexOf("gba-error") < 0,
    "aggregate-only slides payload renders totals and per-slide rows without TypeError");
  check(aggregate.more.style.display === "none",
    "aggregate slides activity does not expose a broken load-more cursor");

  const disabled = await loadActivityPanel({
    resource_type: "slides",
    resource_id: "deck-3060",
    aggregate: true,
    status: "disabled",
    disabled: true,
    views: 0,
    sessions: 0,
    slideEntries: 0,
    slides: []
  });
  check(disabled.list.innerHTML.indexOf("Measurement is off") >= 0 &&
    disabled.list.innerHTML.indexOf("gba-error") < 0,
    "disabled slides aggregate explains measurement is off without crashing");

  const rows = await loadActivityPanel([
    { id: "1", actor_id: "alice@example.com", actor_name: "alice@example.com",
      action: "edit", payload: {}, created_at: "2026-12-30T10:00:00Z" }
  ]);
  check(rows.list.innerHTML.indexOf("alice@example.com") >= 0 &&
    rows.list.innerHTML.indexOf("edited") >= 0 &&
    rows.list.innerHTML.indexOf("gba-error") < 0,
    "array activity responses keep rendering the raw activity rows");
}

module.exports = { activityPanelChecks: activityPanelChecks };
