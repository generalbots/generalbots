"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const tick = () => new Promise(resolve => setImmediate(resolve));

function fixture() {
  const nodes = {};
  function node(id, extra) {
    return Object.assign({
      id, value: "", hidden: false, textContent: "", innerHTML: "", dataset: {},
      addEventListener(name, fn) { this[name] = fn; },
      querySelectorAll() { return []; }
    }, extra || {});
  }
  for (const id of ["provider-form", "provider-list", "reload-providers-btn", "provider-id",
    "expected-revision", "provider-display-name", "provider-slug", "provider-status",
    "provider-settlement", "provider-make-default", "provider-reason", "saas-status",
    "saas-denied", "saas-admin-area", "org-find", "eligible-orgs", "transfer-org-find",
    "transfer-orgs", "operating-org-id", "commercial-branch-id", "provider-actions",
    "action-provider-name", "impact-preview", "saas-conflict", "pause-btn", "retire-btn",
    "transfer-org-id", "transfer-branch-id", "transfer-reason", "domain-host",
    "action-reason", "action-disposition", "provider-reset"]) {
    nodes[id] = node(id);
  }
  nodes["provider-form"].reset = function () {
    ["provider-display-name", "provider-slug", "provider-reason", "provider-make-default"].forEach(id => {
      nodes[id].value = "";
    });
    nodes["provider-make-default"].checked = false;
  };
  const document = {
    getElementById: id => nodes[id],
    addEventListener(name, fn) { this[name] = fn; }
  };
  const window = {
    gbT(key, fallback) {
      if (key === "cloud-saas-org-selected" || key === "cloud-saas-transfer-selected") {
        return "Choisi : {org} · {branch}";
      }
      return fallback || key;
    }
  };
  async function fetch(url) {
    if (url.indexOf("eligible-organizations") !== -1) {
      return response(200, { organizations: [{
        id: "org-1", name: "Acme", slug: "acme",
        branches: [{ id: "branch-1", name: "Retail", slug: "retail" }]
      }] });
    }
    return response(200, { installation_id: "install-1", providers: [] });
  }
  function response(status, data) {
    return { ok: status === 200, status, text: async () => JSON.stringify(data) };
  }
  vm.runInNewContext(fs.readFileSync(require.resolve("../js/cloud-saas-providers.js"), "utf8"),
    { window, document, fetch });
  document.DOMContentLoaded();
  return { nodes };
}

test("operating and transfer organization selections interpolate localized status", async () => {
  const { nodes } = fixture();
  await tick();
  await tick();
  const branch = {
    dataset: { orgId: "org-1", branchId: "branch-1", orgLabel: "Acme", branchLabel: "Retail" },
    setAttribute() {}
  };
  const transferBranch = {
    dataset: { orgId: "org-1", branchId: "branch-1", orgLabel: "Acme", branchLabel: "Retail" },
    setAttribute() {}
  };
  nodes["eligible-orgs"].querySelectorAll = () => [branch];
  nodes["transfer-orgs"].querySelectorAll = () => [transferBranch];
  nodes["eligible-orgs"].click({ target: { closest: selector => selector === ".branch-option" ? branch : null } });
  assert.equal(nodes["saas-status"].textContent, "Choisi : Acme · Retail");
  assert.equal(nodes["operating-org-id"].value, "org-1");
  assert.equal(nodes["commercial-branch-id"].value, "branch-1");
  nodes["transfer-orgs"].click({
    target: { closest: selector => selector === ".transfer-branch-option" ? transferBranch : null }
  });
  assert.equal(nodes["saas-status"].textContent, "Choisi : Acme · Retail");
  assert.equal(nodes["transfer-org-id"].value, "org-1");
  assert.equal(nodes["transfer-branch-id"].value, "branch-1");
  nodes["provider-reset"].click();
  assert.equal(nodes["operating-org-id"].value, "");
  assert.equal(nodes["commercial-branch-id"].value, "");
  assert.equal(nodes["transfer-org-id"].value, "");
  assert.equal(nodes["transfer-branch-id"].value, "");
});
