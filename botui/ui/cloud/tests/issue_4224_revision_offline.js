"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const tick = () => new Promise(resolve => setImmediate(resolve));

function fixture() {
  const nodes = {};
  for (const id of ["provider-form", "provider-list", "reload-providers-btn", "provider-id",
    "expected-revision", "provider-display-name", "provider-slug"]) {
    nodes[id] = { value: "", addEventListener(name, fn) { this[name] = fn; } };
  }
  const state = { revision: 4, writes: [], calls: [], denied: false };
  const provider = () => ({ id: "p1", revision: state.revision, display_name: "Sample", slug: "sample" });
  const document = {
    getElementById: id => nodes[id],
    addEventListener(name, fn) { this[name] = fn; }
  };
  async function fetch(url, init) {
    state.calls.push(url);
    let data = { providers: [provider()] };
    if (init.method === "PUT") {
      const body = JSON.parse(init.body);
      state.writes.push(body);
      if (body.expected_revision !== state.revision) return response(409, { error: "stale_revision" });
      state.revision++;
      data = { provider: provider() };
      state.revision++; // concurrent edit committed before the list refresh
    }
    return state.denied ? response(403, {}) : response(200, data);
  }
  function response(status, data) {
    return { ok: status === 200, status, text: async () => JSON.stringify(data) };
  }
  vm.runInNewContext(fs.readFileSync(require.resolve("../js/cloud-saas-providers.js"), "utf8"),
    { window: {}, document, fetch });
  document.DOMContentLoaded();
  return { state, nodes, edit() {
    nodes["provider-list"].click({ target: { closest: selector => selector === "[data-provider-action]"
      ? { dataset: { id: "p1", providerAction: "edit" } } : null } });
  } };
}

test("list reload cannot silently rebase a stale provider draft", async () => {
  const { state, nodes, edit } = fixture();
  await tick();
  edit();
  nodes["provider-display-name"].value = "Draft";
  state.revision = 5;
  nodes["reload-providers-btn"].click();
  await tick();
  nodes["provider-form"].submit({ preventDefault() {} });
  await tick();
  assert.equal(state.writes[0].expected_revision, 4);
  assert.equal(nodes["provider-display-name"].value, "Draft");
  edit();
  assert.equal(nodes["expected-revision"].value, "5");
});

test("a successful save only acknowledges its own revision", async () => {
  const { nodes, edit } = fixture();
  await tick();
  edit();
  nodes["provider-form"].submit({ preventDefault() {} });
  await tick();
  assert.equal(nodes["expected-revision"].value, "5");
  edit();
  assert.equal(nodes["expected-revision"].value, "6");
});

test("denied reload does not request operating or transfer organizations", async () => {
  const { nodes, state } = fixture();
  await tick();
  state.denied = true;
  state.calls.length = 0;
  nodes["reload-providers-btn"].click();
  await tick();
  assert.deepEqual(state.calls, ["/api/cloud/admin/saas-providers"]);
});
