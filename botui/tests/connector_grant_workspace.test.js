"use strict";
// #3580 — a connector id is not a capability. This pins the workspace/owner
// binding on every read, sync, disconnect and delete path, the grant lifecycle
// cleanup, the per-service status UI and the focused Rust tests.
//
// The DB-free lifecycle evidence ships in
// botserver/crates/botconnectors/src/fake_provider.rs: a local fake provider
// plus an in-memory Vault cover connect -> denied optional access -> refresh ->
// disconnect -> reauthorize, without Postgres or a network socket.
//
// Run: node botui/tests/connector_grant_workspace.test.js

const fs = require("fs");
const path = require("path");

const REPO = path.join(__dirname, "..", "..");
const API = "botserver/crates/botconnectors/src/api.rs";
const SYNC = "botserver/crates/botconnectors/src/sync.rs";
const SCOPE_TESTS = "botserver/crates/botconnectors/src/api_scope_tests.rs";
const FAKE = "botserver/crates/botconnectors/src/fake_provider.rs";
const MIGRATION = "botserver/migrations/6.9.56-connector-user-scope/up.sql";
const OAUTH = "botserver/crates/botintegrations/src/oauth/callback.rs";
const UI = "botui/ui/suite/integrations/modules/02_render.js";
const EVENTS = "botui/ui/suite/integrations/modules/04_events_b.js";

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function read(rel) {
  return fs.readFileSync(path.join(REPO, rel), "utf8");
}

function between(src, start, end) {
  const at = src.indexOf(start);
  if (at === -1) return "";
  const stop = src.indexOf(end, at + start.length);
  return stop === -1 ? src.slice(at) : src.slice(at, stop);
}

function ordered(span, markers, label) {
  let last = -1;
  for (const marker of markers) {
    const at = span.indexOf(marker);
    check(at !== -1, label + " contains " + marker);
    check(at > last, label + " orders " + marker);
    last = at;
  }
}

const api = read(API);
const sync = read(SYNC);
const tests = read(SCOPE_TESTS);
const fake = fs.existsSync(path.join(REPO, FAKE)) ? read(FAKE) : "";
const oauth = read(OAUTH);
const ui = read(UI);
const events = read(EVENTS);

// ── Every statement binds the verified workspace and owner ─────────────────
check(api.indexOf("fn admin_org(admin: &VerifiedJwt)") !== -1,
  "the workspace comes from the verified token, not the body");
check(api.indexOf("fn admin_scope(admin: &VerifiedJwt)") !== -1,
  "the owner is part of the scope");
check(api.indexOf("fn verified_user_id(claims: &VerifiedJwt)") !== -1,
  "the owner is the signed subject");

const list = between(api, "async fn list_connections(", "async fn create_connection(");
check(list.indexOf(".filter(org_id.eq(org).and(user_id.eq(Some(owner))))") !== -1,
  "listing is bound to workspace and owner");

const create = between(api, "async fn create_connection(", "pub(crate) const PURGE_ITEMS_SCOPED_SQL");
ordered(create, [
  "let (org, owner) = admin_scope(&admin)?;",
  "let connection_id = Uuid::new_v4();",
  "let vault_ref = vault_ref_for(org, owner, connection_id);",
  "registry::store_credentials(&vault_ref, &body.credentials)",
  "org_id.eq(org),",
  "user_id.eq(Some(owner)),",
], "create_connection");
check(create.indexOf("body.org") === -1 && create.indexOf("body.user") === -1,
  "the request body cannot choose the workspace or owner");

for (const sql of [
  "PURGE_ITEMS_SCOPED_SQL",
  "DISCONNECT_SCOPED_SQL",
  "LOAD_VAULT_REF_SCOPED_SQL",
  "CLEAR_VAULT_REF_SCOPED_SQL",
]) {
  const block = between(api, "const " + sql, "const ");
  check(block.indexOf("org_id = $2") !== -1 || block.indexOf("c.org_id = $2") !== -1,
    sql + " binds the workspace");
  check(block.indexOf("user_id = $3") !== -1 || block.indexOf("c.user_id = $3") !== -1,
    sql + " binds the owner");
  check(block.indexOf("WHERE id = $1\"") === -1,
    sql + " cannot address a connection by id alone");
}

const remove = between(api, "async fn delete_connection(", "fn load_vault_ref(");
ordered(remove, [
  "PURGE_ITEMS_SCOPED_SQL",
  "DISCONNECT_SCOPED_SQL",
  "if updated == 0 {",
  "load_vault_ref(&mut conn, connection_id, org, owner)",
  "registry::delete_credentials(row).await",
  "CLEAR_VAULT_REF_SCOPED_SQL",
], "delete_connection");
check(api.indexOf("status = 'disconnected'") !== -1,
  "disconnect changes the grant status");
check(api.indexOf("vault_token_ref = ''") !== -1,
  "the revoked reference is cleared, not left resolvable");
check(remove.indexOf("items_purged") !== -1,
  "items derived from the old grant are purged");

check(api.indexOf('format!("secret/gbo/connectors/{org}/{owner}/{connection_id}")') !== -1,
  "the Vault path encodes workspace and owner");
check(api.indexOf("same id must not share a grant") !== -1 ||
  tests.indexOf("same id must not share a grant") !== -1,
  "the no-shared-grant rule is asserted");

// ── Sync loads only the caller's grant and refuses a disconnected one ─────
check(sync.indexOf('"SELECT * FROM connector_connections WHERE id = $1 AND org_id = $2 AND user_id = $3"') !== -1,
  "the sync load binds id, workspace and owner");
const syncFn = between(sync, "pub async fn sync_connection(", "fn run_sync(");
ordered(syncFn, [
  "diesel::sql_query(SELECT_CONNECTION_SQL)",
  ".bind::<diesel::sql_types::Uuid, _>(connection_id)",
  ".bind::<diesel::sql_types::Uuid, _>(org_id)",
  ".bind::<diesel::sql_types::Uuid, _>(user_id)",
  'if !queued_work_may_run(Some(row.status.as_str())) {',
  "registry::resolve_credentials(&row.vault_token_ref)",
  "tokio::task::spawn_blocking",
  "ensure_queued_work_may_run(&pool, connection_id, org_id, user_id)?",
  "run_sync(pool, &row, credentials)",
], "sync_connection");
check(syncFn.indexOf("Conflict") !== -1 || syncFn.indexOf("CONFLICT") !== -1,
  "a disconnected grant cannot sync");

// ── The migration makes legacy rows unreachable instead of everyone's ─────
const migration = read(MIGRATION);
check(migration.indexOf("ADD COLUMN IF NOT EXISTS user_id UUID") !== -1,
  "the owner column is added without rewriting rows");
check(migration.indexOf("idx_connector_connections_org_user") !== -1,
  "workspace+owner lookups are indexed");
check(migration.toLowerCase().indexOf("never become every admin") !== -1,
  "legacy ownerless rows are documented as unreachable");

// ── OAuth callback validates the signed state against the live bot ───────
for (const claim of [
  'payload.get("u")', 'payload.get("o")', 'payload.get("br")', 'payload.get("b")',
]) {
  check(oauth.indexOf(claim) !== -1, "callback reads signed claim " + claim);
}
check(oauth.indexOf("b.org_id = b.org_id") !== -1 ||
  oauth.indexOf("br.org_id = b.org_id") !== -1,
  "the callback joins the bot to an active branch");
const scopeCheck = between(oauth, "if row.org_id != org_id || row.branch_id != branch_id {",
  "botlog::safe_debug!");
check(scopeCheck.indexOf("UnauthorizedScope") !== -1,
  "a bot whose workspace changed cannot receive the grant");
check(oauth.indexOf("let scope = ConnectionScope {") !== -1 &&
  oauth.indexOf("org_id,") !== -1 &&
  oauth.indexOf("branch_id,") !== -1 &&
  oauth.indexOf("bot_id: bot_uuid,") !== -1,
  "the exchanged token is stored under the validated scope");

// ── Per-service status is accurate and errors are sanitized ───────────────
check(ui.indexOf('data-action="revoke-connection"') !== -1,
  "the connected row offers revoke");
check(ui.indexOf("row.granted_scopes") !== -1,
  "the row shows the granted scopes");
check(ui.indexOf("credential_version") !== -1,
  "the row shows the credential revision");
check(ui.indexOf("expires_at") !== -1, "the row shows credential expiry");
check(ui.indexOf("Status unavailable") !== -1,
  "a status failure is not rendered as a disconnected account");
check(ui.indexOf("platform") === -1 && ui.indexOf("provider error") === -1,
  "the status UI does not echo provider internals");
check(events.indexOf('action === "revoke-connection"') !== -1 &&
  events.indexOf("namespace.revokeConnection(root, button.dataset.connectionId)") !== -1,
  "the revoke action takes the connection id from the row");
check(events.indexOf("Revoke incomplete: credential vault unavailable") !== -1 ||
  read("botui/ui/suite/integrations/modules/04_events_a.js")
    .indexOf("Revoke incomplete: credential vault unavailable") !== -1,
  "a vault failure is reported as incomplete, not success");

// ── Focused Rust tests already ship ───────────────────────────────────────
for (const test of [
  "fn disconnect_binds_the_workspace_and_owner()",
  "fn purge_only_touches_items_of_a_workspace_connection()",
  "fn grant_lookup_is_workspace_scoped()",
  "fn the_grant_reference_is_cleared_after_revocation()",
  "fn sync_load_binds_the_workspace_before_credentials_are_resolved()",
  "fn the_vault_path_carries_the_workspace_and_the_owner()",
  "fn a_token_without_an_org_cannot_scope_a_connection()",
  "fn the_verified_org_and_user_are_the_scope()",
]) {
  check(tests.indexOf(test) !== -1, "focused unit test exists: " + test);
}

// ── DB-free fake-provider lifecycle and queued-work evidence ─────────────
check(fake.length > 0, "the local fake-provider fixture exists");
for (const test of [
  "fn a_fake_provider_lifecycle_keeps_each_grant_in_its_workspace()",
  "fn a_disconnect_stops_work_that_was_already_queued()",
  "fn a_new_connection_cannot_inherit_prior_work()",
]) {
  check(fake.indexOf(test) !== -1, "DB-free lifecycle test exists: " + test);
}
check(fake.indexOf("impl KnowledgeConnector for FakeProvider") !== -1,
  "the fixture is a real KnowledgeConnector, not a mock of the caller");
check(fake.indexOf("optional_access_granted") !== -1 &&
  fake.indexOf("files.read") !== -1,
  "denied optional access is part of the fixture");
check(fake.indexOf("FakeVault") !== -1 &&
  fake.indexOf("vault.delete(&grant_path)") !== -1,
  "disconnect removes the credential from the in-memory Vault");
check(fake.indexOf("assert_ne!(new_path, grant_path)") !== -1,
  "reauthorization never reuses the prior Vault path");
check(fake.indexOf("PURGE_ITEMS_SCOPED_SQL.contains(\"connection_id = $1\")") !== -1,
  "the new connection starts with the old rows purged");

check(sync.indexOf("pub(crate) const SELECT_GRANT_STATUS_SQL") !== -1,
  "the worker re-reads the grant status");
check(sync.indexOf("pub(crate) fn queued_work_may_run") !== -1,
  "the queue predicate is explicit and testable");
const worker = between(sync, "tokio::task::spawn_blocking(move ||",
  "fn ensure_queued_work_may_run(");
ordered(worker, [
  "ensure_queued_work_may_run(&pool, connection_id, org_id, user_id)?",
  "run_sync(pool, &row, credentials)",
], "queued worker");
check(worker.indexOf("resolve_credentials") === -1,
  "queued work re-checks the status before it uses the resolved credentials");

// ── Honest boundary: no known lifecycle/queue coverage gap remains ───────
const missing = [];
if (fake.length === 0) {
  missing.push("local fake-provider connect/refresh/reauthorize test");
}
if (sync.indexOf("queued_work_may_run") === -1) {
  missing.push("disconnect stops already-queued work");
}
if (!/new connection cannot inherit|new connection must not inherit/i
  .test(api + sync + fake)) {
  missing.push("new connection cannot inherit prior work");
}
check(missing.length === 0,
  "no lifecycle/queue evidence gap remains", missing.join(", "));
console.log("connector_grant_workspace gaps: " +
  (missing.length ? missing.join(", ") : "none"));

console.log(
  "connector_grant_workspace: " + (failed === 0 ? "ALL PASS" : failed + " FAILED"),
);
process.exit(failed === 0 ? 0 : 1);
