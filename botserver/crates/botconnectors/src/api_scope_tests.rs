// #3580 — a connector id is not a capability.
//
// The route takes `:id` from the URL, so every statement that reads, syncs,
// disconnects or deletes a grant must also bind the admin's verified `org_id`
// and `user_id`. A foreign id then matches no row and the handler answers 404
// without leaking the connection's existence.

fn assert_scoped(label: &str, sql: &str, org: &str, owner: &str) {
    assert!(
        sql.contains(org),
        "{label} lost its workspace predicate: {sql}"
    );
    assert!(
        sql.contains(owner),
        "{label} lost its owner predicate: {sql}"
    );
    assert!(
        !sql.contains("WHERE id = $1\""),
        "{label} still addresses a connection by id alone: {sql}"
    );
}

fn assert_workspace_bound(label: &str, sql: &str) {
    assert_scoped(label, sql, "org_id = $2", "user_id = $3");
}

#[test]
fn disconnect_binds_the_workspace_and_owner() {
    assert_workspace_bound("disconnect", DISCONNECT_SCOPED_SQL);
    assert!(DISCONNECT_SCOPED_SQL.contains("status = 'disconnected'"));
}

#[test]
fn purge_only_touches_items_of_a_workspace_connection() {
    assert_scoped(
        "purge",
        PURGE_ITEMS_SCOPED_SQL,
        "c.org_id = $2",
        "c.user_id = $3",
    );
    assert!(PURGE_ITEMS_SCOPED_SQL.contains("EXISTS"));
    assert!(PURGE_ITEMS_SCOPED_SQL.contains("connector_connections"));
}

#[test]
fn grant_lookup_is_workspace_scoped() {
    assert_workspace_bound("vault ref", LOAD_VAULT_REF_SCOPED_SQL);
}

#[test]
fn the_grant_reference_is_cleared_after_revocation() {
    assert_workspace_bound("clear ref", CLEAR_VAULT_REF_SCOPED_SQL);
    assert!(CLEAR_VAULT_REF_SCOPED_SQL.contains("vault_token_ref = ''"));
}

#[test]
fn sync_load_binds_the_workspace_before_credentials_are_resolved() {
    assert_workspace_bound("sync load", crate::sync::SELECT_CONNECTION_SQL);
}

#[test]
fn the_vault_path_carries_the_workspace_and_the_owner() {
    let org = Uuid::parse_str("00000000-0000-0000-0000-000000000002").expect("valid uuid");
    let alice = Uuid::parse_str("00000000-0000-0000-0000-000000000001").expect("valid uuid");
    let bob = Uuid::parse_str("00000000-0000-0000-0000-000000000003").expect("valid uuid");
    let connection = Uuid::parse_str("00000000-0000-0000-0000-000000000004").expect("valid uuid");

    let alice_path = vault_ref_for(org, alice, connection);
    let bob_path = vault_ref_for(org, bob, connection);
    assert!(alice_path.contains(&org.to_string()));
    assert!(alice_path.contains(&alice.to_string()));
    assert_ne!(alice_path, bob_path, "same id must not share a grant");
}

#[test]
fn a_token_without_an_org_cannot_scope_a_connection() {
    let mut payload = claims_payload("admin");
    payload = payload.replace(r#""org_id":"00000000-0000-0000-0000-000000000002","#, "");
    let token = token(HS256_HEADER, &payload, &server_secret());
    let headers = header_with_token(&token);
    let admin = verified_admin(&headers).expect("signature and role still verify");
    let error = admin_org(&admin).expect_err("no org claim means no workspace");
    assert_eq!(error.0, StatusCode::BAD_REQUEST);
}

#[test]
fn the_verified_org_and_user_are_the_scope() {
    let token = token(HS256_HEADER, &claims_payload("admin"), &server_secret());
    let headers = header_with_token(&token);
    let admin = verified_admin(&headers).expect("genuine admin token");
    assert_eq!(
        admin_scope(&admin).expect("org and sub claims present"),
        (
            Uuid::parse_str("00000000-0000-0000-0000-000000000002").expect("valid uuid"),
            Uuid::parse_str("00000000-0000-0000-0000-000000000001").expect("valid uuid"),
        )
    );
}
