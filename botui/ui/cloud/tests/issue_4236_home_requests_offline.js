"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const source = require("node:fs").readFileSync(require.resolve("../js/cloud-home-requests.js"), "utf8");
function fixture(orgs = ["a"]) {
  const calls = [], pending = [], events = {};
  let workspace = "default";
  function node() {
    return {
      children: [], attrs: {},
      setAttribute(k, v) { this.attrs[k] = v; },
      getAttribute(k) { return this.attrs[k]; },
      removeAttribute(k) { delete this.attrs[k]; },
      set textContent(value) { this.text = value; this.children = []; },
      appendChild(child) { this.children.push(child); },
      replaceChildren(child) { this.text = ""; this.children = [child]; }
    };
  }
  const button = node(), output = node();
  button.addEventListener = (_, cb) => { button.click = cb; };
  const document = {
    getElementById: id => id === "home-quotes" ? { querySelector: () => button } : output,
    createElement: node
  };
  const window = {
    GBCloudShell: { getContext: () => ({ workspace }) },
    addEventListener: (name, cb) => { events[name] = cb; },
    cloudFetch: async (path, opts) => {
      calls.push([path, opts.method, opts.cache]);
      if (path === "/api/cloud/organizations") {
        return { ok: true, json: async () => ({ organizations: orgs.map(id => ({ id })) }) };
      }
      return new Promise(resolve => pending.push((rows, ok = true) => resolve({
        ok, json: async () => ({ quote_requests: rows })
      })));
    }
  };
  vm.runInNewContext(source, { window, document });
  return { button, output, calls, pending, events,
    select(id) { workspace = id; events["gb:cloud-context-change"](); } };
}
const flush = () => new Promise(setImmediate);
const row = { org_id: "a", reference: "R1", provider: "seller", status: "submitted",
  contact_email: "private", notes: "private", idempotency_key: "private" };

test("only an explicit click reads requests and only public fields are shown", async () => {
  const h = fixture();
  assert.equal(h.calls.length, 0);
  const load = h.button.click();
  h.button.click();
  await flush();
  assert.deepEqual(h.calls, [
    ["/api/cloud/organizations", "GET", "no-store"],
    ["/api/cloud/organizations/a/private-cloud/quote-requests", "GET", "no-store"]
  ]);
  h.pending.shift()([row, { ...row, status: "future" }]);
  await load;
  const items = h.output.children[0].children.map(item => item.text);
  assert.match(items[0], /seller · R1 .*Submitted/);
  assert.match(items[1], /Status unavailable/);
  assert.doesNotMatch(items.join(" "), /private/);
  h.events.pagehide();
  assert.equal(h.output.children.length, 0);
});

test("ambiguous default, stale replies and foreign rows never display another workspace", async () => {
  const h = fixture(["a", "b"]);
  await h.button.click();
  assert.equal(h.calls.length, 1);
  assert.match(h.output.text, /select/);
  h.select("a");
  const first = h.button.click();
  await flush();
  h.select("b");
  const second = h.button.click();
  await flush();
  h.pending[1]([row]);
  await second;
  assert.match(h.output.text, /Could not load/);
  h.pending[0]([row]);
  await first;
  assert.equal(h.output.children.length, 0);
  assert.match(h.output.text, /Could not load/);
});

test("a denied request can be retried and an empty list differs from failure", async () => {
  const h = fixture();
  const first = h.button.click();
  await flush();
  h.pending.shift()([], false);
  await first;
  assert.match(h.output.text, /Could not load/);
  const second = h.button.click();
  await flush();
  h.pending.shift()([]);
  await second;
  assert.match(h.output.text, /No Private Cloud requests/);
});
