//! Shared-deck ACL identity and owner namespace resolution (#3055).
//!
//! `resource_permissions` stores people by their verified email (or id), while
//! a deck lives under the canonical directory user id. The local `users` table
//! can keep a legacy id that differs from the directory `user_email_accounts`
//! mapping, so both tables must contribute owner namespace candidates and
//! caller identity aliases. This mirrors the Docs #3012 resolver.

use crate::auth::SlidesUser;
use crate::storage::{get_user_presentations_path, is_not_found_error, DriveOps};
use diesel::prelude::*;
use diesel::sql_types::Text as SqlText;

#[derive(QueryableByName)]
struct IdentityRow {
    #[diesel(sql_type = SqlText)]
    id: String,
    #[diesel(sql_type = SqlText)]
    email: String,
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlText)]
    id: String,
}

/// Ids and emails that name the same caller. Grants may be stored under any
/// email spelling, id, or legacy id linked through the directory tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct CallerIdentities {
    values: Vec<String>,
}

impl CallerIdentities {
    pub(super) fn new(user: &SlidesUser) -> Self {
        let mut identities = Self::default();
        identities.push(&user.id);
        identities.push(&user.name);
        identities
    }

    fn push(&mut self, value: &str) {
        let value = value.trim();
        if !value.is_empty()
            && !self.values.iter().any(|seen| seen.eq_ignore_ascii_case(value))
        {
            self.values.push(value.to_string());
        }
    }

    pub(super) fn matches(&self, grant: &str) -> bool {
        let grant = grant.trim();
        !grant.is_empty()
            && self
                .values
                .iter()
                .any(|value| value.eq_ignore_ascii_case(grant))
    }
}

/// Loads every id/email alias for `user` from `users` and
/// `user_email_accounts`. The subqueries bridge a canonical id to its legacy
/// mailbox row and vice versa, so grant matching does not depend on which id
/// shape the session or the recipient row happens to carry.
pub(super) fn caller_identities(
    conn: &mut PgConnection,
    user: &SlidesUser,
) -> CallerIdentities {
    let mut identities = CallerIdentities::new(user);
    let rows = diesel::sql_query(
        "SELECT u.id::text AS id, COALESCE(u.email, '') AS email \
         FROM users u \
         WHERE (u.id::text = $1 OR lower(btrim(u.email)) = lower(btrim($2)) \
                OR lower(btrim(u.email)) IN ( \
                    SELECT lower(btrim(uea.email)) FROM user_email_accounts uea \
                    WHERE uea.user_id::text = $1 \
                       OR lower(btrim(uea.email)) = lower(btrim($2)) \
                )) \
           AND COALESCE(u.is_active, true) = true \
         UNION \
         SELECT uea.user_id::text AS id, COALESCE(uea.email, '') AS email \
         FROM user_email_accounts uea \
         WHERE (uea.user_id::text = $1 OR lower(btrim(uea.email)) = lower(btrim($2)) \
                OR lower(btrim(uea.email)) IN ( \
                    SELECT lower(btrim(u.email)) FROM users u \
                    WHERE (u.id::text = $1 OR lower(btrim(u.email)) = lower(btrim($2))) \
                      AND COALESCE(u.is_active, true) = true \
                )) \
           AND COALESCE(uea.is_active, true) = true",
    )
    .bind::<SqlText, _>(&user.id)
    .bind::<SqlText, _>(&user.name)
    .load::<IdentityRow>(conn);
    if let Ok(rows) = rows {
        for row in rows {
            identities.push(&row.id);
            identities.push(&row.email);
        }
    }
    identities
}

/// Candidate storage namespaces for an owner grant: a UUID grant is already a
/// namespace; an email grant maps through both the legacy `users` row and the
/// canonical `user_email_accounts` mapping, preserving order and removing
/// duplicates.
pub(crate) fn owner_namespace_candidates(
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
    .bind::<SqlText, _>(grantee)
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
    .bind::<SqlText, _>(grantee)
    .load::<IdRow>(conn);
    if let Ok(rows) = accounts {
        account_ids.extend(rows.into_iter().map(|row| row.id));
    }
    merge_owner_candidates(&user_ids, &account_ids)
}

fn merge_owner_candidates(user_ids: &[String], account_ids: &[String]) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    for id in user_ids.iter().chain(account_ids.iter()) {
        let id = id.trim();
        if !id.is_empty()
            && !candidates
                .iter()
                .any(|seen| seen.eq_ignore_ascii_case(id))
        {
            candidates.push(id.to_string());
        }
    }
    candidates
}

/// Picks the candidate namespace whose Drive path actually holds `deck_id`.
/// Without a Drive (unit states) or when no candidate holds the deck, the
/// first candidate is preserved so the normal load path still answers the
/// same 404/503 instead of inventing another prefix.
pub(crate) async fn resolve_owner_namespace<D: DriveOps>(
    drive: Option<&D>,
    deck_id: &str,
    candidates: &[String],
) -> Option<String> {
    if candidates.is_empty() {
        return None;
    }
    if let Some(drive) = drive {
        for candidate in candidates {
            let key = format!(
                "{}/{}.json",
                get_user_presentations_path(candidate),
                deck_id
            );
            match drive.get_object("gbo", &key).await {
                Ok(_) => return Some(candidate.clone()),
                Err(error) if is_not_found_error(&error) => {}
                Err(error) => {
                    log::warn!("slides shared namespace probe failed for deck {deck_id}: {error}");
                }
            }
        }
    }
    candidates.first().cloned()
}

#[cfg(test)]
mod tests {
    use super::{
        merge_owner_candidates, resolve_owner_namespace, CallerIdentities,
    };
    use crate::storage::DriveOps;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct ProbeDrive {
        objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    }

    impl DriveOps for ProbeDrive {
        async fn put_object(
            &self,
            bucket: &str,
            key: &str,
            body: Vec<u8>,
            _content_type: &str,
        ) -> Result<(), String> {
            self.objects
                .lock()
                .map_err(|e| e.to_string())?
                .insert(format!("{bucket}/{key}"), body);
            Ok(())
        }

        async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
            self.objects
                .lock()
                .map_err(|e| e.to_string())?
                .get(&format!("{bucket}/{key}"))
                .cloned()
                .ok_or_else(|| "404 Not Found".to_string())
        }

        async fn list_objects(&self, _bucket: &str, _prefix: &str) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }

        async fn delete_object(&self, _bucket: &str, _key: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn legacy_and_canonical_ids_are_both_kept_in_order_without_duplicates() {
        let users = vec!["6b8fb250-cd9b-57c2-8d30-cb7939ba04a5".to_string()];
        let accounts = vec![
            "6B8FB250-CD9B-57C2-8D30-CB7939BA04A5".to_string(),
            "6b8fb250-cd9b-57c2-8d30-cb7939ba04a5".to_string(),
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
    fn caller_identities_match_id_email_and_legacy_alias_case_insensitively() {
        let mut identities = CallerIdentities::new(&crate::auth::SlidesUser::new(
            "canonical-uuid",
            "Rodriguez",
        ));
        identities.push("Rodriguez@Example.com");
        identities.push("legacy-uuid");
        assert!(identities.matches("CANONICAL-UUID"));
        assert!(identities.matches("rodriguez@example.com"));
        assert!(identities.matches("legacy-uuid"));
        assert!(!identities.matches("eric@example.com"));
        assert!(!identities.matches("  "));
    }

    #[tokio::test]
    async fn owner_namespace_probe_selects_the_canonical_namespace_holding_the_deck() {
        let drive = ProbeDrive::default();
        drive
            .put_object(
                "gbo",
                "users/canonical-owner/presentations/deck-3055.json",
                b"{}".to_vec(),
                "application/json",
            )
            .await
            .expect("seed canonical deck");
        let candidates = vec!["legacy-owner".to_string(), "canonical-owner".to_string()];
        assert_eq!(
            resolve_owner_namespace(Some(&drive), "deck-3055", &candidates).await,
            Some("canonical-owner".to_string())
        );
        assert_eq!(
            resolve_owner_namespace(Some(&drive), "missing-deck", &candidates).await,
            Some("legacy-owner".to_string())
        );
    }
}
