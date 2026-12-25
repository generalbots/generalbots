//! Shared-document owner namespace resolution.
//!
//! `resource_permissions` stores the document owner as the verified email.
//! The storage namespace is the canonical directory user id carried by the
//! session token. The local `users` table can keep a legacy row whose id
//! differs from that canonical id (the directory `user_email_accounts` mapping
//! holds the canonical one), so resolve both candidate ids and select the
//! namespace that actually contains the document.

use crate::state::DocState;
use diesel::prelude::*;
use diesel::sql_types::Text;

/// Resolve the storage namespace for an ACL owner id/email. A UUID owner is
/// already a namespace; an email-shaped owner is mapped to its candidate user
/// ids and the first candidate whose Drive path holds `doc_id` wins.
pub(super) async fn resolve_owner_namespace(
    state: &DocState,
    owner: &str,
    doc_id: &str,
) -> Option<String> {
    let owner = owner.trim();
    if uuid::Uuid::parse_str(owner).is_ok() {
        return Some(owner.to_string());
    }
    #[derive(QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = Text)]
        id: String,
    }
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(_) => return None,
    };
    let mut user_ids: Vec<String> = Vec::new();
    let users = diesel::sql_query(
        "SELECT id::text AS id FROM users \
         WHERE lower(btrim(email)) = lower(btrim($1)) \
           AND COALESCE(is_active, true) = true",
    )
    .bind::<Text, _>(owner)
    .load::<IdRow>(&mut conn);
    if let Ok(rows) = users {
        user_ids.extend(rows.into_iter().map(|row| row.id));
    }
    let mut account_ids: Vec<String> = Vec::new();
    let accounts = diesel::sql_query(
        "SELECT user_id::text AS id FROM user_email_accounts \
         WHERE lower(btrim(email)) = lower(btrim($1)) \
           AND COALESCE(is_active, true) = true",
    )
    .bind::<Text, _>(owner)
    .load::<IdRow>(&mut conn);
    if let Ok(rows) = accounts {
        account_ids.extend(rows.into_iter().map(|row| row.id));
    }
    let candidates = merge_owner_candidates(&user_ids, &account_ids);
    if candidates.is_empty() {
        return None;
    }
    for candidate in &candidates {
        let key = format!(
            "{}/{doc_id}.html",
            crate::storage_core::get_user_docs_path(candidate)
        );
        match state.drive.object_exists(&state.bucket_name, &key).await {
            Ok(true) => return Some(candidate.clone()),
            Ok(false) => {}
            Err(_) => log::warn!("docs shared namespace probe failed for document {doc_id}"),
        }
    }
    candidates.into_iter().next()
}

/// Candidate namespace ids for an email-shaped grant owner, preserving the
/// local `users` row first and the directory account rows next while removing
/// duplicates and blanks.
fn merge_owner_candidates(user_ids: &[String], account_ids: &[String]) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    for id in user_ids.iter().chain(account_ids.iter()) {
        let id = id.trim();
        if !id.is_empty() && !candidates.iter().any(|seen| seen.eq_ignore_ascii_case(id)) {
            candidates.push(id.to_string());
        }
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::merge_owner_candidates;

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
}
