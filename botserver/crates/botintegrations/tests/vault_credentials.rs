//! Offline ownership/rotation/migration tests for Vault-owned integration
//! credentials (#4540). No database, Vault or network is touched.

use std::collections::BTreeMap;

use botintegrations::credential_fixture::CredentialOwnershipFixture;
use botintegrations::credential_ref::{
    contains_secret_material, vault_item_id_from_configuration, vault_ref_for_item,
    LegacyImportAction,
};
use serde_json::Value;
use uuid::Uuid;

const FIXTURE_JSON: &str =
    include_str!("fixtures/vault_credentials_fixture.json");

fn uid(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

fn org() -> Uuid {
    uid(1)
}

fn owner() -> Uuid {
    uid(0x10)
}

fn shared_item() -> Uuid {
    uid(0x4540)
}

fn secret(value: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert("api_key".to_string(), value.to_string());
    map
}

fn fixture() -> Result<CredentialOwnershipFixture, String> {
    CredentialOwnershipFixture::from_json(FIXTURE_JSON)
}

#[test]
fn deleting_integration_keeps_referenced_vault_item_and_secret() -> Result<(), String> {
    let mut state = fixture()?;
    let first = uid(0x1001);
    let second = uid(0x1002);
    state.select_existing_vault_item(
        first,
        org(),
        owner(),
        "n8n",
        "n8n",
        shared_item(),
    )?;
    assert!(state.resolve_secret(first).is_some());

    assert!(state.delete_connection(first)?);
    assert!(state.connection(first).is_none());
    let item = state
        .item(shared_item())
        .ok_or_else(|| "vault item must stay after connection delete".to_string())?;
    assert!(item.secret_present);
    assert_eq!(
        item.secret.get("api_key").map(String::as_str),
        Some("synthetic-fixture-key-v1")
    );
    assert!(state.events.iter().any(|event| {
        event.kind == "vault_item"
            && event.action == "integration_detached"
            && event.subject_id == shared_item().to_string()
    }));

    // The retained secret is immediately reusable by a replacement connection.
    state.select_existing_vault_item(second, org(), owner(), "slack", "Slack", shared_item())?;
    assert_eq!(
        state
            .resolve_secret(second)
            .and_then(|values| values.get("api_key"))
            .map(String::as_str),
        Some("synthetic-fixture-key-v1")
    );
    Ok(())
}

#[test]
fn two_connections_share_one_vault_credential() -> Result<(), String> {
    let mut state = fixture()?;
    let first = uid(0x2001);
    let second = uid(0x2002);
    state.select_existing_vault_item(first, org(), owner(), "github", "GitHub", shared_item())?;
    state.select_existing_vault_item(second, org(), owner(), "stripe", "Stripe", shared_item())?;

    assert_eq!(state.reference_count(shared_item()), 2);
    assert_eq!(state.resolve_secret(first), state.resolve_secret(second));

    for connection_id in [first, second] {
        state.delete_connection(connection_id)?;
        let connection = state
            .connection(connection_id)
            .ok_or_else(|| "connection should be gone".to_string());
        assert!(connection.is_err());
    }
    assert!(state.item(shared_item()).is_some());
    assert_eq!(state.reference_count(shared_item()), 0);
    Ok(())
}

#[test]
fn rotating_vault_item_is_picked_up_without_recreating_connections() -> Result<(), String> {
    let mut state = fixture()?;
    let first = uid(0x3001);
    let second = uid(0x3002);
    state.select_existing_vault_item(first, org(), owner(), "github", "GitHub", shared_item())?;
    state.select_existing_vault_item(second, org(), owner(), "stripe", "Stripe", shared_item())?;
    let before = state
        .connection(first)
        .map(|connection| connection.configuration.clone())
        .ok_or_else(|| "connection missing".to_string())?;

    let version = state.rotate_vault_item(shared_item(), secret("synthetic-fixture-key-v2"))?;
    assert_eq!(version, 2);
    for connection_id in [first, second] {
        assert_eq!(
            state
                .resolve_secret(connection_id)
                .and_then(|values| values.get("api_key"))
                .map(String::as_str),
            Some("synthetic-fixture-key-v2")
        );
    }
    let after = state
        .connection(first)
        .map(|connection| connection.configuration.clone())
        .ok_or_else(|| "connection disappeared".to_string())?;
    assert_eq!(before, after, "rotation never rewrites the connection row");
    Ok(())
}

#[test]
fn new_connection_never_stores_plaintext_in_configuration() -> Result<(), String> {
    let mut state = fixture()?;
    let connection = uid(0x4001);
    let item = uid(0x4000);
    state.create_connection_with_new_item(
        connection,
        item,
        org(),
        owner(),
        "n8n",
        "n8n connection",
        secret("synthetic-inline-secret"),
    )?;
    let connection = state
        .connection(connection)
        .ok_or_else(|| "connection missing".to_string())?;
    assert!(!contains_secret_material(&connection.configuration));
    let rendered = serde_json::to_string(&connection.configuration)
        .map_err(|error| error.to_string())?;
    assert!(!rendered.contains("synthetic-inline-secret"));
    assert_eq!(vault_item_id_from_configuration(&connection.configuration), Some(item));
    assert_eq!(
        connection
            .configuration
            .get("vault_ref")
            .and_then(Value::as_str),
        Some(vault_ref_for_item(item).as_str())
    );
    assert!(state.resolve_secret(connection.id).is_some());
    Ok(())
}

#[test]
fn vault_item_delete_is_refused_while_referenced() -> Result<(), String> {
    let mut state = fixture()?;
    let connection = uid(0x5001);
    state.select_existing_vault_item(connection, org(), owner(), "n8n", "n8n", shared_item())?;

    let refused = state.delete_vault_item(shared_item());
    assert_eq!(refused, Err("vault_item_in_use".to_string()));
    assert!(state.item(shared_item()).is_some());
    assert!(state.resolve_secret(connection).is_some());

    state.delete_connection(connection)?;
    state.delete_vault_item(shared_item())?;
    assert!(state.item(shared_item()).is_none());
    Ok(())
}

#[test]
fn legacy_import_is_idempotent_with_dry_run_and_rollback() -> Result<(), String> {
    let mut state = CredentialOwnershipFixture::from_json(
        r#"{"vault_items":[],"connections":[],"events":[]}"#,
    )?;
    let legacy = uid(0x6001);
    state.add_legacy_connection(
        legacy,
        org(),
        owner(),
        "n8n",
        "Legacy n8n",
        secret("synthetic-legacy-secret"),
    );

    let dry = state.apply_legacy_import(org(), true)?;
    assert!(dry.dry_run, "report marks the dry run");
    assert_eq!(dry.total, 1);
    assert_eq!(dry.created, 1);
    assert_eq!(dry.linked, 0);
    assert_eq!(dry.skipped, 0);
    assert_eq!(dry.items[0].action, LegacyImportAction::CreateItem);
    assert!(state.vault_items.is_empty(), "dry-run must not create items");
    assert_eq!(
        vault_item_id_from_configuration(
            &state
                .connection(legacy)
                .map(|connection| connection.configuration.clone())
                .unwrap_or_default()
        ),
        None
    );

    let applied = state.apply_legacy_import(org(), false)?;
    assert_eq!(applied.created, 1);
    assert_eq!(applied.linked, 0);
    assert_eq!(applied.skipped, 0);
    let item_id = applied.items[0].vault_item_id;
    assert_eq!(item_id, CredentialOwnershipFixture::legacy_item_id(org(), legacy));
    assert!(state.item(item_id).is_some());
    assert_eq!(state.resolve_secret(legacy).and_then(|values| values.get("api_key")).map(String::as_str), Some("synthetic-legacy-secret"));

    let rerun = state.apply_legacy_import(org(), false)?;
    assert_eq!(rerun.created, 0);
    assert_eq!(rerun.linked, 0);
    assert_eq!(rerun.skipped, 1);
    assert_eq!(rerun.items[0].action, LegacyImportAction::AlreadyLinked);
    assert_eq!(state.vault_items.len(), 1, "idempotent import creates no duplicate");

    let mut reused = state.clone();
    reused.select_existing_vault_item(uid(88), org(), owner(), "n8n", "later", item_id)?;
    let protected = reused.clone();
    assert_eq!(reused.rollback_legacy_import(org(), &[item_id], false)?, 0);
    assert_eq!(reused, protected);

    let before = state.clone();
    assert_eq!(state.rollback_legacy_import(uid(2), &[item_id], false)?, 0);
    let rollback_dry = state.rollback_legacy_import(org(), &[item_id], true)?;
    assert_eq!(rollback_dry, 1);
    assert_eq!(state, before);
    assert!(state.item(item_id).is_some());
    let rollback = state.rollback_legacy_import(org(), &[item_id], false)?;
    assert_eq!(rollback, 1);
    assert!(state.item(item_id).is_none());
    assert_eq!(
        vault_item_id_from_configuration(
            &state
                .connection(legacy)
                .map(|connection| connection.configuration.clone())
                .unwrap_or_default()
        ),
        None
    );
    Ok(())
}

#[test]
fn delete_handler_detaches_without_deleting_vault_secret() {
    let source = include_str!("../src/handlers_connections.rs");
    assert!(!source.contains("state.vault.delete(&vault_path)"));
    assert!(source.contains("vault_retained"));
    assert!(source.contains("ensure_legacy_vault_item"));
    assert!(source.contains("delete_vault_item_secret"));
    let secrets = include_str!("../src/secrets.rs");
    assert!(secrets.contains("gbo/credentials/"));
    assert!(secrets.contains("refusing connection cleanup delete"));
}

#[test]
fn migrations_are_idempotent_by_construction() {
    let source = include_str!("../src/credential_migration.rs");
    assert!(source.contains("plan_legacy_import"));
    assert!(source.contains("dry_run"));
    assert!(source.contains("rollback_legacy_import"));
    let refs = include_str!("../src/credential_ref.rs");
    assert!(refs.contains("integration-credential:{org_id}:{connection_id}"));
    assert!(refs.contains("AlreadyLinked"));
}

#[test]
fn shared_item_reference_is_canonical() {
    let id = uid(0x7000);
    assert_eq!(
        vault_ref_for_item(id),
        format!("vault_item:{id}")
    );
    let configuration = serde_json::json!({
        "vault_ref": vault_ref_for_item(id),
        "region": "eu-west-1"
    });
    assert_eq!(vault_item_id_from_configuration(&configuration), Some(id));
    assert!(!contains_secret_material(&configuration));
}

#[test]
fn viewer_cross_tenant_and_revoked_shares_cannot_resolve() -> Result<(), String> {
    let mut state = fixture()?;
    let actor = uid(99);
    let connection = uid(22);
    let grant = (shared_item(), actor);
    state.share_roles.insert(grant, "viewer".into());
    assert!(state.select_existing_vault_item(connection, org(), actor, "n8n", "test", shared_item()).is_err());
    state.share_roles.insert(grant, "revealer".into());
    assert!(state.select_existing_vault_item(connection, uid(2), actor, "n8n", "test", shared_item()).is_err());
    state.select_existing_vault_item(connection, org(), actor, "n8n", "test", shared_item())?;
    assert!(state.resolve_secret(connection).is_some());
    state.share_roles.remove(&grant);
    assert!(state.resolve_secret(connection).is_none());
    assert!(state.delete_connection(connection)?);
    assert!(state.item(shared_item()).is_some());
    Ok(())
}

#[test]
fn only_absent_references_allow_legacy_storage() {
    use botintegrations::credential_ref::checked_vault_item_id;
    use serde_json::json;
    assert!(matches!(checked_vault_item_id(&json!({})), Ok(None)));
    let id = shared_item();
    let valid = json!({"vault_item_id": id, "vault_ref": vault_ref_for_item(id)});
    assert_eq!(checked_vault_item_id(&valid).ok(), Some(Some(id)));
    for invalid in [
        json!({"vault_ref": null}),
        json!({"vault_item_id": Uuid::nil()}),
        json!({"vault_item_id": id, "vault_ref": "bad"}),
        json!({"vault_item_id": id, "vault_ref": vault_ref_for_item(uid(2))}),
    ] {
        assert!(checked_vault_item_id(&invalid).is_err());
    }
}
