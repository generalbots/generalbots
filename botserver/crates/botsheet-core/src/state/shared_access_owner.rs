//! Shared-sheet owner namespace and caller alias resolution (#3051/#3060).
//!
//! `resource_permissions` stores people by verified email or id while a sheet
//! lives under the canonical directory user id. The local `users` table can
//! keep a legacy id that differs from the `user_email_accounts` mapping, so
//! both tables contribute candidates and the Drive namespace holding the
//! workbook wins.

use super::{SharedRole, SharedSheetAccess, SharedSheetTarget};
use crate::state::{drive_error_is_not_found, get_user_sheets_path, DriveOps};
use diesel::prelude::*;
use diesel::sql_types::Text;
use std::collections::HashSet;

#[derive(Clone, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub(super) struct PermissionRow {
    #[diesel(sql_type = Text)]
    pub(super) grantee_type: String,
    #[diesel(sql_type = Text)]
    pub(super) grantee_id: String,
    #[diesel(sql_type = Text)]
    pub(super) role: String,
}

#[derive(Clone, QueryableByName)]
struct IdentityRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    email: String,
}

#[derive(Clone, QueryableByName)]
struct IdRow {
    #[diesel(sql_type = Text)]
    id: String,
}

fn push_unique(values: &mut Vec<String>, value: &str) {
    let value = value.trim();
    if !value.is_empty() && !values.iter().any(|seen| seen.eq_ignore_ascii_case(value)) {
        values.push(value.to_string());
    }
}

pub(super) fn namespace_id(value: &str) -> Option<String> {
    uuid::Uuid::parse_str(value.trim())
        .ok()
        .map(|id| id.to_string())
}

fn merge_owner_candidates(user_ids: &[String], account_ids: &[String]) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    for id in user_ids.iter().chain(account_ids.iter()) {
        push_unique(&mut candidates, id);
    }
    candidates
}

/// Candidate storage namespaces for an owner grant. A UUID grant is already a
/// namespace; an email grant maps through both the legacy `users` row and the
/// canonical `user_email_accounts` mapping.
pub(super) fn owner_namespace_candidates(
    conn: &mut PgConnection,
    grantee_id: &str,
) -> Vec<String> {
    let grantee = grantee_id.trim();
    if grantee.is_empty() {
        return Vec::new();
    }
    if let Ok(id) = uuid::Uuid::parse_str(grantee) {
        return vec![id.to_string()];
    }
    let mut user_ids = Vec::new();
    let users = diesel::sql_query(
        "SELECT id::text AS id FROM users \
         WHERE lower(btrim(email)) = lower(btrim($1)) \
           AND COALESCE(is_active, true) = true",
    )
    .bind::<Text, _>(grantee)
    .load::<IdRow>(conn);
    if let Ok(rows) = users {
        user_ids.extend(rows.into_iter().map(|row| row.id));
    }
    let mut account_ids = Vec::new();
    let accounts = diesel::sql_query(
        "SELECT user_id::text AS id FROM user_email_accounts \
         WHERE lower(btrim(email)) = lower(btrim($1)) \
           AND COALESCE(is_active, true) = true",
    )
    .bind::<Text, _>(grantee)
    .load::<IdRow>(conn);
    if let Ok(rows) = accounts {
        account_ids.extend(rows.into_iter().map(|row| row.id));
    }
    merge_owner_candidates(&user_ids, &account_ids)
}

/// All id/email aliases that name the caller, bridging the canonical directory
/// id, the legacy local id and email-keyed grants in both directions.
pub(super) fn caller_aliases(conn: &mut PgConnection, user_id: &str) -> Vec<String> {
    let mut aliases = Vec::new();
    push_unique(&mut aliases, user_id);
    let rows = diesel::sql_query(
        "SELECT u.id::text AS id, COALESCE(u.email, '') AS email \
         FROM users u \
         WHERE (u.id::text = $1 \
                OR lower(btrim(u.email)) IN ( \
                    SELECT lower(btrim(uea.email)) FROM user_email_accounts uea \
                    WHERE uea.user_id::text = $1)) \
           AND COALESCE(u.is_active, true) = true \
         UNION \
         SELECT uea.user_id::text AS id, COALESCE(uea.email, '') AS email \
         FROM user_email_accounts uea \
         WHERE (uea.user_id::text = $1 \
                OR lower(btrim(uea.email)) IN ( \
                    SELECT lower(btrim(u.email)) FROM users u \
                    WHERE u.id::text = $1 \
                      AND COALESCE(u.is_active, true) = true)) \
           AND COALESCE(uea.is_active, true) = true",
    )
    .bind::<Text, _>(user_id.trim())
    .load::<IdentityRow>(conn);
    if let Ok(rows) = rows {
        for row in rows {
            push_unique(&mut aliases, &row.id);
            push_unique(&mut aliases, &row.email);
        }
    }
    aliases
}

/// One caller grant joined with the owner grant of the same resource, so the
/// library can name the storage namespace to read the sidecar from.
#[derive(Clone, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub(super) struct SharedTargetRow {
    #[diesel(sql_type = Text)]
    pub(super) sheet_id: String,
    #[diesel(sql_type = Text)]
    pub(super) role: String,
    #[diesel(sql_type = Text)]
    pub(super) owner_grantee: String,
    #[diesel(sql_type = Text)]
    pub(super) owner_principal: String,
    #[diesel(sql_type = Text)]
    pub(super) owner_account: String,
}

fn target_owner_candidates(row: &SharedTargetRow) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    for raw in [
        row.owner_principal.as_str(),
        row.owner_account.as_str(),
        row.owner_grantee.as_str(),
    ] {
        if let Some(id) = namespace_id(raw) {
            if !candidates.iter().any(|seen| seen.eq_ignore_ascii_case(&id)) {
                candidates.push(id);
            }
        }
    }
    candidates
}

/// Pure projection for the shared library: readable roles only, one entry per
/// workbook, never a workbook the caller owns (that one is already in the
/// own-namespace list).
pub(super) fn project_shared_targets(
    rows: &[SharedTargetRow],
    caller_id: &str,
) -> Vec<SharedSheetTarget> {
    let caller = caller_id.trim();
    if caller.is_empty() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut targets = Vec::new();
    for row in rows {
        let sheet_id = row.sheet_id.trim();
        if sheet_id.is_empty()
            || sheet_id == "current"
            || sheet_id.contains('/')
            || sheet_id.contains("..")
        {
            continue;
        }
        let Some(role) = SharedRole::from_stored(&row.role) else {
            continue;
        };
        if role == SharedRole::Owner {
            continue;
        }
        let candidates = target_owner_candidates(row);
        let Some(owner_id) = candidates.first().cloned() else {
            continue;
        };
        if candidates
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(caller))
            || !seen.insert(sheet_id.to_string())
        {
            continue;
        }
        targets.push(SharedSheetTarget {
            owner_id,
            owner_candidates: candidates,
            sheet_id: sheet_id.to_string(),
            role: role.acl_value().to_string(),
        });
    }
    targets
}

/// Picks the candidate namespace whose Drive workbook actually exists. Without
/// a Drive or any hit the first candidate is preserved so the normal load path
/// still reports the same not-found/storage outcome.
pub(super) async fn resolve_shared_owner_namespace(
    drive: Option<&dyn DriveOps>,
    sheet_id: &str,
    mut access: SharedSheetAccess,
) -> SharedSheetAccess {
    let Some(drive) = drive else {
        return access;
    };
    let candidates = access.owner_candidates.clone();
    for candidate in candidates {
        let key = format!("{}/{sheet_id}.json", get_user_sheets_path(&candidate));
        match drive.get_object_versioned("gbo", &key).await {
            Ok(_) => {
                access.owner_id = candidate;
                return access;
            }
            Err(error) if drive_error_is_not_found(&error) => {}
            Err(error) => {
                log::warn!("sheet shared namespace probe failed for {sheet_id}: {error}");
            }
        }
    }
    access
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct ProbeDrive(Mutex<HashMap<String, Vec<u8>>>);

    #[async_trait]
    impl DriveOps for ProbeDrive {
        async fn put_object(
            &self,
            _bucket: &str,
            key: &str,
            body: Vec<u8>,
            _content_type: &str,
        ) -> Result<(), String> {
            self.0
                .lock()
                .map_err(|e| e.to_string())?
                .insert(key.to_string(), body);
            Ok(())
        }

        async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
            self.0
                .lock()
                .map_err(|e| e.to_string())?
                .get(key)
                .cloned()
                .ok_or_else(|| "404 no such object".to_string())
        }

        async fn list_objects(&self, _bucket: &str, _prefix: &str) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }

        async fn delete_object(&self, _bucket: &str, _key: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn legacy_and_canonical_ids_stay_ordered_without_duplicates() {
        let users = vec!["6b8fb250-cd9b-57c2-8d30-cb7939ba04a5".to_string()];
        let accounts = vec![
            "6B8FB250-CD9B-57C2-8D30-CB7939BA04A5".to_string(),
            "50f36b7a-a15f-5c1a-a34e-85258af4d548".to_string(),
            "  ".to_string(),
        ];
        assert_eq!(
            merge_owner_candidates(&users, &accounts),
            vec![
                "6b8fb250-cd9b-57c2-8d30-cb7939ba04a5".to_string(),
                "50f36b7a-a15f-5c1a-a34e-85258af4d548".to_string(),
            ]
        );
    }

    #[test]
    fn namespace_ids_accept_only_uuids() {
        assert_eq!(
            namespace_id("50F36B7A-A15F-5C1A-A34E-85258AF4D548").as_deref(),
            Some("50f36b7a-a15f-5c1a-a34e-85258af4d548")
        );
        assert!(namespace_id("owner@example.com").is_none());
    }

    #[tokio::test]
    async fn probe_selects_the_canonical_namespace_holding_the_sheet() {
        let drive = ProbeDrive::default();
        drive
            .put_object(
                "gbo",
                "users/canonical-owner/sheets/s-3060.json",
                b"{}".to_vec(),
                "application/json",
            )
            .await
            .expect("seed canonical sheet");
        let access = SharedSheetAccess {
            owner_id: "legacy-owner".to_string(),
            owner_candidates: vec![
                "legacy-owner".to_string(),
                "canonical-owner".to_string(),
            ],
            acl: HashMap::new(),
        };
        let resolved =
            resolve_shared_owner_namespace(Some(&drive), "s-3060", access).await;
        assert_eq!(resolved.owner_id, "canonical-owner");
        assert_eq!(resolved.owner_candidates.len(), 2);
    }
}
