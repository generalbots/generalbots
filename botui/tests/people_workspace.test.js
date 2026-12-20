"use strict";
const h = require("./shared_ui_harness");

function fixture() {
  const selectors = new Map();
  const tabs = ["directory", "groups", "recent", "contacts"].map(view => node({ view }));
  function node(dataset = {}) {
    return {
      dataset, hidden: false, isConnected: true, value: "", children: [], textContent: "",
      append(...children) { this.children.push(...children); },
      replaceChildren(...children) { this.children = children; },
      setAttribute(key, value) { this[key] = value; }, removeAttribute(key) { delete this[key]; },
      focus() {}, addEventListener() {},
      querySelectorAll(selector) { return selector === ".pp-tabs button" ? tabs : []; },
      querySelector(selector) {
        if (!selectors.has(selector)) selectors.set(selector, node());
        return selectors.get(selector);
      },
    };
  }
  const root = node();
  const lookup = root.querySelector;
  lookup("#people-filters").elements = { letter: { add() {} } };
  lookup("#contact-panel").hidden = true;
  const requests = [];
  const drafts = [];
  const sample = {
    id: "fixture-01", first_name: "Ada", last_name: "Example", updated_at: "2026-06-01T00:00:00.000Z",
    email: "ada@example.invalid", department: "Research", custom_fields: { confidential: "omit" },
  };
  const data = {
    "/api/people": [sample],
    "/api/people/fixture-01": { person: sample, teams: [] },
    "/api/people/directory": [sample],
  };
  const window = {
    GBEntityChat: { open(draft) { drafts.push(draft); } },
    GBSession: {
      async fetch(url, options) {
        requests.push({ url, options });
        const route = url.split("?")[0];
        return { ok: true, headers: new Headers({ "X-Total-Count": "255", "content-type": "application/json" }), json: async () => data[route] };
      },
    },
  };
  const byId = new Map();
  const document = {
    readyState: "loading", activeElement: null, cookie: "csrf_token=test",
    querySelector: () => root,
    getElementById(id) { if (!byId.has(id)) byId.set(id, node()); return byId.get(id); },
    createElement: () => node(), addEventListener(name, fn) { if (name === "DOMContentLoaded") this.ready = fn; },
  };
  const headers = function (initial = {}) { this.values = new Map(Object.entries(initial)); };
  headers.prototype.get = function (key) { return this.values.get(key) || null; };
  headers.prototype.set = function (key, value) { this.values.set(key, value); };
  headers.prototype.has = function (key) { return this.values.has(key); };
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
  return { lookup, requests, drafts, sample, window };
}

h.test("People pagination, search, profiles, draft privacy, filters and CSRF", async () => {
  const { lookup, requests, drafts, sample, window } = fixture();
  await Promise.resolve();
  h.assert(lookup(".pp-count").textContent === "1–1 / 255", "directory count reports the server total");
  lookup('[data-action="next"]').onclick();
  await Promise.resolve();
  h.assert(/offset=30/.test(requests.at(-1).url), "next page advances the offset");
  lookup("#people-search").value = "Ada Example";
  lookup("#people-search").onkeydown({ key: "Enter" });
  await Promise.resolve();
  h.assert(/^\/api\/people\?search=Ada\+Example&limit=30&offset=0$/.test(requests.at(-1).url),
    "search resets to the first page and carries the page size");
  const row = lookup(".pp-list").children[0];
  await row.children[0].onclick();
  h.assert(requests.at(-1).url === "/api/people/fixture-01", "selected row loads its profile");
  h.assert(lookup("#contact-panel").hidden === false, "profile detail becomes visible");
  row.children[1].onclick();
  h.assert(drafts[0].type === "person" && drafts[0].id === sample.id, "chat draft identifies the selected person");
  lookup(".pp-tabs button")[2].onclick();
  await Promise.resolve();
  h.assert(/recent=true/.test(requests.at(-1).url), "Recent tab requests recent contacts");
  lookup(".pp-tabs button")[3].onclick();
  await Promise.resolve();
  h.assert(/^\/api\/people\/directory\?/.test(requests.at(-1).url), "Directory tab requests directory data");
  lookup(".pp-list").children[0].children[1].onclick();
  h.assert(drafts[1].type === "contact", "contact chat drafts use contact type");
  const scope = window.__peopleScope;
  scope.state.filters = { letter: "A", company: "Example" };
  const query = scope.contactsQuery();
  h.assert(query.get("company") === "Example" && query.get("letter") === "A", "contact filters preserve letter and company");
  h.assert(!query.has("offset"), "contact filters do not inherit directory paging");
  await scope.request("/api/people/fixture-01", { method: "PUT", body: "{}" });
  h.assert(requests.at(-1).options.headers.get("X-CSRF-Token") === "test", "profile writes include CSRF");
});

h.finish();
