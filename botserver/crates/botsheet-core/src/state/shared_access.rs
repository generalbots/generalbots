//! #3053 — shared-sheet ACL resolution from the collab permission store.
//!
//! A sheet lives in its owner's Drive namespace (`users/{owner}/sheets/{id}`).
//! When another user opens it, the workbook must be read from that namespace,
//! but only when a `resource_permissions` grant explicitly allows it. This
//! module is the sheet-side counterpart of the Docs `shared_owner_namespace`
//! resolver: it fails closed when the store is unavailable, the role is
//! unknown, no user grant matches the caller, or the owner cannot be resolved.
//!
//! Domain/group grants are deliberately not projected here: the sheet storage
//! key must name one concrete owner, and inventing one from a group id would
//! widen access. The collab REST API already refuses callers with no explicit
//! grant, and this module keeps that rule for the Drive load path.

use super::SheetState;
use std::collections::HashMap;

use diesel::prelude::*;
use diesel::sql_types::Text;

#[path = "shared_access_owner.rs"]
mod shared_access_owner;
use shared_access_owner::{
    caller_aliases, owner_namespace_candidates, project_shared_targets,
    resolve_shared_owner_namespace, PermissionRow, SharedTargetRow,
};

/// Resource type used by `/api/collab/permissions` for Sheet objects.
const SHEET_RESOURCE: &str = "sheet";

/// Effective permission projected onto the loaded workbook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SharedRole {
    Viewer,
    Commenter,
    Editor,
    Owner,
}

impl SharedRole {
    /// Maps a persisted collab role (and the legacy workbook spellings) to a
    /// policy role. Anything else denies — never guess a role from text.
    fn from_stored(role: &str) -> Option<Self> {
        match role.trim().to_ascii_lowercase().as_str() {
            "view" | "viewer" => Some(Self::Viewer),
            "comment" | "commenter" => Some(Self::Commenter),
            "edit" | "write" | "editor" => Some(Self::Editor),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }

    /// Value written into the workbook ACL so the existing read/write gates
    /// (`can_read_sheet`, `can_write_sheet`, `acl_allows_edit`) stay unchanged.
    fn acl_value(self) -> &'static str {
        match self {
            Self::Viewer | Self::Commenter => "view",
            Self::Editor | Self::Owner => "edit",
        }
    }
}

/// The pieces a shared load needs: whose folder to read and what the caller
/// may do there. `owner_candidates` preserves every id/email alias so a
/// legacy `users.id` and the canonical directory id can both be probed.
#[derive(Debug, Clone)]
pub struct SharedSheetAccess {
    pub owner_id: String,
    pub owner_candidates: Vec<String>,
    pub acl: HashMap<String, String>,
}

/// One workbook another user shared with the caller, as the list needs it.
/// The role is already projected onto the workbook ACL vocabulary (`view` or
/// `edit`), so listing and loading agree on what the caller may do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedSheetTarget {
    pub owner_id: String,
    pub owner_candidates: Vec<String>,
    pub sheet_id: String,
    pub role: String,
}

fn matches_caller(row: &PermissionRow, aliases: &[String]) -> bool {
    let grantee = row.grantee_id.trim();
    !grantee.is_empty()
        && aliases
            .iter()
            .any(|alias| alias.eq_ignore_ascii_case(grantee))
}

fn owner_grantee_from_rows(rows: &[PermissionRow]) -> Option<String> {
    rows.iter().find_map(|row| {
        if !row.grantee_type.trim().eq_ignore_ascii_case("user")
            || !row.role.trim().eq_ignore_ascii_case("owner")
        {
            return None;
        }
        let grantee = row.grantee_id.trim();
        if grantee.is_empty() {
            None
        } else {
            Some(grantee.to_string())
        }
    })
}

/// Pure projection used by both the live resolver and the unit tests. `None`
/// means deny: no caller grant, an unparseable role or an unresolvable owner.
fn project_access(rows: &[PermissionRow], caller_aliases: &[String]) -> Option<SharedSheetAccess> {
    let caller = caller_aliases
        .iter()
        .map(|value| value.trim())
        .find(|value| !value.is_empty())?;
    let role = rows
        .iter()
        .filter(|row| {
            row.grantee_type.trim().eq_ignore_ascii_case("user")
                && matches_caller(row, caller_aliases)
        })
        .find_map(|row| SharedRole::from_stored(&row.role))?;
    let owner_id = owner_grantee_from_rows(rows)?;
    let mut acl = HashMap::new();
    acl.insert(caller.to_string(), role.acl_value().to_string());
    Some(SharedSheetAccess {
        owner_id: owner_id.clone(),
        owner_candidates: vec![owner_id],
        acl,
    })
}

/// Resolves a shared workbook from the process-wide permission store.
///
/// Only called after the caller's own namespace missed, so an owner opening
/// their own file never pays for a database round-trip. Every failure is
/// logged server-side and becomes `None`, which the loader maps to the
/// historical `Sheet not found` answer.
pub fn resolve_shared_sheet_access(sheet_id: &str, user_id: &str) -> Option<SharedSheetAccess> {
    let pool = match botcore::shared::utils::pool() {
        Ok(pool) => pool,
        Err(_) => {
            log::warn!("sheet shared load: permission store unavailable; denying");
            return None;
        }
    };
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(_) => {
            log::warn!("sheet shared load: permission connection unavailable; denying");
            return None;
        }
    };
    let rows = diesel::sql_query(
        "SELECT grantee_type, grantee_id, role \
         FROM resource_permissions \
         WHERE resource_type = $1 AND resource_id = $2",
    )
    .bind::<Text, _>(SHEET_RESOURCE)
    .bind::<Text, _>(sheet_id)
    .load::<PermissionRow>(&mut conn);
    let rows = match rows {
        Ok(rows) => rows,
        Err(_) => {
            log::warn!("sheet shared load: permission lookup failed; denying");
            return None;
        }
    };
    let aliases = caller_aliases(&mut conn, user_id);
    let mut access = project_access(&rows, &aliases)?;
    let candidates = owner_namespace_candidates(&mut conn, &access.owner_id);
    if candidates.is_empty() {
        log::warn!("sheet shared load: owner namespace unresolved; denying");
        return None;
    }
    access.owner_id = candidates[0].clone();
    access.owner_candidates = candidates;
    Some(access)
}

/// Every workbook explicitly shared with `user_id`, paired with the storage
/// namespace that holds it. The caller is matched by user id, display name and
/// resolved e-mail, because the collab dialog stores the address it was given.
///
/// Any store failure yields an empty list: the caller still sees their own
/// workbooks, and an unavailable ACL lookup can never widen the library.
pub fn shared_sheet_targets(user_id: &str, user_name: &str) -> Vec<SharedSheetTarget> {
    let pool = match botcore::shared::utils::pool() {
        Ok(pool) => pool,
        Err(_) => {
            log::warn!("sheet shared list: permission store unavailable");
            return Vec::new();
        }
    };
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(_) => {
            log::warn!("sheet shared list: permission connection unavailable");
            return Vec::new();
        }
    };
    let rows = diesel::sql_query(
        "SELECT m.resource_id AS sheet_id, m.role AS role, \
         o.grantee_id AS owner_grantee, \
         COALESCE(ou.id::text, '') AS owner_principal, \
         COALESCE((SELECT uea.user_id::text FROM user_email_accounts uea \
                   WHERE lower(btrim(uea.email)) = lower(btrim(o.grantee_id)) \
                     AND COALESCE(uea.is_active, true) = true \
                   LIMIT 1), '') AS owner_account \
         FROM resource_permissions m \
         JOIN resource_permissions o \
           ON o.resource_type = m.resource_type \
          AND o.resource_id = m.resource_id \
          AND lower(btrim(o.grantee_type)) = 'user' \
          AND lower(btrim(o.role)) = 'owner' \
         LEFT JOIN users ou \
           ON lower(btrim(ou.email)) = lower(btrim(o.grantee_id)) \
          AND COALESCE(ou.is_active, true) = true \
         WHERE m.resource_type = $1 \
           AND lower(btrim(m.grantee_type)) = 'user' \
           AND lower(btrim(m.role)) IN \
               ('view', 'viewer', 'comment', 'commenter', 'edit', 'editor', 'write') \
           AND (lower(btrim(m.grantee_id)) = lower(btrim($2)) \
                OR lower(btrim(m.grantee_id)) = lower(btrim($3)) \
                OR (lower(btrim($4)) <> '' \
                    AND lower(btrim(m.grantee_id)) = lower(btrim($4)))) \
         ORDER BY m.resource_id LIMIT 200",
    )
    .bind::<Text, _>(SHEET_RESOURCE)
    .bind::<Text, _>(user_id)
    .bind::<Text, _>(user_name)
    .bind::<Text, _>(caller_email(&mut conn, user_id).unwrap_or_default())
    .load::<SharedTargetRow>(&mut conn);
    let rows = match rows {
        Ok(rows) => rows,
        Err(_) => {
            log::warn!("sheet shared list: permission lookup failed");
            return Vec::new();
        }
    };
    project_shared_targets(&rows, user_id)
}

/// Directory e-mail behind a platform user id, so a grant stored by address is
/// still found when the sheet identity is the UUID.
fn caller_email(
    conn: &mut diesel::PgConnection,
    user_id: &str,
) -> Option<String> {
    #[derive(QueryableByName)]
    struct EmailRow {
        #[diesel(sql_type = Text)]
        email: String,
    }
    diesel::sql_query(
        "SELECT email FROM ( \
            SELECT COALESCE(email, '') AS email FROM users \
            WHERE id::text = $1 AND COALESCE(is_active, true) = true \
            UNION ALL \
            SELECT COALESCE(email, '') AS email FROM user_email_accounts \
            WHERE user_id::text = $1 AND COALESCE(is_active, true) = true \
            UNION ALL \
            SELECT COALESCE(u.email, '') AS email FROM users u \
            WHERE lower(btrim(u.email)) IN ( \
                SELECT lower(btrim(uea.email)) FROM user_email_accounts uea \
                WHERE uea.user_id::text = $1) \
              AND COALESCE(u.is_active, true) = true \
         ) emails WHERE btrim(email) <> '' LIMIT 1",
    )
    .bind::<Text, _>(user_id)
    .load::<EmailRow>(conn)
    .ok()
    .and_then(|mut rows| rows.pop())
    .map(|row| row.email)
    .filter(|email| !email.trim().is_empty())
}

#[cfg(test)]
#[path = "shared_access_tests.rs"]
mod tests;

/// Async wrapper for [`resolve_shared_sheet_access`].
///
/// The resolver opens a Diesel connection synchronously, so an async caller must
/// hand it to the blocking pool: blocking a worker thread on a saturated pool
/// stalls every other request on that worker (#3052).
pub async fn resolve_shared_sheet_access_async(
    sheet_id: &str,
    user_id: &str,
) -> Option<SharedSheetAccess> {
    let sheet_id = sheet_id.to_string();
    let user_id = user_id.to_string();
    match tokio::task::spawn_blocking(move || resolve_shared_sheet_access(&sheet_id, &user_id))
        .await
    {
        Ok(access) => access,
        Err(e) => {
            log::warn!("sheet shared load: resolver task failed: {e}");
            None
        }
    }
}

/// Resolves the shared grant and then selects the candidate storage namespace
/// that actually holds the workbook. This keeps the sheet owner's canonical
/// directory id instead of a legacy `users.id` alias (#3060).
pub async fn resolve_shared_sheet_access_for_state(
    state: &SheetState,
    sheet_id: &str,
    user_id: &str,
) -> Option<SharedSheetAccess> {
    let access = resolve_shared_sheet_access_async(sheet_id, user_id).await?;
    Some(resolve_shared_owner_namespace(state.drive.as_deref(), sheet_id, access).await)
}

/// Updates a cached session's caller ACL from a fresh grant check without
/// replacing the workbook's real `owner_id`. Mutating that field on every
/// cache hit made the owner's next load look like a foreign share (#3060).
pub(crate) fn apply_shared_access_to_cached(
    sheet: &mut crate::types::Spreadsheet,
    user_id: &str,
    access: &SharedSheetAccess,
) {
    sheet.acl.remove(user_id);
    for (key, role) in &access.acl {
        sheet.acl.insert(key.clone(), role.clone());
    }
}

/// Persist a share grant in the collab permission store, the one the shared
/// loader reads (#3051). Owner and grantee are written in one transaction so a
/// grant never exists without an owner row.
pub fn persist_share_grant(sheet_id: &str, owner_id: &str, grantee_id: &str, role: &str) {
    let pool = match botcore::shared::utils::pool() {
        Ok(pool) => pool,
        Err(e) => {
            log::warn!("sheet share: permission store unavailable: {e:?}");
            return;
        }
    };
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("sheet share: permission connection unavailable: {e}");
            return;
        }
    };
    let upsert = "INSERT INTO resource_permissions \
         (resource_type, resource_id, grantee_type, grantee_id, role) \
         VALUES ('sheet', $1, 'user', $2, $3) \
         ON CONFLICT (resource_type, resource_id, grantee_type, grantee_id) \
         DO UPDATE SET role = EXCLUDED.role, updated_at = NOW()";
    // #3371 — grants key people by address; store one canonical spelling so
    // the case-insensitive lookups (`resolve_shared_sheet_access`) always find
    // the row regardless of how the dialog typed it.
    let owner_key = owner_id.trim().to_ascii_lowercase();
    let grantee_key = grantee_id.trim().to_ascii_lowercase();
    let canonical_role = role.trim().to_ascii_lowercase();
    if let Err(e) = diesel::sql_query(upsert)
        .bind::<Text, _>(sheet_id)
        .bind::<Text, _>(&owner_key)
        .bind::<Text, _>("owner")
        .execute(&mut conn)
    {
        log::warn!("sheet share: owner grant persist failed: {e}");
        return;
    }
    if let Err(e) = diesel::sql_query(upsert)
        .bind::<Text, _>(sheet_id)
        .bind::<Text, _>(&grantee_key)
        .bind::<Text, _>(&canonical_role)
        .execute(&mut conn)
    {
        log::warn!("sheet share: grantee grant persist failed: {e}");
    }
}
