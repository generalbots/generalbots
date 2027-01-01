//! Deterministic offline fixture for Vault-owned integration credentials
//! (#4540). The fixture mirrors the production ownership rules without a
//! database or Vault so delete-keeps-secret, shared credentials, rotation
//! pickup and legacy migration can be asserted by plain tests.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::credential_ref::{
    credential_item_name, vault_item_id_from_configuration, vault_path_for_item,
    vault_ref_for_item, with_vault_reference,
};

fn one() -> i64 {
    1
}

fn empty_object() -> Value {
    json!({})
}

fn private_visibility() -> String {
    "private".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FixtureVaultItem {
    pub id: Uuid,
    pub org_id: Uuid,
    pub owner_user_id: Uuid,
    pub name: String,
    pub vault_path: String,
    #[serde(default = "one")]
    pub credential_version: i64,
    #[serde(default)]
    pub secret_present: bool,
    #[serde(default)]
    pub secret: BTreeMap<String, String>,
    #[serde(default = "empty_object")]
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FixtureConnection {
    pub id: Uuid,
    pub org_id: Uuid,
    pub owner_user_id: Uuid,
    pub provider_slug: String,
    pub display_name: String,
    pub vault_path: String,
    #[serde(default = "private_visibility")]
    pub visibility: String,
    #[serde(default = "empty_object")]
    pub configuration: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FixtureEvent {
    pub kind: String,
    pub subject_id: String,
    pub action: String,
    #[serde(default = "empty_object")]
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CredentialOwnershipFixture {
    #[serde(default)]
    pub vault_items: Vec<FixtureVaultItem>,
    #[serde(default)]
    pub connections: Vec<FixtureConnection>,
    #[serde(default)]
    pub events: Vec<FixtureEvent>,
    #[serde(skip)]
    pub share_roles: BTreeMap<(Uuid, Uuid), String>,
    #[serde(skip)]
    pub(crate) legacy_secrets: BTreeMap<String, BTreeMap<String, String>>,
}

impl CredentialOwnershipFixture {
    fn can_reveal(&self, item: &FixtureVaultItem, org: Uuid, actor: Uuid) -> bool {
        item.org_id == org && (item.owner_user_id == actor
            || self.share_roles.get(&(item.id, actor)).map(String::as_str) == Some("revealer"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        serde_json::from_str(raw).map_err(|error| format!("invalid fixture json: {error}"))
    }

    pub fn item(&self, item_id: Uuid) -> Option<&FixtureVaultItem> {
        self.vault_items.iter().find(|item| item.id == item_id)
    }

    pub fn connection(&self, connection_id: Uuid) -> Option<&FixtureConnection> {
        self.connections
            .iter()
            .find(|connection| connection.id == connection_id)
    }

    pub fn reference_count(&self, item_id: Uuid) -> usize {
        self.connections
            .iter()
            .filter(|connection| {
                vault_item_id_from_configuration(&connection.configuration) == Some(item_id)
            })
            .count()
    }

    pub(crate) fn push_event(
        &mut self,
        kind: &str,
        subject_id: Uuid,
        action: &str,
        metadata: Value,
    ) {
        self.events.push(FixtureEvent {
            kind: kind.to_string(),
            subject_id: subject_id.to_string(),
            action: action.to_string(),
            metadata,
        });
    }

    pub fn select_existing_vault_item(
        &mut self,
        connection_id: Uuid,
        org_id: Uuid,
        owner_user_id: Uuid,
        provider_slug: &str,
        display_name: &str,
        item_id: Uuid,
    ) -> Result<(), String> {
        let item = self
            .item(item_id)
            .ok_or_else(|| "vault_item_not_found".to_string())?;
        if !self.can_reveal(item, org_id, owner_user_id) {
            return Err("vault_item_not_found".to_string());
        }
        if !item.secret_present {
            return Err("vault_item_secret_missing".to_string());
        }
        if self.connection(connection_id).is_some() {
            return Err("connection_already_exists".to_string());
        }
        let configuration = with_vault_reference(&json!({}), item_id);
        let vault_path = format!("gbo/legacy/connections/{connection_id}");
        self.connections.push(FixtureConnection {
            id: connection_id,
            org_id,
            owner_user_id,
            provider_slug: provider_slug.to_string(),
            display_name: display_name.to_string(),
            vault_path,
            visibility: "private".to_string(),
            configuration,
        });
        self.push_event(
            "connection",
            connection_id,
            "connection.created",
            json!({
                "provider": provider_slug,
                "vault_item_id": item_id.to_string(),
                "vault_ref": vault_ref_for_item(item_id),
            }),
        );
        self.push_event(
            "vault_item",
            item_id,
            "integration_linked",
            json!({ "connection_id": connection_id.to_string(), "provider": provider_slug }),
        );
        Ok(())
    }

    pub fn create_connection_with_new_item(
        &mut self,
        connection_id: Uuid,
        item_id: Uuid,
        org_id: Uuid,
        owner_user_id: Uuid,
        provider_slug: &str,
        display_name: &str,
        secret: BTreeMap<String, String>,
    ) -> Result<(), String> {
        if self.connection(connection_id).is_some() {
            return Err("connection_already_exists".to_string());
        }
        if self.item(item_id).is_some() {
            return Err("vault_item_already_exists".to_string());
        }
        let item_name = credential_item_name(display_name, provider_slug);
        let vault_path = vault_path_for_item(item_id);
        let secret_present = !secret.is_empty();
        self.vault_items.push(FixtureVaultItem {
            id: item_id,
            org_id,
            owner_user_id,
            name: item_name,
            vault_path,
            credential_version: 1,
            secret_present,
            secret,
            metadata: json!({ "source": "integration", "provider": provider_slug }),
        });
        let configuration = with_vault_reference(&json!({}), item_id);
        let connection_path = format!("gbo/legacy/connections/{connection_id}");
        self.connections.push(FixtureConnection {
            id: connection_id,
            org_id,
            owner_user_id,
            provider_slug: provider_slug.to_string(),
            display_name: display_name.to_string(),
            vault_path: connection_path,
            visibility: "private".to_string(),
            configuration,
        });
        self.push_event(
            "vault_item",
            item_id,
            "create",
            json!({ "source": "integration", "provider": provider_slug }),
        );
        self.push_event(
            "connection",
            connection_id,
            "connection.created",
            json!({
                "provider": provider_slug,
                "vault_item_id": item_id.to_string(),
                "vault_ref": vault_ref_for_item(item_id),
            }),
        );
        Ok(())
    }

    pub fn delete_connection(&mut self, connection_id: Uuid) -> Result<bool, String> {
        let Some(index) = self
            .connections
            .iter()
            .position(|connection| connection.id == connection_id)
        else {
            return Ok(false);
        };
        let removed = self.connections.remove(index);
        let item_id = vault_item_id_from_configuration(&removed.configuration);
        let metadata = match item_id {
            Some(id) => json!({
                "provider": removed.provider_slug,
                "vault_item_id": id.to_string(),
                "vault_ref": vault_ref_for_item(id),
            }),
            None => json!({ "provider": removed.provider_slug }),
        };
        self.push_event("connection", connection_id, "connection.deleted", metadata);
        if let Some(item_id) = item_id {
            self.push_event(
                "vault_item",
                item_id,
                "integration_detached",
                json!({ "connection_id": connection_id.to_string() }),
            );
        }
        Ok(true)
    }

    pub fn resolve_secret(&self, connection_id: Uuid) -> Option<&BTreeMap<String, String>> {
        let connection = self.connection(connection_id)?;
        let item_id = vault_item_id_from_configuration(&connection.configuration)?;
        let item = self.item(item_id)?;
        if item.secret_present && self.can_reveal(item, connection.org_id, connection.owner_user_id) {
            Some(&item.secret)
        } else {
            None
        }
    }

    pub fn rotate_vault_item(
        &mut self,
        item_id: Uuid,
        secret: BTreeMap<String, String>,
    ) -> Result<i64, String> {
        let Some(item) = self.vault_items.iter_mut().find(|item| item.id == item_id) else {
            return Err("vault_item_not_found".to_string());
        };
        item.credential_version += 1;
        item.secret_present = !secret.is_empty();
        item.secret = secret;
        let version = item.credential_version;
        self.push_event(
            "vault_item",
            item_id,
            "rotate",
            json!({ "version": version }),
        );
        Ok(version)
    }

    pub fn delete_vault_item(&mut self, item_id: Uuid) -> Result<(), String> {
        if self.reference_count(item_id) > 0 {
            return Err("vault_item_in_use".to_string());
        }
        let Some(index) = self.vault_items.iter().position(|item| item.id == item_id) else {
            return Err("vault_item_not_found".to_string());
        };
        let item = self.vault_items.remove(index);
        self.push_event(
            "vault_item",
            item_id,
            "delete",
            json!({ "name": item.name }),
        );
        Ok(())
    }
}
