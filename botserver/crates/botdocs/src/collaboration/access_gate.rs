//! #3012 — a collab frame may only change the document if the sender's grant
//! allows editing.
//!
//! The Docs WebSocket is authenticated (a verified identity reaches the
//! handler), but it is not authorized per message: a commenter's `edit` delta
//! was re-broadcast to the owner's editor, which applied it and persisted it on
//! the owner's next autosave. The write then happened under the owner's token,
//! so the commenter's own 403 never mattered.
//!
//! This gate resolves the sender's role from the same `resource_permissions`
//! store the REST handlers use and drops an edit frame that is not allowed.
//! Fail-closed: an unavailable store denies an edit from a caller whose explicit
//! grant is below editor; a document with no grants at all keeps its legacy
//! owner-only behaviour (the caller is the owner of the namespace).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text};

/// Whether `user_id` may apply an edit delta to `doc_id`.
///
/// A caller with any persisted grant needs at least `editor`; a viewer or a
/// commenter is refused. When the document has no grants at all the caller is
/// its owner (the pre-sharing behaviour), so editing stays allowed.
pub(crate) fn may_apply_edit(doc_id: &str, user_id: &str) -> bool {
    let pool = match botcore::shared::utils::pool() {
        Ok(pool) => pool,
        Err(_) => {
            log::warn!("docs collab: permission store unavailable; dropping the edit");
            return false;
        }
    };
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(_) => {
            log::warn!("docs collab: permission connection unavailable; dropping the edit");
            return false;
        }
    };

    #[derive(QueryableByName)]
    struct Grants {
        #[diesel(sql_type = BigInt)]
        total: i64,
    }
    let total = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS total FROM resource_permissions \
         WHERE resource_type = 'docs' AND resource_id = $1",
    )
    .bind::<Text, _>(doc_id)
    .get_result::<Grants>(&mut conn)
    .map(|row| row.total);
    match total {
        Ok(0) => return true,
        Ok(_) => {}
        Err(e) => {
            log::warn!("docs collab: grant lookup failed ({e}); dropping the edit");
            return false;
        }
    }

    #[derive(QueryableByName)]
    struct RoleRow {
        #[diesel(sql_type = Text)]
        role: String,
    }
    let listed = diesel::sql_query(
        "SELECT p.role FROM resource_permissions p \
         WHERE p.resource_type = 'docs' AND p.resource_id = $1 \
           AND lower(btrim(p.grantee_type)) = 'user' \
           AND (lower(btrim(p.grantee_id)) = lower(btrim($2)) \
                OR lower(btrim(p.grantee_id)) IN ( \
                    SELECT lower(btrim(u.email)) FROM users u \
                    WHERE u.id::text = $2 AND COALESCE(u.is_active, true) = true \
                    UNION \
                    SELECT lower(btrim(uea.email)) FROM user_email_accounts uea \
                    WHERE uea.user_id::text = $2 AND COALESCE(uea.is_active, true) = true \
                )) \
         ORDER BY CASE lower(btrim(p.role)) WHEN 'owner' THEN 0 WHEN 'editor' THEN 1 \
           WHEN 'commenter' THEN 2 ELSE 3 END \
         LIMIT 1",
    )
    .bind::<Text, _>(doc_id)
    .bind::<Text, _>(user_id)
    .get_result::<RoleRow>(&mut conn);
    match listed {
        Ok(row) => role_permits_edit(&row.role),
        Err(diesel::result::Error::NotFound) => false,
        Err(e) => {
            log::warn!("docs collab: role lookup failed ({e}); dropping the edit");
            false
        }
    }
}

fn role_permits_edit(role: &str) -> bool {
    matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "owner" | "editor" | "write" | "edit"
    )
}

#[cfg(test)]
mod tests {
    use super::role_permits_edit;

    #[test]
    fn editor_and_owner_roles_permit_edits() {
        for role in ["owner", "OWNER", "editor", "Editor", "write", "edit"] {
            assert!(role_permits_edit(role), "{role}");
        }
    }

    #[test]
    fn viewer_commenter_and_unknown_roles_are_rejected() {
        for role in ["viewer", "commenter", "", "reader", "admin"] {
            assert!(!role_permits_edit(role), "{role}");
        }
    }
}
