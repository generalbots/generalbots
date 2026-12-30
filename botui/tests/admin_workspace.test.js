"use strict";

const h = require("./shared_ui_harness");
const source = h.src("settings/main/06_users_groups.js");

class Params {
  constructor(values) {
    this.values = new Map();
    if (values) Object.keys(values).forEach(key => this.set(key, values[key]));
  }
  set(key, value) { this.values.set(String(key), String(value)); }
  toString() {
    return Array.from(this.values, ([key, value]) =>
      encodeURIComponent(key).replace(/%20/g, "+") + "=" +
      encodeURIComponent(value).replace(/%20/g, "+")).join("&");
  }
}

class Element {
  constructor() {
    this.children = [];
    this.attributes = {};
    this.isConnected = true;
    this.disabled = false;
    this.textContent = "";
  }
  append(item) { this.children.push(item); }
  replaceChildren() { this.children = []; }
  setAttribute(key, value) { this.attributes[key] = value; }
}

const createRuntime = () => {
  let responses = [];
  const calls = [];
  const document = {
    cookie: "csrf_token=sample%20value",
    createElement: () => new Element(),
  };
  const window = {
    __GBSettingsMain: { apiUrl: path => "/api/directory" + path },
    GBSession: {
      fetch: async (url, options) => {
        calls.push([url, options]);
        return responses.shift();
      },
    },
  };
  new Function("window", "document", "URLSearchParams", source)(window, document, Params);
  return {
    calls,
    document,
    setResponses(next) { responses = next; },
    api: window.__GBSettingsMain._ugCommon,
  };
};

const ok = (rows, total = 34) => ({
  ok: true,
  json: async () => ({ rows, total, per_page: 25 }),
});

h.test("administrator directory paging encodes filters and uses the session", async () => {
  const runtime = createRuntime();
  const list = new Element();
  list.nextElementSibling = new Element();
  let search = "A & B";
  const view = runtime.api.directory(
    "users", list, () => ({ q: search, status: "active" }),
    (element, rows) => { element.rows = rows; }, "empty",
  );
  runtime.setResponses([ok([{ username: "First" }])]);
  await view.load(1);
  h.assert(/workspace\/users\?page=1&q=A\+%26\+B&status=active/.test(runtime.calls[0][0]),
    "workspace filters are URL encoded");
  h.assert(runtime.calls[0][1].credentials === "same-origin", "requests use the cookie session");
  h.assert(list.rows[0].username === "First", "the current page is rendered");
  h.assert(list.nextElementSibling.children[1].disabled, "previous is disabled on page one");
  h.assert(!list.nextElementSibling.children[2].disabled, "next is enabled while rows remain");
});

h.test("stale directory responses cannot replace newer results", async () => {
  const runtime = createRuntime();
  const list = new Element();
  list.nextElementSibling = new Element();
  let search = "A";
  const view = runtime.api.directory(
    "users", list, () => ({ q: search }),
    (element, rows) => { element.rows = rows; }, "empty",
  );
  let finish;
  runtime.setResponses([new Promise(resolve => { finish = resolve; }), ok([{ username: "Latest" }], 1)]);
  const stale = view.load(2);
  search = "Latest";
  await view.load(1);
  finish(ok([{ username: "Stale" }]));
  await stale;
  h.assert(list.rows[0].username === "Latest", "late responses are ignored after a newer request");
  h.assert(list.nextElementSibling.children[2].disabled, "last-page next control is disabled");
});

h.test("forbidden directory requests show an accessible administrator message", async () => {
  const runtime = createRuntime();
  const list = new Element();
  list.nextElementSibling = new Element();
  const view = runtime.api.directory("users", list, () => ({}), () => {}, "empty");
  runtime.setResponses([{ ok: false, status: 403 }]);
  await view.load();
  h.assert(/Administrator access required/.test(list.children[0].textContent),
    "403 responses explain the admin requirement");
  h.assert(list.children[0].attributes.role === "alert", "errors are announced as alerts");
});

h.test("form requests include CSRF and minimal-response headers", async () => {
  const runtime = createRuntime();
  runtime.setResponses([{ ok: true, status: 204 }]);
  await runtime.api.request("/users/create", "POST", new Params({ username: "example" }));
  const options = runtime.calls[0][1];
  h.assert(options.headers["X-CSRF-Token"] === "sample value", "POST carries the decoded CSRF token");
  h.assert(options.headers.Prefer === "return=minimal", "form requests ask for a minimal response");
  h.assert(options.body.toString() === "username=example", "URL-encoded form data is preserved");
});

h.test("Settings directory adds paging when the list ends the card", () => {
  const runtime = createRuntime();
  const list = new Element();
  list.parentElement = new Element();
  runtime.api.directory("groups", list, () => ({}), () => {}, "empty");
  const pager = list.parentElement.children[0];
  h.assert(pager.children.length === 4, "count, previous, next and refresh are available");
});

h.finish();
