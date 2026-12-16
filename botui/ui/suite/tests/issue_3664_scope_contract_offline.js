#!/usr/bin/env node
"use strict";

/*
 * #3664 — branch, organization and personal scope across the suite.
 *
 * Offline only: no server, database, browser or cargo. The test has three
 * parts:
 *   1. the inventory in security/assurance/suite-data-scope.md still covers
 *      every registered app and keeps the branch/user/shared classifications
 *      that the source evidence supports;
 *   2. the shared resolver, access policy and delayed-work scheduler still
 *      implement the documented precedence and fail-closed rules;
 *   3. an isolated fixture set with two branches of one organization, a second
 *      organization, a shared catalog row, a second personal owner and a
 *      multi-branch user drives the expected visibility, counts, page 2,
 *      mutation destination and delayed-job recheck.
 *
 * The fixture is a contract test, not a runtime or browser verdict.
 * Run: node botui/ui/suite/tests/issue_3664_scope_contract_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const INVENTORY = "security/assurance/suite-data-scope.md";
const HEADER = "| App ID | Resource and operations | Owner scope | Source files | Observed behavior or gap |";

let passed = 0;
let failed = 0;
function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function between(source, start, end) {
  const at = source.indexOf(start);
  if (at === -1) return "";
  const stop = source.indexOf(end, at + start.length);
  return stop === -1 ? source.slice(at) : source.slice(at, stop);
}
function ordered(source, markers, label) {
  let previous = -1;
  for (const marker of markers) {
    const at = source.indexOf(marker);
    check(at !== -1, label + " contains " + marker);
    check(at > previous, label + " orders " + marker);
    previous = at;
  }
}
function strip(value) {
  return String(value || "").trim().replace(/^`|`$/g, "");
}

/* ── Inventory: every app, and the rows that carry a decision ───────────── */
function inventoryRows() {
  const lines = read(INVENTORY).split(/\r?\n/);
  const header = lines.indexOf(HEADER);
  check(header !== -1, "inventory has the expected table header");
  const rows = [];
  for (let index = header + 2; index < lines.length && lines[index].trim(); index += 1) {
    const fields = lines[index].split("|").map((cell) => cell.trim());
    if (fields.length !== 7) {
      check(false, "inventory row " + (index + 1) + " has five cells");
      continue;
    }
    rows.push({
      line: index + 1,
      app: fields[1],
      resource: fields[2],
      scope: fields[3],
      sources: fields[4].split(",").map(strip),
      note: fields[5],
    });
  }
  return rows;
}
function rowFor(rows, app, resourcePart) {
  return rows.find((row) => row.app === app && row.resource.indexOf(resourcePart) !== -1);
}
function registryApps() {
  const directory = path.join(ROOT, "botserver/src/apps/registry");
  const ids = new Set();
  for (const file of fs.readdirSync(directory)) {
    if (!file.endsWith(".rs")) continue;
    const text = fs.readFileSync(path.join(directory, file), "utf8");
    for (const match of text.matchAll(/\bid:\s*"([^"]+)"/g)) ids.add(match[1]);
  }
  return ids;
}

const rows = inventoryRows();
const apps = registryApps();
const inventoryApps = new Set(rows.map((row) => row.app));
check(apps.size > 0, "registry scan found app ids");
for (const app of apps) {
  check(inventoryApps.has(app), "registry app " + app + " has an inventory row");
}
for (const app of inventoryApps) {
  check(apps.has(app), "inventory app " + app + " is registered");
}

const EXPECTED = [
  ["automations", "Schedule management", "branch"],
  ["attendant", "Attendance agent roster", "branch"],
  ["banking", "Account listing", "branch"],
  ["docs", "Documents, shared", "user"],
  ["fraud", "Alerts and fraud", "branch"],
  ["handoff", "Queues, transfers", "branch"],
  ["hr", "Employees", "branch"],
  ["kyc", "Verifications", "branch"],
  ["meet", "Conversations", "branch"],
  ["minutes", "Meeting, transcript", "branch"],
  ["paper", "Document list", "user"],
  ["photos", "Drive photos", "user"],
  ["plan", "Plans, tasks", "branch"],
  ["pos", "Orders", "branch"],
  ["research", "Recent searches", "branch"],
  ["retail", "Branches, stock", "branch"],
  ["slides", "Presentations", "user"],
  ["tasks", "Tasks, autotasks", "branch"],
  ["tax", "Fiscal document", "branch"],
  ["timeclock", "Timeclock entries", "branch"],
  ["vision", "Image analysis", "branch"],
];
for (const [app, resource, scope] of EXPECTED) {
  const row = rowFor(rows, app, resource);
  check(!!row, app + " / " + resource + " is inventoried");
  if (row) check(row.scope === scope, app + " / " + resource + " is " + scope, row.scope);
  if (row) {
    const evidence = row.sources.map((rel) => read(rel).toLowerCase()).join("\n");
    check(evidence.indexOf(scope === "user" ? "owner" : "branch") !== -1,
      app + " cites a source naming its " + scope + " boundary");
  }
}

const notes = rowFor(rows, "notes", "Sticky note");
check(notes && notes.scope === "user", "notes stay personal");
const drivePersonal = rowFor(rows, "drive", "Personal file");
check(drivePersonal && drivePersonal.scope === "user", "personal Drive reads are user scoped");
const driveBot = rowFor(rows, "drive", "Bot file");
check(driveBot && driveBot.scope === "bot", "bot Drive storage is bot scoped");
const businessPlan = rowFor(rows, "goals", "Company business");
check(businessPlan && businessPlan.scope === "organization", "business plan is organization scoped");
const storefront = rowFor(rows, "products", "Public storefront");
check(storefront && storefront.scope === "shared catalog", "public storefront is shared catalog");
const metadata = rowFor(rows, "store", "Built-in app");
check(metadata && metadata.scope === "shared catalog", "built-in metadata is shared catalog");
const localApps = rows.filter((row) => row.scope === "local").map((row) => row.app).sort();
check(localApps.join(",") === "calculator,clock,notepad,store,timer,weather",
  "only browser-local apps are marked local", localApps.join(","));

/* ── Shared resolver and policy: the documented source contract ─────────── */
const resolver = read("botserver/crates/botsecurity-core/src/scope.rs");
const branchFunction = between(resolver, "pub fn branch_from_jwt(",
  "/// Resolves the branch for the caller using a connection from the pool");
ordered(branchFunction, [
  "branch_from_claim(headers)",
  "email_from_jwt(headers).or_else(|| email_from_session(headers))",
  "SELECT branch_id FROM xrm_contacts",
  "crate::tenant::branch_from_user_binding",
], "branch resolver");
check(branchFunction.indexOf("x-user-id") === -1 && branchFunction.indexOf("X-User-ID") === -1,
  "the resolver never reads a caller-supplied X-User-ID");
check(between(resolver, "pub fn branch_from_claim(", "/// The Bearer token")
  .indexOf("verify_saas_jwt") !== -1, "the branch claim is signature verified");
check(between(resolver, "pub fn email_from_session(", "/// Extracts the server-minted")
  .indexOf("lookup_session_cache") !== -1, "opaque suite tokens resolve through the session cache");

const policy = read("botserver/crates/botsecurity-auth/src/access_policy.rs");
const tenant = between(policy, "pub fn tenant_in_scope(", "/// The authorization decision");
ordered(tenant, [
  "let (Some(resource_org), Some(caller_org))",
  "resource_org.is_nil() || caller_org.is_nil() || resource_org != caller_org",
  "None => true",
  "!branch.is_nil() && caller_branch == Some(branch)",
], "tenant scope");
const evaluate = between(policy, "pub fn evaluate(", "#[cfg(test)]");
ordered(evaluate, [
  "Decision::Deny(DenyReason::Unauthenticated)",
  "Decision::Deny(DenyReason::MissingScope)",
  "Decision::Deny(DenyReason::CrossOrganization)",
  "Decision::Deny(DenyReason::CrossBranch)",
  "resource.owner_id",
], "evaluation");

const automation = read("botserver/crates/botcore/src/automation/mod.rs");
check(automation.indexOf("BranchMismatch") !== -1 &&
  automation.indexOf("bot_branch_id != automation_branch_id") !== -1,
"a schedule is refused when its branch and owning bot disagree");
const delayed = read("botserver/crates/botautomation/src/delayed_authorization.rs");
for (const field of ["owner_user_id", "org_id", "branch_id"]) {
  check(delayed.indexOf("pub " + field) !== -1, "DelayedWorkScope carries " + field);
}
for (const refusal of ["MissingOwner", "OrgChanged", "BranchChanged"]) {
  check(delayed.indexOf("Refusal::" + refusal) !== -1, "delayed work refuses " + refusal);
}
const countStats = read("botserver/crates/bottickets/src/ui/handle_stats_by_status.rs");
check((countStats.match(/branch_id\.eq\(branch_id\)/g) || []).length >= 4,
  "ticket counts and stats filter the branch");
check(read("botserver/crates/botpeople/src/export.rs").indexOf("branch_id") !== -1,
  "people export filters the branch");
check(read("botserver/crates/botanalytics/src/goals/export_scope.rs").indexOf("record.branch_id != branch_id") !== -1,
  "goal export checks organization and branch");
check(read("botserver/crates/botretail/src/mutations.rs").indexOf("AND branch_id=$7") !== -1,
  "retail branch updates carry the tenant branch");
check(read("botserver/crates/botproducts/src/create_product.rs").indexOf("products::is_public.eq(true)") !== -1,
  "the public storefront keeps the public predicate");

/* ── Personal state: a branch switch is an identity boundary ────────────── */
class MemoryStorage {
  constructor(initial) { this.data = Object.assign({}, initial || {}); }
  get length() { return Object.keys(this.data).length; }
  key(index) { return Object.keys(this.data)[index] || null; }
  getItem(key) { return Object.prototype.hasOwnProperty.call(this.data, key) ? this.data[key] : null; }
  setItem(key, value) { this.data[key] = String(value); }
  removeItem(key) { delete this.data[key]; }
}
const local = new MemoryStorage({ "gb-offline-draft:doc-1": "private draft" });
const isolationSandbox = { console, localStorage: local, sessionStorage: new MemoryStorage() };
isolationSandbox.window = isolationSandbox;
vm.runInNewContext(read("botui/ui/suite/js/session-isolation.js"), isolationSandbox, {
  filename: "session-isolation.js",
});
const iso = isolationSandbox.GBSessionIsolation;
const userA = { id: "u1", org_id: "org-a", branch_id: "branch-a1" };
const userAOtherBranch = { id: "u1", org_id: "org-a", branch_id: "branch-a2" };
const userB = { id: "u2", org_id: "org-a", branch_id: "branch-a1" };
const userC = { id: "u3", org_id: "org-b", branch_id: "branch-b1" };
check(iso.identityOf(userA) !== iso.identityOf(userAOtherBranch), "a branch switch changes the scope marker");
check(iso.identityOf(userA) !== iso.identityOf(userB), "two users in one branch have different markers");
check(iso.identityOf(userA) !== iso.identityOf(userC), "two organizations have different markers");
const first = iso.applyIdentity(userA);
check(first.current === "org-a|branch-a1|u1", "the marker names workspace, branch and user");
const switched = iso.applyIdentity(userAOtherBranch);
check(switched.changed, "the branch switch is detected");
check(local.getItem("gb-offline-draft:doc-1") === null, "the previous branch draft is cleared");

/* ── Fixtures: two branches, a second org, a shared row and a multi-branch user ─ */
const ORG_A = "org-a", ORG_B = "org-b";
const BRANCH_A1 = "branch-a1", BRANCH_A2 = "branch-a2", BRANCH_B1 = "branch-b1";
const records = [
  { id: "bank-a1-1", scope: "branch", org: ORG_A, branch: BRANCH_A1, bot: "bot-a1" },
  { id: "bank-a1-2", scope: "branch", org: ORG_A, branch: BRANCH_A1, bot: "bot-a1" },
  { id: "bank-a1-3", scope: "branch", org: ORG_A, branch: BRANCH_A1, bot: "bot-a1" },
  { id: "bank-a2-1", scope: "branch", org: ORG_A, branch: BRANCH_A2, bot: "bot-a2" },
  { id: "bank-a2-2", scope: "branch", org: ORG_A, branch: BRANCH_A2, bot: "bot-a2" },
  { id: "bank-b1-1", scope: "branch", org: ORG_B, branch: BRANCH_B1, bot: "bot-b1" },
  { id: "doc-u1", scope: "user", owner: "u1", org: ORG_A, branch: BRANCH_A1 },
  { id: "doc-u2", scope: "user", owner: "u2", org: ORG_A, branch: BRANCH_A1 },
  { id: "doc-u3", scope: "user", owner: "u3", org: ORG_B, branch: BRANCH_B1 },
  { id: "cal-bot-a1", scope: "bot", org: ORG_A, branch: BRANCH_A1, bot: "bot-a1" },
  { id: "cal-bot-b1", scope: "bot", org: ORG_B, branch: BRANCH_B1, bot: "bot-b1" },
  { id: "plan-org-a", scope: "organization", org: ORG_A, branch: null },
  { id: "plan-org-b", scope: "organization", org: ORG_B, branch: null },
  { id: "catalog-free", scope: "shared catalog", public: true, org: null, branch: null },
  { id: "mystery", scope: "unclassified", org: ORG_A, branch: BRANCH_A1 },
];
function contextFor(user, selectedBranch, approvedBranches, bot) {
  if (!user || !user.id || !user.org) return null;
  if (selectedBranch && approvedBranches.indexOf(selectedBranch) === -1) return null;
  return {
    user: user.id, org: user.org, branch: selectedBranch || null,
    branches: approvedBranches.slice(), bot: bot || null,
  };
}
function visible(record, context) {
  if (!context) return false;
  switch (record.scope) {
    case "user": return record.owner === context.user && record.org === context.org;
    case "bot": return record.bot === context.bot && record.org === context.org;
    case "branch": return record.org === context.org && record.branch === context.branch;
    case "organization": return record.org === context.org;
    case "shared catalog": return record.public === true;
    default: return false;
  }
}
function filtered(context, scoped) {
  return records.filter((record) => visible(record, context) && (!scoped || record.scope === scoped));
}
function page(rowsToPage, size, number) {
  const start = (number - 1) * size;
  return rowsToPage.slice(start, start + size);
}
function writeTarget(record, context, requestedBranch) {
  if (!visible(record, context)) return { ok: false, reason: "not visible" };
  if (record.scope === "shared catalog") return { ok: false, reason: "read-only catalog" };
  if (record.scope === "unclassified") return { ok: false, reason: "unclassified" };
  if (record.scope === "branch") {
    if (requestedBranch && requestedBranch !== context.branch) {
      return { ok: false, reason: "destination mismatch" };
    }
    return { ok: true, destination: context.branch };
  }
  if (record.scope === "user") return { ok: true, destination: "user:" + context.user };
  if (record.scope === "bot") return { ok: true, destination: "bot:" + context.bot };
  return { ok: true, destination: "org:" + context.org };
}
function recheck(job, context) {
  if (!context) return { allowed: false, reason: "missing context" };
  if (job.owner !== context.user) return { allowed: false, reason: "owner changed" };
  if (job.org !== context.org) return { allowed: false, reason: "organization changed" };
  if (job.branch && job.branch !== context.branch) return { allowed: false, reason: "branch changed" };
  return { allowed: true, destination: job.branch, org: job.org };
}

const memberA1 = { id: "u1", org: ORG_A };
const memberA1Other = { id: "u2", org: ORG_A };
const memberB1 = { id: "u3", org: ORG_B };
const ctxA1 = contextFor(memberA1, BRANCH_A1, [BRANCH_A1, BRANCH_A2], "bot-a1");
const ctxA2 = contextFor(memberA1, BRANCH_A2, [BRANCH_A1, BRANCH_A2], "bot-a2");
const ctxU2 = contextFor(memberA1Other, BRANCH_A1, [BRANCH_A1], "bot-a1");
const ctxB1 = contextFor(memberB1, BRANCH_B1, [BRANCH_B1], "bot-b1");
const ctxForeignOrg = contextFor({ id: "u1", org: ORG_B }, BRANCH_B1, [BRANCH_B1], "bot-b1");

check(filtered(ctxA1, "branch").length === 3, "branch A1 sees its three rows");
check(filtered(ctxA2, "branch").length === 2, "branch A2 sees only its two rows");
check(filtered(ctxB1, "branch").length === 1, "the second organization sees only its row");
check(filtered(ctxA1, "branch").every((record) => record.org === ORG_A), "no foreign organization row leaks");
check(page(filtered(ctxA1, "branch"), 2, 1).length === 2, "page 1 is full");
check(page(filtered(ctxA1, "branch"), 2, 2).map((record) => record.id).join(",") === "bank-a1-3",
  "page 2 has only the remaining row of the selected branch");
check(page(filtered(ctxA2, "branch"), 2, 2).length === 0, "a short branch has no phantom page");
check(filtered(ctxU2, "user").map((record) => record.id).join(",") === "doc-u2",
  "a second user in the same branch sees only their own personal record");
check(filtered(ctxA1, "user").map((record) => record.id).join(",") === "doc-u1",
  "personal records follow the owner, not the branch");
check(filtered(ctxB1, "user").map((record) => record.id).join(",") === "doc-u3",
  "personal records stay inside the organization");
check(filtered(ctxA1, "organization").map((record) => record.id).join(",") === "plan-org-a",
  "organization-wide rows stay inside the organization");
check(filtered(ctxB1, "organization").map((record) => record.id).join(",") === "plan-org-b",
  "the second organization sees its own plan");
check(filtered(ctxA1, "bot").map((record) => record.id).join(",") === "cal-bot-a1",
  "bot rows follow the bot and its organization");
check(filtered(ctxA1, "shared catalog").length === 1, "every identity sees the shared catalog row");
check(filtered(ctxA1, "unclassified").length === 0, "an unclassified row is not visible");
check(contextFor(memberA1, BRANCH_B1, [BRANCH_A1, BRANCH_A2], "bot-a1") === null,
  "an unapproved branch is not a selection");
check(contextFor(null, BRANCH_A1, [BRANCH_A1]) === null, "missing identity has no scope");

check(writeTarget(records[3], ctxA2, BRANCH_A2).destination === BRANCH_A2,
  "a branch write lands in the selected branch");
check(writeTarget(records[3], ctxA2, BRANCH_A1).ok === false,
  "a body branch cannot move a write to another approved branch");
check(writeTarget(records[6], ctxA1, null).destination === "user:u1",
  "a personal write lands in the owner namespace");
check(writeTarget(records[6], ctxU2, null).ok === false,
  "another user's record cannot be the write destination");
check(writeTarget(records[11], ctxA1, null).destination === "org:org-a",
  "an organization-wide write keeps the verified organization");
check(writeTarget(records[13], ctxA1, null).ok === false, "the shared catalog is read-only");
check(writeTarget(records[14], ctxA1, null).ok === false, "an unclassified write is denied");

const queued = { id: "job-1", owner: "u1", org: ORG_A, branch: BRANCH_A1, target: "bank" };
check(recheck(queued, ctxA1).allowed, "an unchanged owner may run the queued job");
check(recheck(queued, ctxA2).reason === "branch changed",
  "a job queued in A1 does not run after a switch to A2");
check(recheck(queued, ctxA2).destination === undefined,
  "a refused job has no destination");
check(recheck(queued, ctxU2).reason === "owner changed", "a different owner cannot run the job");
check(recheck(queued, ctxForeignOrg).reason === "organization changed", "a foreign organization cannot run the job");
check(recheck(queued, null).allowed === false, "missing context refuses the queued job");
check(recheck(queued, ctxA1).destination === BRANCH_A1,
  "the job keeps its original branch, never the current selection");

console.log("issue_3664_scope_contract: " + passed + " passed, " + failed + " failed");
if (failed) process.exit(1);
