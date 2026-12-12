//! Vault authorization (#3321).
//!
//! Every predicate is evaluated within the caller's organization. An admin is
//! an admin of their own tenant only: `load_item` filters by `org_id` before
//! any role check, so a cross-organization id is indistinguishable from a
//! missing one.

use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

use botsecurity::auth::AuthenticatedUser;

use super::models::{db_error, ApiError, VaultItem};

#[derive(Debug, Clone, Copy)]
pub struct Access {
    pub can_view: bool,
    pub can_reveal: bool,
    pub can_manage: bool,
}

#[derive(Debug, QueryableByName)]
struct ShareRoleRow {
    #[diesel(sql_type = Nullable<Text>)]
    role: Option<String>,
}

pub fn share_role(
    conn: &mut PgConnection,
    item_id: Uuid,
    user_id: Uuid,
) -> Result<Option<String>, diesel::result::Error> {
    let rows: Vec<ShareRoleRow> = diesel::sql_query(
        "SELECT role FROM vault_item_shares WHERE item_id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(user_id)
    .load(conn)?;
    Ok(rows.into_iter().next().and_then(|row| row.role))
}

pub fn evaluate(item: &VaultItem, user: &AuthenticatedUser, share: Option<&str>) -> Access {
    let owner = item.owner_user_id == user.user_id;
    let admin = user.is_admin();
    let shared_viewer = share.is_some();
    let shared_revealer = share == Some("revealer");
    Access {
        can_view: owner || shared_viewer || admin,
        can_reveal: owner || shared_revealer || admin,
        can_manage: owner || admin,
    }
}

pub fn access_for(
    conn: &mut PgConnection,
    item: &VaultItem,
    user: &AuthenticatedUser,
) -> Result<Access, ApiError> {
    let role = share_role(conn, item.id, user.user_id).map_err(db_error)?;
    Ok(evaluate(item, user, role.as_deref()))
}

pub fn load_item(
    conn: &mut PgConnection,
    org_id: Uuid,
    item_id: Uuid,
) -> Result<Option<VaultItem>, ApiError> {
    let sql = "SELECT v.id, v.org_id, v.branch_id, v.owner_user_id, \
                COALESCE(u.username, '') AS owner_username, v.name, v.category, \
                v.environment, v.username, v.url, v.notes, v.status, v.expires_at, \
                v.last_rotated_at, v.credential_version, v.tags, v.metadata, \
                v.vault_path, v.secret_present, v.created_at, v.updated_at \
         FROM vault_items v LEFT JOIN users u ON u.id = v.owner_user_id \
         WHERE v.id = $1 AND v.org_id = $2 LIMIT 1";
    let rows: Vec<VaultItem> = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(item_id)
        .bind::<SqlUuid, _>(org_id)
        .load(conn)
        .map_err(db_error)?;
    Ok(rows.into_iter().next())
}
