//! Vault-owned credential reference rules for Integrations (#4540).
//!
//! A connection owns no secret: `configuration.vault_ref` (canonical
//! `vault_item:<uuid>`) and `configuration.vault_item_id` point at one
//! `vault_items` row. The same item may back several connections, so removing
//! a connection only detaches the row and never deletes the Vault item.
//!
//! Everything here is pure and deterministic so the ownership contract can be
//! verified offline without a database or Vault instance.

use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::request::secret_configuration_entry;

pub const VAULT_REF_PREFIX: &str = "vault_item:";
pub const VAULT_ITEM_ID_KEY: &str = "vault_item_id";
pub const VAULT_REF_KEY: &str = "vault_ref";

/// Canonical reference stored in a connection configuration.
pub fn vault_ref_for_item(item_id: Uuid) -> String {
    format!("{VAULT_REF_PREFIX}{item_id}")
}

/// Parses `vault_item:<uuid>` (or a bare UUID string for tolerant callers).
pub fn parse_vault_ref(raw: &str) -> Option<Uuid> {
    let trimmed = raw.trim();
    let candidate = trimmed
        .strip_prefix(VAULT_REF_PREFIX)
        .unwrap_or(trimmed)
        .trim();
    Uuid::parse_str(candidate).ok()
}

/// Reads the referenced Vault item id from a connection configuration.
pub fn vault_item_id_from_configuration(configuration: &Value) -> Option<Uuid> {
    let object = configuration.as_object()?;
    if let Some(raw) = object.get(VAULT_ITEM_ID_KEY).and_then(Value::as_str) {
        if let Some(id) = parse_vault_ref(raw) {
            return Some(id);
        }
    }
    object
        .get(VAULT_REF_KEY)
        .and_then(Value::as_str)
        .and_then(parse_vault_ref)
}

/// Only absent keys identify legacy storage. Invalid or conflicting keys
/// must never route a read back to the old per-connection secret.
pub fn checked_vault_item_id(configuration: &Value) -> Result<Option<Uuid>, crate::error::IntegrationError> {
    use crate::error::IntegrationError;
    let mut result = None;
    for key in [VAULT_ITEM_ID_KEY, VAULT_REF_KEY] {
        if let Some(value) = configuration.get(key) {
            let id = value.as_str().and_then(parse_vault_ref).ok_or(IntegrationError::NotFound)?;
            if id.is_nil() || result.is_some_and(|previous| previous != id) {
                return Err(IntegrationError::NotFound);
            }
            result = Some(id);
        }
    }
    Ok(result)
}

/// Canonical Vault KV path owned by the Vault app for one item.
pub fn vault_path_for_item(item_id: Uuid) -> String {
    format!("gbo/credentials/{item_id}")
}

fn scrub_secret_ish(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut clean = Map::new();
            for (key, item) in map {
                if secret_configuration_entry(key, item) {
                    continue;
                }
                clean.insert(key.clone(), scrub_secret_ish(item));
            }
            Value::Object(clean)
        }
        Value::Array(items) => Value::Array(items.iter().map(scrub_secret_ish).collect()),
        other => other.clone(),
    }
}

/// Returns a copy of the connection configuration carrying only the Vault
/// reference and non-secret settings. Secret-shaped keys are dropped here as a
/// last line of defence: no plaintext credential may enter the row.
pub fn with_vault_reference(configuration: &Value, item_id: Uuid) -> Value {
    let mut clean = match scrub_secret_ish(configuration) {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    clean.remove(VAULT_ITEM_ID_KEY);
    clean.remove(VAULT_REF_KEY);
    clean.insert(
        VAULT_REF_KEY.to_string(),
        Value::String(vault_ref_for_item(item_id)),
    );
    clean.insert(
        VAULT_ITEM_ID_KEY.to_string(),
        Value::String(item_id.to_string()),
    );
    Value::Object(clean)
}

/// Returns a copy of the configuration with the Vault reference removed and
/// secret-shaped keys scrubbed (used by rollback/import planning).
pub fn without_vault_reference(configuration: &Value) -> Value {
    let mut clean = match scrub_secret_ish(configuration) {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    clean.remove(VAULT_ITEM_ID_KEY);
    clean.remove(VAULT_REF_KEY);
    Value::Object(clean)
}

/// True when `configuration` looks like it still carries a plaintext secret.
pub fn contains_secret_material(configuration: &Value) -> bool {
    match configuration {
        Value::Object(map) => map
            .iter()
            .any(|(key, value)| secret_configuration_entry(key, value) || contains_secret_material(value)),
        Value::Array(items) => items.iter().any(contains_secret_material),
        _ => false,
    }
}

/// Safe Vault item display name derived from a connection.
pub fn credential_item_name(display_name: &str, provider_slug: &str) -> String {
    let trimmed = display_name.trim();
    let fallback = provider_slug.trim();
    let raw = if trimmed.is_empty() {
        if fallback.is_empty() {
            "Integration credential"
        } else {
            fallback
        }
    } else {
        trimmed
    };
    raw.chars().take(200).collect()
}

/// Deterministic Vault item id for a legacy connection migration. Running the
/// import twice resolves to the same item and therefore stays idempotent.
pub fn legacy_connection_item_id(org_id: Uuid, connection_id: Uuid) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("integration-credential:{org_id}:{connection_id}").as_bytes(),
    )
}

#[derive(Debug, Clone)]
pub struct LegacyConnection {
    pub connection_id: Uuid,
    pub provider_slug: String,
    pub display_name: String,
    pub vault_path: String,
    pub configuration: Value,
}

#[derive(Debug, Clone)]
pub struct ExistingVaultItem {
    pub id: Uuid,
    pub vault_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyImportAction {
    CreateItem,
    LinkExisting,
    AlreadyLinked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyImportItem {
    pub connection_id: Uuid,
    pub vault_item_id: Uuid,
    pub vault_ref: String,
    pub action: LegacyImportAction,
    pub name: String,
    pub vault_path: String,
    pub provider_slug: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LegacyImportReport {
    pub dry_run: bool,
    pub total: usize,
    pub created: usize,
    pub linked: usize,
    pub skipped: usize,
    pub items: Vec<LegacyImportItem>,
}

/// Plans the idempotent legacy import. Existing items are matched by their
/// Vault path first, then by the deterministic item id, so re-running never
/// duplicates a `vault_items` row or rewrites an already-linked connection.
pub fn plan_legacy_import(
    org_id: Uuid,
    connections: &[LegacyConnection],
    existing_items: &[ExistingVaultItem],
    dry_run: bool,
) -> LegacyImportReport {
    let mut ordered: Vec<&LegacyConnection> = connections.iter().collect();
    ordered.sort_by_key(|connection| connection.connection_id);

    let mut items = Vec::with_capacity(ordered.len());
    let mut created = 0usize;
    let mut linked = 0usize;
    let mut skipped = 0usize;

    for connection in ordered {
        if let Some(existing_id) = vault_item_id_from_configuration(&connection.configuration) {
            skipped += 1;
            items.push(LegacyImportItem {
                connection_id: connection.connection_id,
                vault_item_id: existing_id,
                vault_ref: vault_ref_for_item(existing_id),
                action: LegacyImportAction::AlreadyLinked,
                name: credential_item_name(&connection.display_name, &connection.provider_slug),
                vault_path: connection.vault_path.clone(),
                provider_slug: connection.provider_slug.clone(),
            });
            continue;
        }

        let path = connection.vault_path.trim();
        let deterministic_id = legacy_connection_item_id(org_id, connection.connection_id);
        let matched = existing_items
            .iter()
            .find(|item| !path.is_empty() && item.vault_path == path)
            .or_else(|| existing_items.iter().find(|item| item.id == deterministic_id));

        if let Some(existing) = matched {
            linked += 1;
            items.push(LegacyImportItem {
                connection_id: connection.connection_id,
                vault_item_id: existing.id,
                vault_ref: vault_ref_for_item(existing.id),
                action: LegacyImportAction::LinkExisting,
                name: credential_item_name(&connection.display_name, &connection.provider_slug),
                vault_path: path.to_string(),
                provider_slug: connection.provider_slug.clone(),
            });
            continue;
        }

        created += 1;
        items.push(LegacyImportItem {
            connection_id: connection.connection_id,
            vault_item_id: deterministic_id,
            vault_ref: vault_ref_for_item(deterministic_id),
            action: LegacyImportAction::CreateItem,
            name: credential_item_name(&connection.display_name, &connection.provider_slug),
            vault_path: if path.is_empty() {
                vault_path_for_item(deterministic_id)
            } else {
                path.to_string()
            },
            provider_slug: connection.provider_slug.clone(),
        });
    }

    LegacyImportReport {
        dry_run,
        total: items.len(),
        created,
        linked,
        skipped,
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reference_round_trips_and_rejects_garbage() {
        let id = Uuid::from_u128(0x4540);
        let config = with_vault_reference(
            &json!({ "region": "us-east-1", "api_key": "inline-secret" }),
            id,
        );
        assert_eq!(vault_item_id_from_configuration(&config), Some(id));
        assert_eq!(
            config.get(VAULT_REF_KEY).and_then(Value::as_str),
            Some(vault_ref_for_item(id).as_str())
        );
        assert!(config.get("api_key").is_none());
        assert!(!contains_secret_material(&config));
        assert_eq!(parse_vault_ref("not-a-uuid"), None);
        assert_eq!(
            parse_vault_ref(&vault_ref_for_item(id)),
            Some(id)
        );
    }

    #[test]
    fn detaching_removes_only_the_reference() {
        let id = Uuid::from_u128(0x99);
        let config = with_vault_reference(&json!({ "region": "eu" }), id);
        let detached = without_vault_reference(&config);
        assert_eq!(detached, json!({ "region": "eu" }));
        assert_eq!(vault_item_id_from_configuration(&detached), None);
    }

    #[test]
    fn item_name_is_bounded_and_never_empty() {
        assert_eq!(credential_item_name("  ", "n8n"), "n8n");
        assert_eq!(credential_item_name("", ""), "Integration credential");
        assert_eq!(credential_item_name(&"x".repeat(260), "p").len(), 200);
    }
}
