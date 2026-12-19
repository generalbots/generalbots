//! Port of `botui/tests/connector_grant_workspace.test.js` (#3580): static
//! source contracts for connector workspace/owner binding, credential vaulting,
//! OAuth callback binding, status UI, and DB-free lifecycle fixtures.

use crate::apps_ui::batch_03::folder_root::util::{between, ordered, read_or_record, Checks};
use std::path::Path;

const API: &str = "botserver/crates/botconnectors/src/api.rs";
const SYNC: &str = "botserver/crates/botconnectors/src/sync.rs";
const SCOPE_TESTS: &str = "botserver/crates/botconnectors/src/api_scope_tests.rs";
const FAKE: &str = "botserver/crates/botconnectors/src/fake_provider.rs";
const MIGRATION: &str = "botserver/migrations/6.9.56-connector-user-scope/up.sql";
const OAUTH: &str = "botserver/crates/botintegrations/src/oauth/callback.rs";
const UI: &str = "botui/ui/suite/integrations/modules/02_render.js";
const EVENTS: &str = "botui/ui/suite/integrations/modules/04_events_b.js";
const EVENTS_A: &str = "botui/ui/suite/integrations/modules/04_events_a.js";

pub fn run(root: &Path) -> Result<(), String> {
    let mut checks = Checks::new();

    let api = read_or_record(root, API, &mut checks);
    let sync = read_or_record(root, SYNC, &mut checks);
    let tests = read_or_record(root, SCOPE_TESTS, &mut checks);
    let fake = if root.join(FAKE).exists() {
        read_or_record(root, FAKE, &mut checks)
    } else {
        String::new()
    };
    let oauth = read_or_record(root, OAUTH, &mut checks);
    let migration = read_or_record(root, MIGRATION, &mut checks);
    let ui = read_or_record(root, UI, &mut checks);
    let events = read_or_record(root, EVENTS, &mut checks);
    let events_a = read_or_record(root, EVENTS_A, &mut checks);

    // Every statement binds the verified workspace and owner.
    checks.check(
        api.contains("fn admin_org(admin: &VerifiedJwt)"),
        "the workspace comes from the verified token, not the body",
    );
    checks.check(
        api.contains("fn admin_scope(admin: &VerifiedJwt)"),
        "the owner is part of the scope",
    );
    checks.check(
        api.contains("fn verified_user_id(claims: &VerifiedJwt)"),
        "the owner is the signed subject",
    );

    let list = between(&api, "async fn list_connections(", "async fn create_connection(");
    checks.check(
        list.contains(".filter(org_id.eq(org).and(user_id.eq(Some(owner))))"),
        "listing is bound to workspace and owner",
    );

    let create = between(
        &api,
        "async fn create_connection(",
        "pub(crate) const PURGE_ITEMS_SCOPED_SQL",
    );
    ordered(
        &mut checks,
        create,
        &[
            "let (org, owner) = admin_scope(&admin)?;",
            "let connection_id = Uuid::new_v4();",
            "let vault_ref = vault_ref_for(org, owner, connection_id);",
            "registry::store_credentials(&vault_ref, &body.credentials)",
            "org_id.eq(org),",
            "user_id.eq(Some(owner)),",
        ],
        "create_connection",
    );
    checks.check(
        !create.contains("body.org") && !create.contains("body.user"),
        "the request body cannot choose the workspace or owner",
    );

    for sql in [
        "PURGE_ITEMS_SCOPED_SQL",
        "DISCONNECT_SCOPED_SQL",
        "LOAD_VAULT_REF_SCOPED_SQL",
        "CLEAR_VAULT_REF_SCOPED_SQL",
    ] {
        let block = between(&api, &format!("const {sql}"), "const ");
        checks.check(
            block.contains("org_id = $2") || block.contains("c.org_id = $2"),
            &format!("{sql} binds the workspace"),
        );
        checks.check(
            block.contains("user_id = $3") || block.contains("c.user_id = $3"),
            &format!("{sql} binds the owner"),
        );
        checks.check(
            !block.contains("WHERE id = $1\""),
            &format!("{sql} cannot address a connection by id alone"),
        );
    }

    let remove = between(
        &api,
        "async fn delete_connection(",
        "fn load_vault_ref(",
    );
    ordered(
        &mut checks,
        remove,
        &[
            "PURGE_ITEMS_SCOPED_SQL",
            "DISCONNECT_SCOPED_SQL",
            "if updated == 0 {",
            "load_vault_ref(&mut conn, connection_id, org, owner)",
            "registry::delete_credentials(row).await",
            "CLEAR_VAULT_REF_SCOPED_SQL",
        ],
        "delete_connection",
    );
    checks.check(
        api.contains("status = 'disconnected'"),
        "disconnect changes the grant status",
    );
    checks.check(
        api.contains("vault_token_ref = ''"),
        "the revoked reference is cleared, not left resolvable",
    );
    checks.check(
        remove.contains("items_purged"),
        "items derived from the old grant are purged",
    );

    checks.check(
        api.contains(r#"format!("secret/gbo/connectors/{org}/{owner}/{connection_id}")"#),
        "the Vault path encodes workspace and owner",
    );
    checks.check(
        api.contains("same id must not share a grant")
            || tests.contains("same id must not share a grant"),
        "the no-shared-grant rule is asserted",
    );

    // Sync loads only the caller's grant and refuses a disconnected one.
    checks.check(
        sync.contains(
            "\"SELECT * FROM connector_connections WHERE id = $1 AND org_id = $2 AND user_id = $3\"",
        ),
        "the sync load binds id, workspace and owner",
    );
    let sync_fn = between(&sync, "pub async fn sync_connection(", "fn run_sync(");
    ordered(
        &mut checks,
        sync_fn,
        &[
            "diesel::sql_query(SELECT_CONNECTION_SQL)",
            ".bind::<diesel::sql_types::Uuid, _>(connection_id)",
            ".bind::<diesel::sql_types::Uuid, _>(org_id)",
            ".bind::<diesel::sql_types::Uuid, _>(user_id)",
            "if !queued_work_may_run(Some(row.status.as_str())) {",
            "registry::resolve_credentials(&row.vault_token_ref)",
            "tokio::task::spawn_blocking",
            "ensure_queued_work_may_run(&pool, connection_id, org_id, user_id)?",
            "run_sync(pool, &row, credentials)",
        ],
        "sync_connection",
    );
    checks.check(
        sync_fn.contains("Conflict") || sync_fn.contains("CONFLICT"),
        "a disconnected grant cannot sync",
    );

    // The migration makes legacy rows unreachable instead of everyone's.
    checks.check(
        migration.contains("ADD COLUMN IF NOT EXISTS user_id UUID"),
        "the owner column is added without rewriting rows",
    );
    checks.check(
        migration.contains("idx_connector_connections_org_user"),
        "workspace+owner lookups are indexed",
    );
    checks.check(
        migration.to_ascii_lowercase().contains("never become every admin"),
        "legacy ownerless rows are documented as unreachable",
    );

    // OAuth callback validates the signed state against the live bot.
    for claim in [
        "payload.get(\"u\")",
        "payload.get(\"o\")",
        "payload.get(\"br\")",
        "payload.get(\"b\")",
    ] {
        checks.check(
            oauth.contains(claim),
            &format!("callback reads signed claim {claim}"),
        );
    }
    checks.check(
        oauth.contains("b.org_id = b.org_id") || oauth.contains("br.org_id = b.org_id"),
        "the callback joins the bot to an active branch",
    );
    let scope_check = between(
        &oauth,
        "if row.org_id != org_id || row.branch_id != branch_id {",
        "botlog::safe_debug!",
    );
    checks.check(
        scope_check.contains("UnauthorizedScope"),
        "a bot whose workspace changed cannot receive the grant",
    );
    checks.check(
        oauth.contains("let scope = ConnectionScope {")
            && oauth.contains("org_id,")
            && oauth.contains("branch_id,")
            && oauth.contains("bot_id: bot_uuid,"),
        "the exchanged token is stored under the validated scope",
    );

    // Per-service status is accurate and errors are sanitized.
    checks.check(
        ui.contains("data-action=\"revoke-connection\""),
        "the connected row offers revoke",
    );
    checks.check(ui.contains("row.granted_scopes"), "the row shows the granted scopes");
    checks.check(
        ui.contains("credential_version"),
        "the row shows the credential revision",
    );
    checks.check(ui.contains("expires_at"), "the row shows credential expiry");
    checks.check(
        ui.contains("Status unavailable"),
        "a status failure is not rendered as a disconnected account",
    );
    checks.check(
        !ui.contains("platform") && !ui.contains("provider error"),
        "the status UI does not echo provider internals",
    );
    checks.check(
        events.contains("action === \"revoke-connection\"")
            && events.contains("namespace.revokeConnection(root, button.dataset.connectionId)"),
        "the revoke action takes the connection id from the row",
    );
    checks.check(
        events.contains("Revoke incomplete: credential vault unavailable")
            || events_a.contains("Revoke incomplete: credential vault unavailable"),
        "a vault failure is reported as incomplete, not success",
    );

    // Focused Rust tests already ship.
    for test in [
        "fn disconnect_binds_the_workspace_and_owner()",
        "fn purge_only_touches_items_of_a_workspace_connection()",
        "fn grant_lookup_is_workspace_scoped()",
        "fn the_grant_reference_is_cleared_after_revocation()",
        "fn sync_load_binds_the_workspace_before_credentials_are_resolved()",
        "fn the_vault_path_carries_the_workspace_and_the_owner()",
        "fn a_token_without_an_org_cannot_scope_a_connection()",
        "fn the_verified_org_and_user_are_the_scope()",
    ] {
        checks.check(
            tests.contains(test),
            &format!("focused unit test exists: {test}"),
        );
    }

    // DB-free fake-provider lifecycle and queued-work evidence.
    checks.check(!fake.is_empty(), "the local fake-provider fixture exists");
    for test in [
        "fn a_fake_provider_lifecycle_keeps_each_grant_in_its_workspace()",
        "fn a_disconnect_stops_work_that_was_already_queued()",
        "fn a_new_connection_cannot_inherit_prior_work()",
    ] {
        checks.check(
            fake.contains(test),
            &format!("DB-free lifecycle test exists: {test}"),
        );
    }
    checks.check(
        fake.contains("impl KnowledgeConnector for FakeProvider"),
        "the fixture is a real KnowledgeConnector, not a mock of the caller",
    );
    checks.check(
        fake.contains("optional_access_granted") && fake.contains("files.read"),
        "denied optional access is part of the fixture",
    );
    checks.check(
        fake.contains("FakeVault") && fake.contains("vault.delete(&grant_path)"),
        "disconnect removes the credential from the in-memory Vault",
    );
    checks.check(
        fake.contains("assert_ne!(new_path, grant_path)"),
        "reauthorization never reuses the prior Vault path",
    );
    checks.check(
        fake.contains("PURGE_ITEMS_SCOPED_SQL.contains(\"connection_id = $1\")"),
        "the new connection starts with the old rows purged",
    );

    checks.check(
        sync.contains("pub(crate) const SELECT_GRANT_STATUS_SQL"),
        "the worker re-reads the grant status",
    );
    checks.check(
        sync.contains("pub(crate) fn queued_work_may_run"),
        "the queue predicate is explicit and testable",
    );
    let worker = between(
        &sync,
        "tokio::task::spawn_blocking(move ||",
        "fn ensure_queued_work_may_run(",
    );
    ordered(
        &mut checks,
        worker,
        &[
            "ensure_queued_work_may_run(&pool, connection_id, org_id, user_id)?",
            "run_sync(pool, &row, credentials)",
        ],
        "queued worker",
    );
    checks.check(
        !worker.contains("resolve_credentials"),
        "queued work re-checks the status before it uses the resolved credentials",
    );

    // Honest boundary: no known lifecycle/queue coverage gap remains.
    let mut missing: Vec<&str> = Vec::new();
    if fake.is_empty() {
        missing.push("local fake-provider connect/refresh/reauthorize test");
    }
    if !sync.contains("queued_work_may_run") {
        missing.push("disconnect stops already-queued work");
    }
    let lifecycle_pattern =
        regex::Regex::new(r"(?i)new connection cannot inherit|new connection must not inherit")
            .map(|re| re.is_match(&format!("{api}{sync}{fake}")))
            .unwrap_or(false);
    if !lifecycle_pattern {
        missing.push("new connection cannot inherit prior work");
    }
    if missing.is_empty() {
        checks.check(true, "no lifecycle/queue evidence gap remains");
    } else {
        checks.check(
            false,
            &format!(
                "no lifecycle/queue evidence gap remains ({})",
                missing.join(", ")
            ),
        );
    }

    checks.finish("connector_grant_workspace")
}

#[cfg(test)]
mod tests {
    #[test]
    fn connector_grant_workspace_ports_all_assertions() -> Result<(), String> {
        let root = crate::apps_ui::batch_03::folder_root::util::find_root();
        super::run(&root)
    }
}
