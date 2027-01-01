#!/usr/bin/env node
"use strict";
/* #4542 — Organization Home blocks, safe API reuse, localization and seed. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/workspace/workspace.html");
for (const id of [
  "workspace-org-home",
  "workspace-home-policies-section",
  "workspace-kb-search-form",
  "workspace-kb-search-input",
  "workspace-kb-search-results",
  "workspace-xrm-recent-section",
  "workspace-xrm-recent-list",
  "workspace-home-actions-section",
  "workspace-home-folders-section",
]) {
  assert.ok(html.includes(`id="${id}"`), `workspace.html includes #${id}`);
}
assert.match(html, /workspace-org-home\.js/);
assert.match(read("botui/ui/suite/workspace/workspace-inline.js"), /renderWorkspaceOrgHome\(\)/);

const js = read("botui/ui/suite/workspace/workspace-org-home.js");
assert.match(js, /\/api\/docs\/kb\/search\?q=/);
assert.match(js, /\/api\/research\?q=/);
assert.match(js, /\/api\/ui\/workspaces\/current\/context/);
assert.match(js, /\/api\/ui\/workspaces\/current\/org-home/);
assert.match(js, /\/api\/xrm\/activities\?limit=5/);
assert.match(js, /\/api\/xrm\/deals\?limit=5/);
assert.match(js, /GBSidebarApps/);
assert.match(js, /railApps\(\)/);
assert.match(js, /openDeepLink/);
assert.ok(!/href\s*=\s*["']#["']/.test(js + html), "no dead # links");
assert.match(js, /dataset\.citation/);
assert.match(js, /no results|No cited matches|workspace-org-home-search-no-results/);
assert.match(js, /hidden = !visible/);
assert.match(js, /appendLink\(grid, t\(item\[0\], item\[1\]\), "drive", \{ path: item\[2\] \}\)/);
assert.match(js, /can_admin/);
assert.match(js, /org_home_page_id/);
assert.ok(html.includes('id="workspace-org-home-seed-btn"'));
assert.ok(html.includes('id="workspace-org-home-seed-status"'));
assert.match(html, /role="status" aria-live="polite"/);

const css = read("botui/ui/suite/workspace/workspace-inline.css");
assert.match(css, /\.workspace-app \.workspace-org-home-grid/);
assert.match(css, /@media \(max-width: 640px\)/);
assert.match(css, /@media \(max-width: 400px\)/);
assert.match(css, /@media \(max-width: 360px\)/);
assert.match(css, /grid-template-columns: minmax\(0, 1fr\)/);
assert.match(css, /min-height: 2\.5rem/);

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const keys = [
  "workspace-org-home-title",
  "workspace-org-home-policies",
  "workspace-org-home-policy-security",
  "workspace-org-home-policy-privacy",
  "workspace-org-home-policy-handbook",
  "workspace-org-home-search-title",
  "workspace-org-home-search-placeholder",
  "workspace-org-home-search-button",
  "workspace-org-home-search-empty",
  "workspace-org-home-search-loading",
  "workspace-org-home-search-no-results",
  "workspace-org-home-search-unavailable",
  "workspace-org-home-xrm-recent",
  "workspace-org-home-xrm-empty",
  "workspace-org-home-xrm-unavailable",
  "workspace-org-home-xrm-activity",
  "workspace-org-home-xrm-deal",
  "workspace-org-home-actions",
  "workspace-org-home-action-lead",
  "workspace-org-home-action-campaign",
  "workspace-org-home-action-reports",
  "workspace-org-home-folders",
  "workspace-org-home-folder-proposals",
  "workspace-org-home-folder-contracts",
  "workspace-org-home-folder-policies",
  "workspace-org-home-folder-templates",
  "workspace-org-home-seed",
  "workspace-org-home-seed-loading",
  "workspace-org-home-seed-success",
  "workspace-org-home-seed-failed",
  "workspace-org-home-seed-forbidden",
  "workspace-org-home-landing-section",
  "workspace-org-home-landing-employee",
  "workspace-org-home-landing-admin",
  "workspace-org-home-landing-product",
  "workspace-org-home-landing-save",
];
for (const locale of locales) {
  const catalog = read(`botlib/locales/${locale}/ui-workspace.ftl`);
  for (const key of keys) {
    assert.match(catalog, new RegExp(`^${key} = .+`, "m"), `${locale} missing ${key}`);
  }
}

const wsSeed = read("botserver/crates/botworkspaces/src/seed.rs");
for (const text of ["Organization Home", "Pinned apps", "Policies & handbook", "Knowledge search", "Recent XRM intelligence", "Quick actions", "Pinned folders"]) {
  assert.ok(wsSeed.includes(text), `workspace seed includes ${text}`);
}
assert.match(wsSeed, /"org_home": true/);
const commonSeed = read("botserver/crates/botsampledata/src/db/seed_calendar.rs");
assert.ok(commonSeed.includes("Organization Home"), "common sample workspace seed upgraded");
assert.ok(commonSeed.includes('"org_home": true'), "common sample workspace marks org home");

const orgHome = read("botserver/crates/botworkspaces/src/org_home.rs");
assert.match(orgHome, /seed_organization_home/);
assert.match(orgHome, /seed_organization_home_in_tx/);
assert.match(orgHome, /PagePermissionType::Share/);
assert.match(orgHome, /workspace_current_org_home_seed/);
assert.match(orgHome, /workspace_current_context/);
assert.match(orgHome, /WorkspaceRole::Owner \| WorkspaceRole::Admin/);
assert.match(orgHome, /require_workspace_permission/);
assert.match(orgHome, /Role::Anonymous/);
assert.match(orgHome, /workspace_landing_update/);
assert.match(orgHome, /workspace_current_landing_update/);
assert.match(orgHome, /effective_default_landing/);
assert.match(orgHome, /default_landing_admin/);
const forms = read("botserver/crates/botworkspaces/src/ui_forms.rs");
assert.match(forms, /workspace-landing-form/);
assert.match(forms, /\/api\/workspaces\/\{workspace_id\}\/landing/);
assert.match(forms, /workspace_role/);
const domain = read("botserver/crates/botworkspaces/src/domain.rs");
assert.match(domain, /pub default_landing: Option<String>/);
assert.match(domain, /pub default_landing_admin: Option<String>/);
const handlers = read("botserver/crates/botworkspaces/src/handlers.rs");
assert.match(handlers, /conn\.transaction::<Workspace, WorkspacesError, _>/);
assert.match(handlers, /seed_organization_home_in_tx\(conn, id, user_id\)/);
assert.match(handlers, /root_pages/);
assert.ok(!/if let Err\(error\) = seed_organization_home/.test(handlers), "create rolls back when Organization Home fails");
const uiCurrent = read("botserver/crates/botworkspaces/src/ui_current.rs");
assert.match(uiCurrent, /seed_organization_home_in_tx\(conn, workspace\.id, Uuid::nil\(\)\)/);
assert.match(uiCurrent, /"\/api\/ui\/workspaces\/current\/org-home"/);
assert.match(uiCurrent, /"\/api\/ui\/workspaces\/current\/context"/);
assert.match(uiCurrent, /"\/api\/ui\/workspaces\/current\/landing"/);
assert.match(uiCurrent, /put\(workspace_current_landing_update\)/);
const libRs = read("botserver/crates/botworkspaces/src/lib.rs");
assert.match(libRs, /"\/api\/workspaces\/:workspace_id\/org-home"/);
assert.match(libRs, /"\/api\/workspaces\/:workspace_id\/landing"/);
assert.match(libRs, /post\(workspace_org_home_seed\)/);
assert.match(libRs, /put\(workspace_landing_update\)/);

const product = read("botserver/crates/botcore/src/product/mod.rs");
assert.match(product, /suite_default_app_admin/);
const productConfig = read("botserver/.product");
assert.match(productConfig, /suite_default_app=workspace/);
const boot = read("botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js");
assert.match(boot, /suite_default_app_admin/);
assert.match(boot, /effective_default_landing/);
assert.match(boot, /\/api\/ui\/workspaces\/current\/context/);
assert.match(boot, /\/suite\/workspace\/workspace\.html/);

const docsVisibility = read("botserver/crates/botdocs/src/search_visibility.rs");
assert.match(docsVisibility, /confidential/);
assert.match(docsVisibility, /restricted/);
assert.match(read("botserver/crates/botdocs/src/state.rs"), /project_to_kb_classified/);
const researchApi = read("botserver/crates/botresearch/src/api.rs");
assert.match(researchApi, /row_visible_in_search/);
const docs = read("botbook/src/07-user-interface/apps/workspace.md");
assert.match(docs, /POST \/api\/ui\/workspaces\/current\/org-home/);
assert.match(docs, /PUT \/api\/ui\/workspaces\/current\/landing/);
assert.match(docs, /suite_default_app_admin/);
assert.match(docs, /atomic/i);
assert.match(docs, /DELETE \/api\/workspaces\/:workspace_id/);

const artifacts = read("botserver/src/main_module/migration/documents/artifacts.rs");
assert.match(artifacts, /block_kb_document/);
assert.match(artifacts, /"blocked_from_shared": item\.blocked_from_shared/);
assert.match(read("botserver/src/main_module/migration/documents/apply.rs"), /block_kb_document\(state, scope, item\)/);

async function behaviorChecks() {
  const nodes = {};
  function makeNode(tag) {
    return {
      tagName: tag, className: "", textContent: "", hidden: false, dataset: {},
      children: [], listeners: {}, value: "", disabled: false,
      appendChild(child) { this.children.push(child); child.parentNode = this; return child; },
      addEventListener(type, fn) { this.listeners[type] = fn; },
      querySelector() { return null; }
    };
  }
  for (const id of [
    "workspace-kb-search-input", "workspace-kb-search-status",
    "workspace-kb-search-results", "workspace-org-home-seed-btn",
    "workspace-org-home-seed-status", "page-tree"
  ]) nodes[id] = makeNode(id);

  const fetchCalls = [];
  const opened = [];
  const events = [];
  let visibleApps = ["docs", "research"];
  const window = {
    gbT: (key, fallback) => fallback || key,
    GBSidebarApps: { railApps: () => visibleApps.map((id) => ({ id })) },
    openDeepLink: (id, params) => opened.push({ id, params }),
    GBSecurity: { getCsrfToken: () => "csrf-token-1" }
  };
  class CustomEvent {
    constructor(type, options) { this.type = type; this.detail = options && options.detail; }
  }
  const document = {
    cookie: "",
    getElementById: (id) => nodes[id] || null,
    createElement: (tag) => makeNode(tag),
    body: { dispatchEvent: (event) => { events.push(event); return true; } }
  };
  const responses = {
    "/api/docs/kb/search": { hits: [{ document_id: "doc-1", citation: "Policy v1", section: "Leave" }] },
    "/api/research": { hits: [{ score: 1, citation: { id: "r-1", citation: "Research cite", collection: "KB", locator: "p1" } }] },
    "/api/ui/workspaces/current/context": { can_admin: true, org_home_page_id: null },
    "/api/ui/workspaces/current/org-home": { page_id: "home-1" }
  };
  function fakeFetch(url, options) {
    fetchCalls.push({ url, options: options || {} });
    const key = Object.keys(responses).find((path) => url === path || url.startsWith(path + "?"));
    if (!key) return Promise.reject(new Error("unexpected " + url));
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(responses[key]) });
  }
  vm.runInContext(
    fs.readFileSync(path.join(ROOT, "botui/ui/suite/workspace/workspace-org-home.js"), "utf8"),
    vm.createContext({ window, document, CustomEvent, fetch: fakeFetch, console })
  );

  nodes["workspace-kb-search-input"].value = "policy";
  await window.GBWorkspaceOrgHome.search();
  assert.equal(nodes["workspace-kb-search-results"].children.length, 2, "docs and research citations merge");
  const [docsHit, researchHit] = nodes["workspace-kb-search-results"].children;
  assert.equal(docsHit.dataset.source, "docs");
  assert.equal(researchHit.dataset.source, "research");
  assert.ok(fetchCalls.some((call) => call.url.startsWith("/api/docs/kb/search?q=policy")));
  assert.ok(fetchCalls.some((call) => call.url.startsWith("/api/research?q=policy")));
  researchHit.listeners.click();
  assert.deepEqual(opened[0], { id: "research", params: { q: "policy", document: "r-1" } });
  docsHit.listeners.click();
  assert.deepEqual(opened[1], { id: "docs", params: { id: "doc-1" } });

  visibleApps = ["docs"];
  fetchCalls.length = 0;
  nodes["workspace-kb-search-results"].children = [];
  await window.GBWorkspaceOrgHome.search();
  assert.ok(fetchCalls.every((call) => !call.url.includes("/api/research")), "hidden Research is never queried");

  fetchCalls.length = 0;
  await window.GBWorkspaceOrgHome.context();
  assert.equal(nodes["workspace-org-home-seed-btn"].hidden, false, "admin can seed an existing workspace");
  await window.GBWorkspaceOrgHome.seed();
  const post = fetchCalls.find((call) => call.url === "/api/ui/workspaces/current/org-home");
  assert.ok(post && post.options.method === "POST");
  assert.equal(post.options.headers["X-CSRF-Token"], "csrf-token-1");
  assert.equal(nodes["workspace-org-home-seed-btn"].hidden, true);
  assert.equal(nodes["workspace-org-home-seed-status"].textContent, "Organization Home created and editable.");
  assert.equal(events[events.length - 1].type, "pageCreated");
  assert.equal(events[events.length - 1].detail.id, "home-1");
}

behaviorChecks().then(function () {
  console.log("issue 4542 Organization Home blocks/seed/localization: PASS");
}).catch(function (error) {
  console.error(error);
  process.exitCode = 1;
});
