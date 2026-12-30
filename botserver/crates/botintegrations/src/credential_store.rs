//! Database and audit side of Vault-owned integration credentials (#4540).
//!
//! `botcoresecrets` remains the only secret backend. These helpers manage the
//! `vault_items` metadata row, its reference count and the audit trail; they
//! never store a secret value in PostgreSQL.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Jsonb, Nullable, Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::credential_ref::{legacy_connection_item_id, vault_ref_for_item};
use crate::error::IntegrationError;
use crate::scope::ConnectionScope;

#[derive(Debug, Clone, QueryableByName)]
pub struct VaultItemRecord {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Text)]
    pub vault_path: String,
    #[diesel(sql_type = BigInt)]
    pub credential_version: i64,
    #[diesel(sql_type = SqlUuid)]
    pub owner_user_id: Uuid,
    #[diesel(sql_type = Bool)]
    pub secret_present: bool,
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct BoolRow {
    #[diesel(sql_type = Bool)]
    shared: bool,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

#[derive(QueryableByName)]
struct VersionRow {
    #[diesel(sql_type = BigInt)]
    credential_version: i64,
}

pub fn find_vault_item_by_id(
    conn: &mut PgConnection,
    org_id: Uuid,
    item_id: Uuid,
) -> Result<Option<VaultItemRecord>, IntegrationError> {
    Ok(diesel::sql_query(
        "SELECT v.id, v.name, v.vault_path, v.credential_version, v.owner_user_id, \
                v.secret_present \
         FROM vault_items v WHERE v.id = $1 AND v.org_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(org_id)
    .get_result::<VaultItemRecord>(conn)
    .optional()?)
}

/// Loads a Vault item only when the caller owns it, has a revealer share, or is
/// an administrator. Missing and unshared items both answer `None` so callers
/// cannot probe another tenant's credential ids.
pub fn find_accessible_vault_item(
    conn: &mut PgConnection,
    org_id: Uuid,
    caller_user_id: Uuid,
    is_admin: bool,
    item_id: Uuid,
) -> Result<Option<VaultItemRecord>, IntegrationError> {
    Ok(diesel::sql_query(
        "SELECT v.id, v.name, v.vault_path, v.credential_version, v.owner_user_id, \
                v.secret_present \
         FROM vault_items v \
         WHERE v.id = $1 AND v.org_id = $2 \
           AND ($3 OR v.owner_user_id = $4 \
                OR EXISTS (SELECT 1 FROM vault_item_shares s \
                           WHERE s.item_id = v.id AND s.user_id = $4 AND s.role = 'revealer')) \
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<Bool, _>(is_admin)
    .bind::<SqlUuid, _>(caller_user_id)
    .get_result::<VaultItemRecord>(conn)
    .optional()?)
}

pub fn has_share(
    conn: &mut PgConnection,
    item_id: Uuid,
    user_id: Uuid,
) -> Result<bool, IntegrationError> {
    let row: BoolRow = diesel::sql_query(
        "SELECT EXISTS (SELECT 1 FROM vault_item_shares \
         WHERE item_id = $1 AND user_id = $2 AND role = 'revealer') AS shared",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(user_id)
    .get_result(conn)?;
    Ok(row.shared)
}

pub fn count_references(
    conn: &mut PgConnection,
    org_id: Uuid,
    item_id: Uuid,
) -> Result<i64, IntegrationError> {
    let item_text = item_id.to_string();
    let vault_ref = vault_ref_for_item(item_id);
    let row: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM integration_connections \
         WHERE org_id = $1 \
           AND (configuration->>'vault_item_id' = $2 \
                OR configuration->>'vault_ref' = $3)",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Text, _>(&item_text)
    .bind::<Text, _>(&vault_ref)
    .get_result(conn)?;
    Ok(row.count)
}

/// Inserts the metadata row for a Vault-owned credential. The secret itself
/// must already be written through `botcoresecrets` at `vault_path`.
pub fn insert_vault_item_record(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
    owner_user_id: Uuid,
    item_id: Uuid,
    name: &str,
    vault_path: &str,
    metadata: &Value,
    secret_present: bool,
) -> Result<(), IntegrationError> {
    diesel::sql_query(
        "INSERT INTO vault_items \
         (id, org_id, branch_id, owner_user_id, name, category, environment, username, \
          url, notes, status, expires_at, last_rotated_at, credential_version, tags, \
          metadata, vault_path, secret_present) \
         VALUES ($1, $2, $3, $4, $5, 'app', 'prod', NULL, NULL, NULL, 'active', NULL, \
                 NULL, 1, NULL, $6, $7, $8)",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .bind::<SqlUuid, _>(owner_user_id)
    .bind::<Text, _>(name)
    .bind::<Jsonb, _>(metadata)
    .bind::<Text, _>(vault_path)
    .bind::<Bool, _>(secret_present)
    .execute(conn)?;
    Ok(())
}

pub fn insert_integration_vault_item(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    item_id: Uuid,
    name: &str,
    provider_slug: &str,
    vault_path: &str,
    secret_present: bool,
) -> Result<(), IntegrationError> {
    let metadata = json!({
        "source": "integration",
        "provider": provider_slug,
    });
    insert_vault_item_record(
        conn,
        scope.org_id,
        Some(scope.branch_id),
        scope.owner_user_id(),
        item_id,
        name,
        vault_path,
        &metadata,
        secret_present,
    )
}

#[derive(Debug, PartialEq, Eq)]
pub enum ItemDeletion {
    Deleted,
    Missing,
    InUse(i64),
}

/// Serialize deletion with the key-share lock taken by connection insertion.
/// Count in a separate statement after waiting so READ COMMITTED sees new links.
pub fn delete_unreferenced_item(
    conn: &mut PgConnection,
    org_id: Uuid,
    item_id: Uuid,
) -> Result<ItemDeletion, IntegrationError> {
    conn.transaction(|conn| {
        let item = diesel::sql_query(
            "SELECT id FROM vault_items WHERE id = $1 AND org_id = $2 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(item_id)
        .bind::<SqlUuid, _>(org_id)
        .get_result::<IdRow>(conn)
        .optional()?;
        if item.is_none() {
            return Ok(ItemDeletion::Missing);
        }
        let references = count_references(conn, org_id, item_id)?;
        if references > 0 {
            return Ok(ItemDeletion::InUse(references));
        }
        diesel::sql_query("DELETE FROM vault_items WHERE id = $1 AND org_id = $2")
            .bind::<SqlUuid, _>(item_id)
            .bind::<SqlUuid, _>(org_id)
            .execute(conn)?;
        Ok(ItemDeletion::Deleted)
    })
}

pub fn delete_vault_item_record(
    conn: &mut PgConnection,
    org_id: Uuid,
    item_id: Uuid,
) -> Result<bool, IntegrationError> {
    match delete_unreferenced_item(conn, org_id, item_id)? {
        ItemDeletion::Deleted => Ok(true),
        ItemDeletion::Missing => Ok(false),
        ItemDeletion::InUse(_) => Err(IntegrationError::Conflict),
    }
}

/// Writes the next credential version for a referenced item and records the
/// Vault-side rotation audit event.
pub fn rotate_referenced_vault_item(
    conn: &mut PgConnection,
    org_id: Uuid,
    item_id: Uuid,
    actor_user_id: Uuid,
    actor_email: Option<&str>,
    mut metadata: Value,
) -> Result<Option<i64>, IntegrationError> {
    let row: Option<VersionRow> = diesel::sql_query(
        "UPDATE vault_items SET \
           credential_version = credential_version + 1, \
           last_rotated_at = now(), \
           secret_present = TRUE, \
           updated_at = now() \
         WHERE id = $1 AND org_id = $2 \
         RETURNING credential_version",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(org_id)
    .get_result(conn)
    .optional()?;
    let Some(row) = row else {
        return Ok(None);
    };
    if let Some(object) = metadata.as_object_mut() {
        object.insert(
            "version".to_string(),
            Value::from(row.credential_version),
        );
    }
    audit_vault_event(
        conn,
        VaultAuditEvent {
            org_id,
            item_id: Some(item_id),
            actor_user_id: Some(actor_user_id),
            actor_email,
            action: "rotate",
            allowed: true,
            reason: None,
            metadata,
        },
    );
    Ok(Some(row.credential_version))
}

/// Creates or finds the `vault_items` metadata row that keeps a legacy
/// connection secret discoverable before the connection is removed.
pub fn ensure_legacy_vault_item(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    vault_path: &str,
    display_name: &str,
    provider_slug: &str,
    secret_present: bool,
) -> Result<Option<Uuid>, IntegrationError> {
    let path = vault_path.trim();
    if path.is_empty() {
        return Ok(None);
    }
    let existing: Option<IdRow> = diesel::sql_query(
        "SELECT id FROM vault_items WHERE org_id = $1 AND vault_path = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<Text, _>(path)
    .get_result(conn)
    .optional()?;
    if let Some(row) = existing {
        return Ok(Some(row.id));
    }
    let item_id = legacy_connection_item_id(scope.org_id, connection_id);
    let name = crate::credential_ref::credential_item_name(display_name, provider_slug);
    let metadata = json!({
        "source": "integration_legacy",
        "provider": provider_slug,
        "connection_id": connection_id.to_string(),
    });
    insert_vault_item_record(
        conn,
        scope.org_id,
        Some(scope.branch_id),
        scope.owner_user_id(),
        item_id,
        &name,
        path,
        &metadata,
        secret_present,
    )?;
    audit_vault_event(
        conn,
        VaultAuditEvent {
            org_id: scope.org_id,
            item_id: Some(item_id),
            actor_user_id: Some(scope.owner_user_id()),
            actor_email: None,
            action: "import",
            allowed: true,
            reason: Some("legacy_integration_connection"),
            metadata: json!({
                "connection_id": connection_id.to_string(),
                "provider": provider_slug,
            }),
        },
    );
    Ok(Some(item_id))
}

pub fn update_connection_configuration(
    conn: &mut PgConnection,
    org_id: Uuid,
    connection_id: Uuid,
    configuration: &Value,
) -> Result<bool, IntegrationError> {
    // Imported links can reuse an existing item. Its deletion follows the
    // same locking protocol as links made through the connection form.
    let item = crate::credential_ref::checked_vault_item_id(configuration)?;
    if let Some(id) = item {
        diesel::sql_query("SELECT id FROM vault_items WHERE id = $1 AND org_id = $2 FOR KEY SHARE")
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(org_id)
            .get_result::<IdRow>(conn)?;
    }
    let affected = diesel::sql_query(
        "UPDATE integration_connections SET configuration = $3, updated_at = NOW() \
         WHERE id = $1 AND org_id = $2",
    )
    .bind::<SqlUuid, _>(connection_id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<Jsonb, _>(configuration)
    .execute(conn)?;
    Ok(affected > 0)
}

pub struct VaultAuditEvent<'a> {
    pub org_id: Uuid,
    pub item_id: Option<Uuid>,
    pub actor_user_id: Option<Uuid>,
    pub actor_email: Option<&'a str>,
    pub action: &'a str,
    pub allowed: bool,
    pub reason: Option<&'a str>,
    pub metadata: Value,
}

/// Appends a `vault_item_events` audit row. Failures are logged, never
/// returned: the connection change already happened and audit is best effort.
pub fn audit_vault_event(conn: &mut PgConnection, event: VaultAuditEvent<'_>) {
    let result = diesel::sql_query(
        "INSERT INTO vault_item_events \
         (item_id, org_id, actor_user_id, actor_email, action, allowed, reason, metadata) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind::<Nullable<SqlUuid>, _>(event.item_id)
    .bind::<SqlUuid, _>(event.org_id)
    .bind::<Nullable<SqlUuid>, _>(event.actor_user_id)
    .bind::<Nullable<Text>, _>(event.actor_email.map(str::to_string))
    .bind::<Text, _>(event.action)
    .bind::<Bool, _>(event.allowed)
    .bind::<Nullable<Text>, _>(event.reason.map(str::to_string))
    .bind::<Jsonb, _>(event.metadata)
    .execute(conn);
    if let Err(error) = result {
        log::warn!(
            "integration credential: could not write Vault audit row {}: {error}",
            event.action
        );
    }
}

#[cfg(test)]
#[path = "credential_deletion_tests.rs"]
mod deletion_tests;
