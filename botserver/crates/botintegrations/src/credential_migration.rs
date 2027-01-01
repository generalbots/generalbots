//! Idempotent migration of legacy per-connection Vault paths to Vault-owned
//! `vault_items` references (#4540), including dry-run reporting and rollback.

use diesel::prelude::*;
use diesel::sql_types::{Jsonb, Text, Uuid as SqlUuid};
use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::utils::DbPool;

use crate::credential_ref::{
    plan_legacy_import, vault_ref_for_item, with_vault_reference, without_vault_reference,
    ExistingVaultItem, LegacyConnection, LegacyImportAction, LegacyImportReport,
};
use crate::credential_store::{self, VaultAuditEvent};
use crate::error::IntegrationError;
use crate::repository;
use crate::scope::ConnectionScope;
use crate::secrets::ConnectionVault;

#[cfg(test)]
#[path = "credential_migration_tests.rs"]
mod tests;

#[derive(Debug, PartialEq, QueryableByName)]
struct LegacyConnectionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    bot_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    owner_user_id: Uuid,
    #[diesel(sql_type = Text)]
    provider_slug: String,
    #[diesel(sql_type = Text)]
    display_name: String,
    #[diesel(sql_type = Text)]
    vault_path: String,
    #[diesel(sql_type = Jsonb)]
    configuration: Value,
}

#[derive(Debug, QueryableByName)]
struct ExistingItemRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    vault_path: String,
}

#[derive(Debug, QueryableByName)]
struct RollbackItemRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    vault_path: String,
    #[diesel(sql_type = Jsonb)]
    metadata: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct LegacyRollbackItem {
    pub vault_item_id: Uuid,
    pub detached_connections: usize,
    pub deleted_item: bool,
    pub kept_legacy_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LegacyRollbackReport {
    pub dry_run: bool,
    pub detached: usize,
    pub deleted: usize,
    pub items: Vec<LegacyRollbackItem>,
}

fn load_legacy_connections(
    conn: &mut PgConnection,
    org_id: Uuid,
) -> Result<Vec<LegacyConnectionRow>, IntegrationError> {
    let rows: Vec<LegacyConnectionRow> = diesel::sql_query(
        "SELECT id, org_id, branch_id, bot_id, owner_user_id, provider_slug, display_name, \
                vault_path, configuration \
         FROM integration_connections \
         WHERE org_id = $1 \
           AND COALESCE(configuration->>'vault_item_id', '') = '' \
           AND COALESCE(configuration->>'vault_ref', '') = '' \
         ORDER BY id ASC",
    )
    .bind::<SqlUuid, _>(org_id)
    .load(conn)?;
    Ok(rows)
}

fn load_existing_items(
    conn: &mut PgConnection,
    org_id: Uuid,
) -> Result<Vec<ExistingItemRow>, IntegrationError> {
    let rows: Vec<ExistingItemRow> = diesel::sql_query(
        "SELECT id, vault_path FROM vault_items WHERE org_id = $1 ORDER BY id ASC",
    )
    .bind::<SqlUuid, _>(org_id)
    .load(conn)?;
    Ok(rows)
}

async fn vault_has_secret(vault: &ConnectionVault, path: &str) -> Result<bool, IntegrationError> {
    match vault.load_strict(path).await {
        Ok(value) => Ok(value
            .as_object()
            .map(|entries| !entries.is_empty())
            .unwrap_or(false)),
        Err(error @ IntegrationError::Validation(_)) => Err(error),
        Err(IntegrationError::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Imports legacy integration secrets into `vault_items` metadata and
/// backfills `vault_ref`/`vault_item_id`. Dry-run never mutates a row.
pub async fn import_legacy_credentials(
    pool: &DbPool,
    vault: &ConnectionVault,
    org_id: Uuid,
    actor_user_id: Uuid,
    actor_email: Option<&str>,
    dry_run: bool,
) -> Result<LegacyImportReport, IntegrationError> {
    let (connections, existing) = {
        let mut conn = pool.get()?;
        let legacy = load_legacy_connections(&mut conn, org_id)?;
        let items = load_existing_items(&mut conn, org_id)?;
        (legacy, items)
    };

    let plan_input: Vec<LegacyConnection> = connections
        .iter()
        .map(|row| LegacyConnection {
            connection_id: row.id,
            provider_slug: row.provider_slug.clone(),
            display_name: row.display_name.clone(),
            vault_path: row.vault_path.clone(),
            configuration: row.configuration.clone(),
        })
        .collect();
    let existing_input: Vec<ExistingVaultItem> = existing
        .iter()
        .map(|row| ExistingVaultItem {
            id: row.id,
            vault_path: row.vault_path.clone(),
        })
        .collect();
    let report = plan_legacy_import(org_id, &plan_input, &existing_input, dry_run);
    if dry_run {
        return Ok(report);
    }

    let mut secret_flags = Vec::with_capacity(report.items.len());
    for item in &report.items {
        if item.action == LegacyImportAction::AlreadyLinked {
            secret_flags.push(false);
        } else {
            secret_flags.push(vault_has_secret(vault, &item.vault_path).await?);
        }
    }
    let mut conn = pool.get()?;
    // Vault reads happen outside the transaction. Recheck the planned source
    // under lock before creating any metadata or changing a connection.
    conn.transaction::<_, IntegrationError, _>(|conn| {
        for (item, secret_present) in report.items.iter().zip(secret_flags) {
            if item.action == LegacyImportAction::AlreadyLinked {
                continue;
            }
            let row = connections.iter().find(|row| row.id == item.connection_id)
                .ok_or(IntegrationError::Conflict)?;
            lock_import_source(conn, row)?;
            if item.action == LegacyImportAction::CreateItem {
                let metadata = json!({
                    "source": "integration_legacy_import",
                    "provider": item.provider_slug,
                    "connection_id": item.connection_id.to_string(),
                });
                credential_store::insert_vault_item_record(
                    conn,
                    org_id,
                    Some(row.branch_id),
                    row.owner_user_id,
                    item.vault_item_id,
                    &item.name,
                    &item.vault_path,
                    &metadata,
                    secret_present,
                )?;
                credential_store::audit_vault_event(
                    conn,
                    VaultAuditEvent {
                        org_id,
                        item_id: Some(item.vault_item_id),
                        actor_user_id: Some(actor_user_id),
                        actor_email,
                        action: "import",
                        allowed: true,
                        reason: Some("legacy_integration_connection"),
                        metadata: json!({
                            "connection_id": item.connection_id.to_string(),
                            "provider": item.provider_slug,
                            "secret_present": secret_present,
                        }),
                    },
                );
            }
            let configuration = with_vault_reference(&row.configuration, item.vault_item_id);
            if !credential_store::update_connection_configuration(
                conn,
                org_id,
                item.connection_id,
                &configuration,
            )? {
                return Err(IntegrationError::Conflict);
            }
            credential_store::audit_vault_event(
                conn,
                VaultAuditEvent {
                    org_id,
                    item_id: Some(item.vault_item_id),
                    actor_user_id: Some(actor_user_id),
                    actor_email,
                    action: "integration_linked",
                    allowed: true,
                    reason: Some("legacy_import"),
                    metadata: json!({
                        "connection_id": item.connection_id.to_string(),
                        "vault_ref": vault_ref_for_item(item.vault_item_id),
                    }),
                },
            );
            let scope = ConnectionScope {
                user_id: row.owner_user_id,
                org_id: row.org_id,
                branch_id: row.branch_id,
                bot_id: row.bot_id,
            };
            repository::record_event(
                conn,
                &scope,
                &repository::NewConnectionEvent {
                    connection_id: Some(item.connection_id),
                    actor_user_id,
                    event_type: "credential.imported",
                    outcome: "ok",
                    risk_level: "low",
                    metadata: &json!({
                        "provider": item.provider_slug,
                        "vault_item_id": item.vault_item_id.to_string(),
                        "vault_ref": vault_ref_for_item(item.vault_item_id),
                        "secret_present": secret_present,
                    }),
                },
            )?;
        }
        Ok(())
    })?;
    Ok(report)
}

fn lock_import_source(
    conn: &mut PgConnection,
    planned: &LegacyConnectionRow,
) -> Result<(), IntegrationError> {
    let current = diesel::sql_query(
        "SELECT id, org_id, branch_id, bot_id, owner_user_id, provider_slug, display_name, \
                vault_path, configuration FROM integration_connections \
         WHERE org_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind::<SqlUuid, _>(planned.org_id)
    .bind::<SqlUuid, _>(planned.id)
    .get_result::<LegacyConnectionRow>(conn)
    .optional()?;
    if current.as_ref() != Some(planned) {
        return Err(IntegrationError::Conflict);
    }
    Ok(())
}

/// Detaches imported references and removes only metadata rows created by the
/// import. Secrets stay at their legacy Vault KV path so rollback never
/// destroys credential material.
pub fn rollback_legacy_import(
    conn: &mut PgConnection,
    org_id: Uuid,
    item_ids: &[Uuid],
    actor_user_id: Uuid,
    actor_email: Option<&str>,
    dry_run: bool,
) -> Result<LegacyRollbackReport, IntegrationError> {
    conn.transaction(|conn| {
        rollback_import_rows(conn, org_id, item_ids, actor_user_id, actor_email, dry_run)
    })
}

fn rollback_import_rows(
    conn: &mut PgConnection,
    org_id: Uuid,
    item_ids: &[Uuid],
    actor_user_id: Uuid,
    actor_email: Option<&str>,
    dry_run: bool,
) -> Result<LegacyRollbackReport, IntegrationError> {
    let mut items = Vec::with_capacity(item_ids.len());
    let mut total_detached = 0usize;
    let mut total_deleted = 0usize;

    for item_id in item_ids {
        let item: Option<RollbackItemRow> = diesel::sql_query(
            "SELECT id, vault_path, metadata FROM vault_items \
             WHERE id = $1 AND org_id = $2 AND metadata->>'source' = 'integration_legacy_import' \
               AND NOT EXISTS (SELECT 1 FROM vault_item_shares WHERE item_id = $1) FOR UPDATE",
        )
        .bind::<SqlUuid, _>(*item_id)
        .bind::<SqlUuid, _>(org_id)
        .get_result(conn)
        .optional()?;
        let Some(item) = item else {
            continue;
        };
        let referencing: Vec<LegacyConnectionRow> = diesel::sql_query(
            "SELECT id, org_id, branch_id, bot_id, owner_user_id, provider_slug, display_name, \
                    vault_path, configuration \
             FROM integration_connections \
             WHERE org_id = $1 \
               AND (configuration->>'vault_item_id' = $2 \
                    OR configuration->>'vault_ref' = $3) FOR UPDATE",
        )
        .bind::<SqlUuid, _>(org_id)
        .bind::<Text, _>(item_id.to_string())
        .bind::<Text, _>(vault_ref_for_item(*item_id))
        .load(conn)?;

        // Never strip later bindings or restore a legacy path for a different row.
        if referencing.iter().any(|row| {
            row.vault_path != item.vault_path || item.metadata["connection_id"] != row.id.to_string()
                || crate::credential_ref::checked_vault_item_id(&row.configuration).ok() != Some(Some(item.id))
        }) {
            continue;
        }
        for row in &referencing {
            if !dry_run {
                let configuration = without_vault_reference(&row.configuration);
                credential_store::update_connection_configuration(
                    conn,
                    org_id,
                    row.id,
                    &configuration,
                )?;
                credential_store::audit_vault_event(
                    conn,
                    VaultAuditEvent {
                        org_id,
                        item_id: Some(*item_id),
                        actor_user_id: Some(actor_user_id),
                        actor_email,
                        action: "integration_detached",
                        allowed: true,
                        reason: Some("legacy_import_rollback"),
                        metadata: json!({ "connection_id": row.id.to_string() }),
                    },
                );
            }
        }
        if !dry_run {
            credential_store::delete_vault_item_record(conn, org_id, *item_id)?;
            credential_store::audit_vault_event(
                conn,
                VaultAuditEvent {
                    org_id,
                    item_id: Some(*item_id),
                    actor_user_id: Some(actor_user_id),
                    actor_email,
                    action: "rollback",
                    allowed: true,
                    reason: Some("legacy_import_rollback"),
                    metadata: json!({
                        "kept_legacy_path": item.vault_path,
                    }),
                },
            );
        }
        total_detached += referencing.len();
        total_deleted += 1;
        items.push(LegacyRollbackItem {
            vault_item_id: item.id,
            detached_connections: referencing.len(),
            deleted_item: true,
            kept_legacy_path: Some(item.vault_path),
        });
    }

    Ok(LegacyRollbackReport {
        dry_run,
        detached: total_detached,
        deleted: total_deleted,
        items,
    })
}
