#!/usr/bin/env node
"use strict";
/* #4542 — Organization Home blocks, safe API reuse, localization and seed. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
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

const css = read("botui/ui/suite/workspace/workspace-inline.css");
assert.match(css, /\.workspace-app \.workspace-org-home-grid/);
assert.match(css, /@media \(max-width: 640px\)/);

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
  "workspace-org-home-search-no-results",
  "workspace-org-home-search-unavailable",
  "workspace-org-home-xrm-recent",
  "workspace-org-home-xrm-empty",
  "workspace-org-home-xrm-unavailable",
  "workspace-org-home-actions",
  "workspace-org-home-action-lead",
  "workspace-org-home-action-campaign",
  "workspace-org-home-action-reports",
  "workspace-org-home-folders",
  "workspace-org-home-folder-proposals",
  "workspace-org-home-folder-contracts",
  "workspace-org-home-folder-policies",
  "workspace-org-home-folder-templates",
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

console.log("issue 4542 Organization Home blocks/seed/localization: PASS");
