#!/usr/bin/env node
"use strict";
/* #4224 — Superadmin SaaS provider grants UI/API and admin HTMX fragment contract.
 * Run: node botui/ui/cloud/tests/issue_4224_admin_grants_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const test = require("node:test");
const tick = () => new Promise(resolve => setImmediate(resolve));

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const Render = require("../js/cloud-saas-providers-render.js");

function helpers(locale) {
  const translations = {};
  const lines = read(`botlib/locales/${locale}/cloud-saas-providers.ftl`).split(/\r?\n/);
  lines.forEach((line) => {
    const match = line.match(/^([a-z0-9-]+)\s*=\s*(.*)$/);
    if (match) translations[match[1]] = match[2];
  });
  return {
    translations,
    t(key, fallback) { return translations[key] || fallback || key; },
    esc(value) {
      return String(value == null ? "" : value).replace(/[&<>"']/g, (ch) => (
        { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch]
      ));
    }
  };
}

function grantFixture() {
  const nodes = {};
  function node(id, extra) {
    return Object.assign({
      id, value: "", hidden: false, textContent: "", innerHTML: "", dataset: {},
      addEventListener(name, fn) { this[name] = fn; },
      querySelectorAll() { return []; }
    }, extra || {});
  }
  for (const id of [
    "provider-form", "provider-reset", "provider-list", "reload-providers-btn",
    "provider-id", "expected-revision", "provider-display-name", "provider-slug",
    "provider-status", "provider-settlement", "provider-make-default", "provider-reason",
    "saas-status", "saas-denied", "saas-admin-area", "org-find", "eligible-orgs",
    "transfer-org-find", "transfer-orgs", "operating-org-id", "commercial-branch-id",
    "provider-actions", "action-provider-name", "impact-preview", "saas-conflict",
    "pause-btn", "retire-btn", "transfer-org-id", "transfer-branch-id", "transfer-reason",
    "domain-host", "action-reason", "action-disposition", "grant-user-id", "grant-role",
    "grant-reason", "grant-btn", "grant-list"
  ]) nodes[id] = node(id);
  nodes["grant-role"].value = "operator";
  const calls = [];
  const grants = [{ id: "g1", provider_id: "p1", grantee_user_id: "user-1", email: "op@example.test", role: "operator", revision: 1 }];
  const document = {
    cookie: "csrf_token=csrf123",
    getElementById: id => nodes[id],
    addEventListener(name, fn) { this[name] = fn; }
  };
  const window = {
    gbT(key, fallback) { return fallback || key; },
    GBSaasProviderRender: Render
  };
  async function fetch(url, init) {
    const method = (init && init.method) || "GET";
    calls.push({ url, method, headers: (init && init.headers) || {}, body: init && init.body ? JSON.parse(init.body) : null });
    let data = {};
    if (url.indexOf("/eligible-organizations") !== -1) {
      data = { organizations: [] };
    } else if (url.indexOf("/grants") !== -1 && method === "GET") {
      data = { provider_id: "p1", grants: grants.slice() };
    } else if (url.indexOf("/grants") !== -1 && method === "POST") {
      data = { status: "granted", grant_id: "g2" };
    } else if (url.indexOf("/grants") !== -1 && method === "DELETE") {
      data = { status: "revoked", grant_id: "g1" };
    } else {
      data = { installation_id: "i1", providers: [{ id: "p1", revision: 1, display_name: "Sample", slug: "sample", status: "active", settlement_status: "unconfigured", domains: [], offers: [] }] };
    }
    return { ok: true, status: 200, text: async () => JSON.stringify(data) };
  }
  const source = read("botui/ui/cloud/js/cloud-saas-providers.js");
  vm.runInNewContext(source, { window, document, fetch });
  document.DOMContentLoaded();
  return { calls, nodes };
}

test("grant rendering escapes values and exposes localized roles and revoke action", () => {
  const html = Render.renderGrants([
    { id: "g1", provider_id: "p1", grantee_user_id: "u<1>", email: "op&@example.test", role: "admin", revision: 4 }
  ], helpers("en"));
  assert(html.includes("op&amp;@example.test"));
  assert(html.includes("u&lt;1&gt;"));
  assert(html.includes("Admin"));
  assert(html.includes('data-revoke-grant="g1"'));
  assert(Render.renderGrants([], helpers("en")).includes("No active operator grants."));
  assert.equal(Render.roleLabel("operator", helpers("pt-BR")), "Operador");
});

test("admin page wires HTMX org fragments and delegated grant controls", () => {
  const html = read("botui/ui/cloud/saas-providers.html");
  const js = read("botui/ui/cloud/js/cloud-saas-providers.js");
  assert(html.includes('hx-get="/cloud/partials/admin/eligible-organizations"'));
  assert(html.includes('hx-target="#eligible-orgs"'));
  assert(html.includes('hx-trigger="input changed delay:250ms, search"'));
  assert(html.includes("hx-get=\"/cloud/partials/admin/eligible-organizations?mode=transfer\""));
  assert(html.includes('id="grant-user-id"') && html.includes('id="grant-role"'));
  assert(html.includes('id="grant-btn"') && html.includes('id="grant-list"'));
  assert(html.includes('id="domain-verify-btn"') && html.includes('id="domain-revoke-btn"'));
  assert(js.includes("'/grants'") && js.includes("data-revoke-grant"));
  assert(js.includes("grantOperator") && js.includes("revokeGrant"));
});

test("grant and revoke actions send authenticated CSRF writes to the admin API", async () => {
  const { calls, nodes } = grantFixture();
  await tick();
  await tick();
  nodes["provider-list"].click({ target: { closest: selector => selector === "[data-provider-action]"
    ? { dataset: { id: "p1", providerAction: "manage" } } : null } });
  await tick();
  await tick();
  const grantsGet = calls.filter(c => c.url.endsWith("/grants") && c.method === "GET");
  assert.ok(grantsGet.length >= 1, "selecting Manage loads grants");
  assert(nodes["grant-list"].innerHTML.includes("op@example.test"), "grants render in the management card");
  assert(nodes["grant-list"].innerHTML.includes('data-revoke-grant="g1"'));

  nodes["grant-list"].click({ target: { closest: selector => selector === "[data-revoke-grant]"
    ? { dataset: { revokeGrant: "g1" } } : null } });
  await tick();
  await tick();
  const del = calls.find(c => c.method === "DELETE");
  assert(del, "revoke calls DELETE");
  assert.equal(del.url, "/api/cloud/admin/saas-providers/p1/grants/g1");
  assert.equal(del.headers["X-CSRF-Token"], "csrf123");

  nodes["grant-user-id"].value = "user-2";
  nodes["grant-role"].value = "admin";
  nodes["grant-reason"].value = "cover partner";
  nodes["grant-btn"].click();
  await tick();
  await tick();
  const post = calls.find(c => c.method === "POST" && c.url.endsWith("/grants"));
  assert(post, "grant calls POST");
  assert.equal(post.url, "/api/cloud/admin/saas-providers/p1/grants");
  assert.equal(post.headers["X-CSRF-Token"], "csrf123");
  assert.deepEqual(post.body, { grantee_user_id: "user-2", role: "admin", reason: "cover partner" });
  assert.equal(nodes["grant-user-id"].value, "");
});

test("backend mounts protected grant listing and admin HTMX fragments", () => {
  const apiMod = read("botserver/crates/botcloud/src/api/mod.rs");
  const actions = read("botserver/crates/botcloud/src/api/saas_provider_admin_actions.rs");
  const fragments = read("botserver/crates/botcloud/src/api/saas_provider_admin_fragments.rs");
  const cloudUi = read("botserver/crates/botcloud/src/cloud_ui.rs");
  const rbac = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");
  const cloud = read("botui/src/ui_server/cloud.rs");
  const uiMod = read("botui/src/ui_server/mod.rs");

  assert(apiMod.includes('get(list_saas_provider_grants).post(grant_saas_provider_operator)'));
  assert(actions.includes("pub(crate) async fn list_saas_provider_grants"));
  assert(actions.includes("require_platform_admin(&headers, &mut conn)?"));
  assert(actions.includes("FROM saas_provider_grants g"));
  assert(actions.includes("The grantee user does not exist or is inactive."));
  assert(actions.includes("The provider does not have an active claim for that domain."));
  assert(fragments.includes("require_platform_admin_request(&headers, extension_user, &mut conn)"));
  assert(fragments.includes("render_eligible_organizations_fragment"));
  assert(fragments.includes("header::CACHE_CONTROL, \"no-store\""));
  assert(cloudUi.includes('"/cloud/partials/admin/eligible-organizations"'));
  assert(cloudUi.includes('"/cloud/partials/admin/saas-providers"'));
  assert(rbac.includes('RoutePermission::new("/cloud/partials/admin/eligible-organizations", "GET", "")'));
  assert(rbac.includes('RoutePermission::new("/cloud/partials/admin/saas-providers", "GET", "")'));
  assert(cloud.includes('rest == "admin/eligible-organizations"'));
  assert(cloud.includes('rest == "admin/saas-providers"'));
  assert(uiMod.includes('"/cloud/partials/*path", any(suite_fragment_proxy)'));
});

test("new grant/error copy is localized in all ten catalogs", () => {
  const en = Object.keys(helpers("en").translations).sort();
  const added = [
    "cloud-saas-domain-verify-hint", "cloud-saas-grants-title", "cloud-saas-grants-hint",
    "cloud-saas-grants-user", "cloud-saas-grants-role", "cloud-saas-grants-role-operator",
    "cloud-saas-grants-role-admin", "cloud-saas-grants-reason", "cloud-saas-grants-grant",
    "cloud-saas-grants-revoke", "cloud-saas-grants-empty", "cloud-saas-grants-required",
    "cloud-saas-grants-updated", "cloud-saas-grants-revoked", "cloud-saas-grants-load-error",
    "cloud-saas-eligible-error", "cloud-saas-load-error"
  ];
  const enMap = helpers("en").translations;
  for (const locale of ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"]) {
    const map = helpers(locale).translations;
    assert.deepEqual(Object.keys(map).sort(), en, `${locale} catalog key parity`);
    for (const key of added) {
      assert(map[key] && map[key].length > 0, `${locale} has ${key}`);
      if (locale !== "en") assert.notEqual(map[key], enMap[key], `${locale} translates ${key}`);
    }
  }
});
