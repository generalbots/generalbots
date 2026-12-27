//! Legacy-import helpers for the deterministic credential fixture (#4540).

use std::collections::BTreeMap;

use serde_json::{json, Value};
use uuid::Uuid;

use crate::credential_fixture::{
    CredentialOwnershipFixture, FixtureConnection, FixtureVaultItem,
};
use crate::credential_ref::{
    legacy_connection_item_id, plan_legacy_import, vault_item_id_from_configuration,
    with_vault_reference, without_vault_reference, ExistingVaultItem, LegacyConnection,
    LegacyImportReport,
};

impl CredentialOwnershipFixture {
    pub fn add_legacy_connection(
        &mut self,
        connection_id: Uuid,
        org_id: Uuid,
        owner_user_id: Uuid,
        provider_slug: &str,
        display_name: &str,
        secret: BTreeMap<String, String>,
    ) {
        let vault_path = format!(
            "gbo/{org_id}/branch/{provider_slug}/integrations/{connection_id}"
        );
        if !secret.is_empty() {
            self.legacy_secrets.insert(vault_path.clone(), secret);
        }
        self.connections.push(FixtureConnection {
            id: connection_id,
            org_id,
            owner_user_id,
            provider_slug: provider_slug.to_string(),
            display_name: display_name.to_string(),
            vault_path,
            visibility: "private".to_string(),
            configuration: json!({ "region": "us-east-1" }),
        });
    }

    pub fn plan_legacy_import(&self, org_id: Uuid, dry_run: bool) -> LegacyImportReport {
        let connections: Vec<LegacyConnection> = self
            .connections
            .iter()
            .filter(|connection| connection.org_id == org_id)
            .map(|connection| LegacyConnection {
                connection_id: connection.id,
                provider_slug: connection.provider_slug.clone(),
                display_name: connection.display_name.clone(),
                vault_path: connection.vault_path.clone(),
                configuration: connection.configuration.clone(),
            })
            .collect();
        let existing: Vec<ExistingVaultItem> = self
            .vault_items
            .iter()
            .filter(|item| item.org_id == org_id)
            .map(|item| ExistingVaultItem {
                id: item.id,
                vault_path: item.vault_path.clone(),
            })
            .collect();
        plan_legacy_import(org_id, &connections, &existing, dry_run)
    }

    pub fn apply_legacy_import(
        &mut self,
        org_id: Uuid,
        dry_run: bool,
    ) -> Result<LegacyImportReport, String> {
        let report = self.plan_legacy_import(org_id, dry_run);
        if dry_run {
            return Ok(report);
        }
        for planned in &report.items {
            if planned.action == crate::credential_ref::LegacyImportAction::AlreadyLinked {
                continue;
            }
            if planned.action == crate::credential_ref::LegacyImportAction::CreateItem {
                let secret = self
                    .legacy_secrets
                    .get(&planned.vault_path)
                    .cloned()
                    .unwrap_or_default();
                let item = FixtureVaultItem {
                    id: planned.vault_item_id,
                    org_id,
                    owner_user_id: self
                        .connection(planned.connection_id)
                        .map(|connection| connection.owner_user_id)
                        .unwrap_or_else(Uuid::nil),
                    name: planned.name.clone(),
                    vault_path: planned.vault_path.clone(),
                    credential_version: 1,
                    secret_present: !secret.is_empty(),
                    secret,
                    metadata: json!({
                        "source": "integration_legacy_import",
                        "provider": planned.provider_slug,
                        "connection_id": planned.connection_id.to_string(),
                    }),
                };
                self.vault_items.push(item);
                self.push_event(
                    "vault_item",
                    planned.vault_item_id,
                    "import",
                    json!({ "connection_id": planned.connection_id.to_string() }),
                );
            }
            if let Some(connection) = self
                .connections
                .iter_mut()
                .find(|connection| connection.id == planned.connection_id)
            {
                connection.configuration = with_vault_reference(
                    &connection.configuration,
                    planned.vault_item_id,
                );
            }
            self.push_event(
                "vault_item",
                planned.vault_item_id,
                "integration_linked",
                json!({ "connection_id": planned.connection_id.to_string() }),
            );
        }
        Ok(report)
    }

    pub fn rollback_legacy_import(
        &mut self,
        org_id: Uuid,
        item_ids: &[Uuid],
        dry_run: bool,
    ) -> Result<usize, String> {
        let mut detached = 0usize;
        for connection in self
            .connections
            .iter_mut()
            .filter(|connection| connection.org_id == org_id)
        {
            if let Some(item_id) = vault_item_id_from_configuration(&connection.configuration) {
                if item_ids.contains(&item_id) {
                    connection.configuration =
                        without_vault_reference(&connection.configuration);
                    detached += 1;
                }
            }
        }
        if dry_run {
            return Ok(detached);
        }
        for item_id in item_ids {
            let item = self.item(*item_id).cloned();
            if let Some(item) = item {
                let imported = item.metadata.get("source").and_then(Value::as_str)
                    == Some("integration_legacy_import");
                if imported && self.reference_count(*item_id) == 0 {
                    self.legacy_secrets
                        .insert(item.vault_path.clone(), item.secret.clone());
                    self.vault_items.retain(|candidate| candidate.id != *item_id);
                    self.push_event(
                        "vault_item",
                        *item_id,
                        "rollback",
                        json!({ "kept_legacy_path": item.vault_path }),
                    );
                }
            }
        }
        Ok(detached)
    }

    pub fn legacy_item_id(org_id: Uuid, connection_id: Uuid) -> Uuid {
        legacy_connection_item_id(org_id, connection_id)
    }
}
