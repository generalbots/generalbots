"use strict";
const h = require("./shared_ui_harness");

function fixture() {
  const selectors = new Map();
  function node(dataset = {}) {
    return {
      dataset, hidden: false, isConnected: true, value: "", children: [], textContent: "", handlers: {},
      classList: { add() {}, remove() {}, toggle() {} },
      append(...children) { this.children.push(...children); },
      replaceChildren(...children) { this.children = children; },
      setAttribute(key, value) { this[key] = value; }, removeAttribute(key) { delete this[key]; },
      focus() {}, addEventListener(name, fn) { this.handlers[name] = fn; },
      querySelectorAll(selector) { return selector === ".pp-tabs button" ? tabs : []; },
      querySelector(selector) {
        if (!selectors.has(selector)) selectors.set(selector, node());
        return selectors.get(selector);
      },
    };
  }
  const tabs = ["directory", "groups", "recent", "contacts"].map(view => node({ view }));
  const root = node();
  const lookup = root.querySelector;
  const requests = [];
  const sample = {
    id: "fixture-01", first_name: "Ada", last_name: "Example", email: "ada@example.invalid",
    company: "Example Research", custom_fields: { confidential: "omit" },
  };
  const data = {
    "/api/people": [sample],
    "/api/people/directory": [sample],
  };
  const headers = function (initial = {}) { this.values = new Map(Object.entries(initial)); };
  headers.prototype.get = function (key) { return this.values.get(key) || null; };
  headers.prototype.set = function (key, value) { this.values.set(key, value); };
  headers.prototype.has = function (key) { return this.values.has(key); };
  const window = {
    GBEntityChat: { open() {} },
    GBSession: {
      async fetch(url, options) {
        requests.push({ url, options });
        const route = url.split("?")[0];
        return { ok: true, headers: new headers({ "X-Total-Count": "255", "content-type": "application/json" }), json: async () => data[route] };
      },
    },
  };
  const byId = new Map();
  const document = {
    readyState: "loading", activeElement: null, cookie: "csrf_token=test",
    querySelector: () => root, querySelectorAll: () => [],
    getElementById(id) { if (!byId.has(id)) byId.set(id, node()); return byId.get(id); },
    createElement: () => node(), addEventListener(name, fn) { if (name === "DOMContentLoaded") this.ready = fn; },
  };
  class SearchParams {
    constructor() { this.values = new Map(); }
    set(key, value) { this.values.set(key, value); }
    get(key) { return this.values.get(key) || null; }
    has(key) { return this.values.has(key); }
    toString() { return Array.from(this.values, ([key, value]) => encodeURIComponent(key) + "=" + encodeURIComponent(value).replace(/%20/g, "+")).join("&"); }
  }
  const abort = function () { this.signal = {}; this.abort = function () { this.signal.aborted = true; }; };
  for (const file of [
    "people/modules/people-state/01_state_helpers.js",
    "people/modules/people-state/02_contacts.js",
    "people/modules/people-state/03_directory_boot.js",
  ]) {
    new Function("window", "document", "Headers", "URLSearchParams", "AbortController", "Option", "fetch", h.src(file))(
      window, document, headers, SearchParams, abort, function () {}, async (url, options) => {
        requests.push({ url, options });
        const route = url.split("?")[0];
        return { ok: true, headers: new headers({ "X-Total-Count": "255", "content-type": "application/json" }), json: async () => data[route] };
      },
    );
  }
  document.ready();
  return { lookup, requests, sample, window };
}

async function flush() {
  for (let i = 0; i < 12; i += 1) await Promise.resolve();
}

h.test("People loads directory data, applies current filters and sends session CSRF", async () => {
  const { requests, window } = fixture();
  await flush();
  h.assert(requests[0].url === "/api/people/directory?limit=200", "People loads the current directory endpoint");
  h.assert(window.__peopleScope.state.contacts.length === 1, "directory response populates the current contact list");

  const scope = window.__peopleScope;
  scope.state.filters = { name: "Ada", company: "Example" };
  const query = scope.contactsQuery();
  h.assert(query.get("search") === "Ada" && query.get("company") === "Example", "current filters map to supported query parameters");
  h.assert(!query.has("offset") && !query.has("letter"), "directory filter requests do not invent paging fields");

  window.showTab("recent");
  await flush();
  h.assert(requests.some(request => request.url === "/api/people" || request.url.startsWith("/api/people?recent=true")), "Recent loads current directory data");
  window.showTab("directory");
  await flush();
  h.assert(requests.some(request => request.url === "/api/people/directory?limit=500"), "Directory tab requests its supported endpoint");

  await scope.apiFetch("/api/people/fixture-01", { method: "PUT", body: "{}" });
  const write = requests.at(-1);
  h.assert(write.options.headers["X-CSRF-Token"] === "test", "profile writes include the cookie CSRF token");
});

h.finish();
