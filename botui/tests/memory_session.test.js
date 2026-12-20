"use strict";
const h = require("./shared_ui_harness");

function fixture(fetch) {
  const calls = [];
  const window = {};
  const document = {
    cookie: "csrf_token=fallback",
    getElementById: () => null,
    querySelector: () => null,
    addEventListener() {},
  };
  const Headers = function (initial = {}) { this.values = new Map(Object.entries(initial)); };
  Headers.prototype.get = function (key) { return this.values.get(key) || null; };
  Headers.prototype.set = function (key, value) { this.values.set(key, value); };
  Headers.prototype.has = function (key) { return this.values.has(key); };
  const sessionFetch = async (url, options) => {
    calls.push({ url, options });
    return { ok: true, json: async () => ({ items: [] }) };
  };
  const state = h.src("memory/memory-state.js");
  const review = h.src("memory/memory-review.js");
  new Function("window", "document", "Headers", "fetch", "sessionStorage", state + "\n" + review)(
    window, document, Headers, fetch || sessionFetch, {
      getItem: () => null, setItem() {}, removeItem() {},
    },
  );
  return { calls, document, window, Headers, sessionFetch };
}

h.test("Memory reopens idempotently and uses session headers for reads and writes", async () => {
  const runtime = fixture();
  const state = runtime.window.GBMemory.state;
  new Function("window", "document", "Headers", "fetch", "sessionStorage", h.src("memory/memory-state.js"))(
    runtime.window, runtime.document, runtime.Headers, runtime.sessionFetch, { getItem: () => null, setItem() {}, removeItem() {} },
  );
  runtime.window.GBSession = { fetch: runtime.sessionFetch };
  runtime.window.GBSecurity = { buildAuthHeaders: headers => { headers["X-CSRF-Token"] = "current"; return headers; } };
  for (const method of ["GET", "POST", "PUT", "DELETE"]) {
    await runtime.window.GBMemory.api("/api/memory/items", { method });
    const { options } = runtime.calls.at(-1);
    h.assert(!options.headers.Authorization, "Memory does not send bearer tokens");
    h.assert(options.headers["X-CSRF-Token"] === "current", "session requests use current CSRF headers");
  }
  h.assert(runtime.calls.length === 4, "reopening Memory does not duplicate its API client");
});

h.test("Memory fallback uses security headers and propagates denied requests", async () => {
  const calls = [];
  const runtime = fixture(async (url, options) => {
    calls.push({ url, options });
    if (url.endsWith("/denied")) return { ok: false, status: 401, json: async () => ({}) };
    return { ok: true, json: async () => ({ items: [] }) };
  });
  runtime.window.GBSecurity = { buildAuthHeaders: headers => { headers["X-CSRF-Token"] = "current"; return headers; } };
  await runtime.window.GBMemory.api("/api/memory/import", { method: "POST", body: "{}" });
  h.assert(calls[0].options.headers["X-CSRF-Token"] === "current", "fallback fetch uses current security headers");
  h.assert(calls[0].options.credentials === "same-origin", "fallback fetch uses the cookie session");
  h.assert(calls[0].options.headers["Content-Type"] === "application/json", "JSON writes set content type");
  let denied = false;
  try { await runtime.window.GBMemory.api("/denied"); } catch (error) { denied = /401/.test(error.message); }
  h.assert(denied, "a 401 response is propagated to the caller");
});

h.test("cancelling a Memory forget never sends a write", () => {
  const runtime = fixture();
  runtime.window.GBMemory.state.items = [{ id: "item", content: "fixture" }];
  runtime.window.GBMemory.state.selectedId = "item";
  runtime.window.GBMemoryReview.openForget();
  h.assert(runtime.window.GBMemory.state.forgetOpen, "forget confirmation opens");
  runtime.window.GBMemoryReview.cancelForget();
  h.assert(!runtime.window.GBMemory.state.forgetOpen, "cancel closes confirmation");
  h.assert(runtime.calls.length === 0, "cancel sends no DELETE request");
});

h.finish();
