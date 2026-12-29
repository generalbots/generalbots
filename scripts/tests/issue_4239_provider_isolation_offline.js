#!/usr/bin/env node
"use strict";
// Exercise the mounted Cloud controller without a browser, network or account.
const assert = require("node:assert/strict");
const { mount } = require("../../botui/ui/cloud/js/cloud-provider-workspace.js");
const tick = () => new Promise(resolve => setImmediate(resolve));
function element() {
  const listeners = {};
  return {
    isConnected: true, value: "", classList: { toggle() {} },
    addEventListener(name, fn) { listeners[name] = fn; },
    emit(name, event = {}) { listeners[name](event); },
    getAttribute() { return null; }, setAttribute() {}, removeAttribute() {}
  };
}
const nodes = new Map();
function get(id) {
  if (!nodes.has(id)) nodes.set(id, element());
  return nodes.get(id);
}
const root = get("provider-workspace");
root.querySelector = selector => selector.startsWith("#") ? get(selector.slice(1)) : null;
global.document = { getElementById: get };
global.window = element();
window.setInterval = fn => { window.poll = fn; };
global.location = new URL("https://offline.invalid/provider?provider=A&q=private&limit=5");
function navigate(state, title, url) { location.href = new URL(url, location).href; }
global.history = { replaceState: navigate, pushState: navigate };
const storage = new Map();
global.sessionStorage = {
  setItem: (k, v) => storage.set(k, v), getItem: k => storage.get(k), removeItem: k => storage.delete(k)
};
const seller = id => ({ provider_org_id: id, provider_name: id, scopes: ["customers_search", "customers_detail"] });
let memberships = [seller("A"), seller("B")];
let lateSearch, finishPrompt, pending, membershipReads = 0;
const posts = [];
function reply(data) { return { ok: true, text: async () => JSON.stringify(data) }; }
global.fetch = async (url, init) => {
  if (init.method === "POST") posts.push(url);
  if (url.endsWith("/workspaces")) {
    membershipReads++;
    if (pending) return pending;
    return reply({ workspaces: memberships });
  }
  if (url.includes("/handoff?")) {
    return { ...reply({ error: { code: "destination_blocked", message: "raw message" } }), ok: false, status: 403 };
  }
  if (url.includes("/A/customers?")) {
    return new Promise(resolve => {
      lateSearch = { signal: init.signal, finish: () => resolve(reply({ customers: [{ name: "private" }] })) };
    });
  }
  if (url.endsWith("/customers")) return reply({ customers: [{ name: "visible" }, { name: "second" }], has_more: true });
  return reply({});
};
function click(selector, value) {
  root.emit("click", { target: { closest: key => key === selector ? { getAttribute: () => value } : null } });
}
function select(id) {
  const picker = get("provider-workspace-switcher");
  picker.value = id;
  picker.emit("change");
}
async function run() {
  const { state } = mount();
  await tick();
  assert.equal(state.active.provider_org_id, "A");
  window.gbPrompt = () => new Promise(resolve => { finishPrompt = resolve; });
  click("[data-retry-sync]", "old");
  select("B");
  assert.equal(lateSearch.signal.aborted, true);
  assert.equal(get("buyer-search").value, "");
  await tick();
  finishPrompt("retry reason");
  lateSearch.finish();
  await tick();
  assert.deepEqual(posts, [], "a delayed A confirmation must never write to B");
  assert.equal(membershipReads, 2);
  assert.equal(state.cache.customers.customers[0].name, "visible");
  assert.equal(state.query.limit, "");
  assert.equal(state.els.count.textContent, "2 customers");
  location.search = "?provider=A&q=private";
  window.emit("popstate");
  assert.equal(state.active.provider_org_id, "B");
  assert(!location.search.includes("private"));
  location.search = "?provider=B&q=previous-session";
  window.emit("popstate", { state: { workspaceToken: 0 } });
  assert(!location.search.includes("previous-session"));
  click("[data-handoff]", "blocked");
  await tick();
  assert.equal(state.els.status.textContent, "This destination is not available for the selected object.");
  click("[data-customer-open]", "buyer");
  await tick();
  assert.equal(state.els.detail.hidden, false);
  state.els.detailBack.emit("click");
  window.emit("localeChanged");
  assert.equal(state.els.detail.hidden, true);
  assert(!state.cache.detail && !state.cache.timeline);
  click("[data-customer-open]", "buyer");
  await tick();
  memberships = [seller("A"), { ...seller("B"), scopes: ["customers_search"] }];
  window.poll();
  await tick();
  assert.equal(state.active, null);
  assert.equal(location.search, "");
  assert.equal(storage.size, 0);
  assert.equal(state.els.detailBody.innerHTML, "");
  assert.equal(state.els.results.innerHTML, "");
  let release;
  pending = new Promise(resolve => { release = resolve; });
  select("A");
  pending = null;
  select("B");
  await tick();
  release(reply({ workspaces: [seller("A")] }));
  await tick();
  assert.equal(state.active.provider_org_id, "B");
  assert(!state.active.scopes.includes("customers_detail"));
  memberships = [seller("A")];
  window.emit("focus");
  await tick();
  assert.equal(state.active, null, "no fallback to the remaining provider");
  console.log("issue_4239_provider_isolation_offline: all checks passed");
}
run().catch(error => { console.error(error); process.exitCode = 1; });
