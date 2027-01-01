#!/usr/bin/env node
"use strict";
// #4240 — caller-scoped, read-only discovery for personal AI subscriptions.
// Run: node botui/ui/cloud/tests/issue_4240_customer_read_contract_offline.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const routes = read("botserver/crates/botcloud/src/api/mod.rs");
const api = read("botserver/crates/botcloud/src/ai_subscription/api.rs");
const store = read("botserver/crates/botcloud/src/ai_subscription/store_summary.rs");
const permissions = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/rest_routes.rs");
const publicRoutes = read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs");

assert(routes.includes('.route("/api/cloud/ai/subscriptions/mine", get(crate::ai_subscription::api::handle_my_subscriptions))'),
  "personal discovery is GET-only and registered at a fixed caller-scoped path");
assert(!/route\("\/api\/cloud\/ai\/subscriptions\/mine"[^\n]*\.(?:post|put|delete|patch)\(/.test(routes),
  "personal discovery has no write method");
const handler = api.match(/pub async fn handle_my_subscriptions\([\s\S]*?\n}\n/);
assert(handler, "personal subscription handler exists");
assert(permissions.includes('RoutePermission::new("/api/cloud/ai/subscriptions/mine", "GET", "")'), "ordinary authenticated users may reach the caller-scoped GET route");
assert(handler[0].includes("require_caller(&service, &headers)"), "tenant scope comes from authenticated caller claims");
assert(handler[0].includes("caller.org_id, caller.branch_id"), "both caller organization and branch constrain results");
assert(!handler[0].includes("Query<") && !handler[0].includes("Path<"), "caller cannot choose a customer or subscription");
assert(handler[0].includes("Result<Json<Vec<Uuid>>"), "response exposes only IDs for follow-up authorized reads");
assert(store.includes("WHERE customer_org_id = $1 AND customer_branch_id = $2"), "database query enforces exact customer tenant and branch");
assert(store.includes(".bind::<SqlUuid, _>(customer_org_id)") && store.includes(".bind::<SqlUuid, _>(customer_branch_id)"),
  "scope values are bound parameters");
assert(routes.includes('.route("/api/cloud/ai/subscriptions/:id/usage", get(crate::ai_subscription::api::handle_usage_visibility))'),
  "details continue through the existing authorized usage handler");
for (const permissionSet of [permissions, publicRoutes]) {
  assert(permissionSet.includes('RoutePermission::new("/api/cloud/ai/subscriptions/:id/usage", "GET", "")'),
    "authenticated customers may reach the exact-tenant usage GET route");
  assert(permissionSet.includes('RoutePermission::new("/api/cloud/ai/subscriptions/mine", "GET", "")'),
    "authenticated customers may discover their own subscription IDs");
  assert(!/RoutePermission::new\("\/api\/cloud\/ai\/subscriptions\/:id\/usage", "POST"/.test(permissionSet),
    "usage read contract has no write permission");
}
assert(publicRoutes.includes('RoutePermission::new("/api/cloud/ai/offers", "GET", "").with_anonymous(true)'),
  "public AI offers remain browsable anonymously");
const usageHandler = api.match(/pub async fn handle_usage_visibility\([\s\S]*?\n}\n/);
assert(usageHandler, "usage visibility handler exists");
assert(usageHandler[0].includes("require_caller(&service, &headers)"), "usage visibility resolves the caller from credentials");
assert(usageHandler[0].includes("caller.org_id") && usageHandler[0].includes("caller.branch_id"),
  "usage visibility binds the exact caller org and branch");
assert(usageHandler[0].includes("usage_visibility_with_vault("), "usage visibility uses the authorized Vault ownership path");
assert(store.includes("customer_org_id != authorized_org_id") &&
  store.includes("customer_branch_id != authorized_branch_id"), "usage visibility fails closed across tenants");
console.log("issue_4240_customer_read_contract_offline: all checks passed");
