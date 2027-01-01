#!/usr/bin/env node
"use strict";

/*
 * #4557 — Vibe-published apps listed by the catalog must be installable
 * (`vibeapp-*`) and the Store must preserve the catalog's deep-link values so
 * Open reaches the published serve URL instead of an empty Browser shell.
 * Run: node botui/ui/suite/tests/issue_4557_store_vibeapp_install_launch_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const handler = read("botserver/src/apps/install_handler.rs");
const store = read("botui/ui/suite/store/store.js");
const compat = read("botui/ui/suite/js/window-manager/01b_compat.js");
const catalog = read("botserver/src/apps/catalog_handler.rs");
const publishFlow = read("botserver/crates/botvibe/src/publish/publish_flow.rs");
const publishEntry = read("botserver/crates/botvibe/src/publish/publish_entry.rs");

const launcher = read("botserver/src/apps/bot_launcher_apps.rs");
assert.match(catalog, /principal_scope\(&user, &headers\)/);
assert.match(handler, /StoreScope::from_user\(Some\(user\)\)/);
assert.strictEqual(handler.split("resolve_store_app(&app_id, scope)").length - 1, 3,
  "install, uninstall and pin check the same visible catalog");
assert.doesNotMatch(launcher, /from_claims|Bearer /);
assert.match(launcher, /org_id = \$1 AND branch_id = \$2/);
assert.match(handler, /pub async fn install_handler\(\s*user: Principal,\s*headers: axum::http::HeaderMap,\s*Json\(body\): Json<InstallBody>,?\s*\)/);
assert.match(handler, /fn dynamic_install_app\(app_id: &str, scope: StoreScope\)/);
assert.match(handler, /app_id\.starts_with\("vibeapp-"\)/);
assert.match(handler, /published_app_launcher_apps\(scope\)/);
assert.match(handler, /app_id\.starts_with\("bot-"\)/);
assert.match(handler, /bot_launcher_apps\(scope\)/);
assert.ok(handler.includes('"app_id": app_id') || handler.includes('"app_id": a.id'), "install response echoes the resolved id");

assert.match(store, /var deepLinkValues = \{\};/);
assert.match(store, /!Array\.isArray\(a\.deep_link_params\)/);
assert.match(store, /deep_link_params: deepLinkValues,/);
assert.match(store, /window\.WindowManager\.openDeepLink\(app\.id, app\.deep_link_params \|\| \{\}\);/);
assert.ok(!store.includes("deep_link_params: Array.isArray(a.deep_link_params) ? a.deep_link_params : []"),
  "dynamic catalog deep-link objects are not discarded as arrays");

assert.match(compat, /raw\.indexOf\("vibeapp-"\) === 0/);
assert.match(compat, /url: "\/suite\/browser\/browser\.html"/);
assert.match(compat, /raw\.indexOf\("bot-"\) === 0/);
assert.match(compat, /url: "\/suite\/partials\/chat\.html"/);
assert.match(catalog, /published_app_launcher_apps\(scope\)/);

// Published launcher metadata records the immutable deployment target and
// revision; the catalog prefers that URL over the mutable workspace route.
assert.match(publishFlow, /"url": deployment\["url"\]\.clone\(\)/);
assert.match(publishFlow, /"revision": deployment\["deploy_rev"\]\.clone\(\)/);
assert.match(publishEntry, /"url": deployment\["url"\]\.clone\(\)/);
assert.match(publishEntry, /"revision": deployment\["deploy_rev"\]\.clone\(\)/);
assert.match(launcher, /fn published_target_url\(project_id: Uuid, launcher: &serde_json::Value\)/);
assert.match(launcher, /let app_url = published_target_url\(a\.id, &a\.launcher\);/);
assert.match(launcher, /"url": app_url/);
assert.match(launcher, /launcher\s*\.get\("url"\)/);

console.log("issue 4557 Store dynamic vibeapp install/deep-link: PASS");
