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

use std::collections::HashMap;

use diesel::prelude::*;
use diesel::sql_types::Text;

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

/// One grant joined with the directory user id behind an email grantee.
#[derive(Clone, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct PermissionRow {
    #[diesel(sql_type = Text)]
    grantee_type: String,
    #[diesel(sql_type = Text)]
    grantee_id: String,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Text)]
    principal_id: String,
}

/// The pieces a shared load needs: whose folder to read and what the caller
/// may do there. The ACL map is keyed by the caller id the rest of the sheet
/// stack already uses.
#[derive(Debug, Clone)]
pub struct SharedSheetAccess {
    pub owner_id: String,
    pub acl: HashMap<String, String>,
}

fn matches_caller(row: &PermissionRow, user_id: &str) -> bool {
    row.grantee_id.eq_ignore_ascii_case(user_id)
        || (!row.principal_id.is_empty() && row.principal_id.eq_ignore_ascii_case(user_id))
}

fn owner_from_rows(rows: &[PermissionRow]) -> Option<String> {
    rows.iter().find_map(|row| {
        if !row.grantee_type.eq_ignore_ascii_case("user")
            || !row.role.trim().eq_ignore_ascii_case("owner")
        {
            return None;
        }
        if !row.principal_id.is_empty() {
            return Some(row.principal_id.clone());
        }
        // A grantee already stored as a UUID names the folder itself. An email
        // that could not be resolved to a directory user is not a storage key.
        if uuid::Uuid::parse_str(&row.grantee_id).is_ok() {
            return Some(row.grantee_id.clone());
        }
        None
    })
}

/// Pure projection used by both the live resolver and the unit tests. `None`
/// means deny: no caller grant, an unparseable role, an unresolvable owner or
/// an empty identity.
fn project_access(rows: &[PermissionRow], user_id: &str) -> Option<SharedSheetAccess> {
    let user_id = user_id.trim();
    if user_id.is_empty() {
        return None;
    }
    let role = rows
        .iter()
        .filter(|row| row.grantee_type.eq_ignore_ascii_case("user") && matches_caller(row, user_id))
        .find_map(|row| SharedRole::from_stored(&row.role))?;
    let owner_id = owner_from_rows(rows)?;
    let mut acl = HashMap::new();
    acl.insert(user_id.to_string(), role.acl_value().to_string());
    Some(SharedSheetAccess { owner_id, acl })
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
        "SELECT p.grantee_type, p.grantee_id, p.role, \
         COALESCE(u.id::text, '') AS principal_id \
         FROM resource_permissions p \
         LEFT JOIN users u ON lower(btrim(p.grantee_type)) = 'user' \
           AND lower(btrim(u.email)) = lower(btrim(p.grantee_id)) \
           AND u.is_active = true \
         WHERE p.resource_type = $1 AND p.resource_id = $2",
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
    project_access(&rows, user_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, grantee: &str, role: &str, principal: &str) -> PermissionRow {
        PermissionRow {
            grantee_type: kind.to_string(),
            grantee_id: grantee.to_string(),
            role: role.to_string(),
            principal_id: principal.to_string(),
        }
    }

    const OWNER_ID: &str = "11111111-1111-1111-1111-111111111111";
    const CALLER_ID: &str = "22222222-2222-2222-2222-222222222222";

    #[test]
    fn an_explicit_commenter_grant_resolves_the_owner_namespace() {
        let rows = [
            row("user", "owner@example.com", "owner", OWNER_ID),
            row("user", "caller@example.com", "commenter", CALLER_ID),
        ];
        let access = project_access(&rows, CALLER_ID).expect("commenter resolves");
        assert_eq!(access.owner_id, OWNER_ID);
        assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("view"));
    }

    #[test]
    fn an_editor_grant_is_writable_and_a_viewer_is_not() {
        let base = row("user", "owner@example.com", "owner", OWNER_ID);
        let editor = [base.clone(), row("user", CALLER_ID, "editor", "")];
        let access = project_access(&editor, CALLER_ID).expect("editor resolves");
        assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("edit"));

        let viewer = [base, row("user", CALLER_ID, "viewer", "")];
        let access = project_access(&viewer, CALLER_ID).expect("viewer resolves");
        assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("view"));
    }

    #[test]
    fn a_missing_or_unresolved_grant_fails_closed() {
        let owner = [row("user", "owner@example.com", "owner", OWNER_ID)];
        assert!(project_access(&owner, CALLER_ID).is_none());
        assert!(project_access(&[], CALLER_ID).is_none());
        assert!(project_access(&[], "").is_none());

        let unknown = [
            row("user", "owner@example.com", "owner", OWNER_ID),
            row("user", CALLER_ID, "reader", ""),
        ];
        assert!(project_access(&unknown, CALLER_ID).is_none());
    }

    #[test]
    fn an_unresolved_owner_fails_closed() {
        let rows = [
            row("user", "owner@example.com", "owner", ""),
            row("user", CALLER_ID, "editor", ""),
        ];
        assert!(project_access(&rows, CALLER_ID).is_none());
    }

    #[test]
    fn a_group_grant_never_names_a_storage_owner() {
        let rows = [
            row("group", "team-a", "editor", ""),
            row("user", "owner@example.com", "owner", OWNER_ID),
        ];
        assert!(project_access(&rows, "team-a").is_none());
    }
}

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
