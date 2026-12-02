//! #3083 — CRM recipient autocomplete for the Mail composer.
//!
//! The old picker (`/api/crm/contacts/search`) returned every contact of the
//! branch as `<option>` HTML, so a rep saw (and could pick) records another
//! rep owns. Suggestions are now JSON, branch-scoped from verified claims and
//! filtered by the same visibility rule the CRM record authorization uses:
//! an admin sees the branch, a plain user sees owned, assigned
//! (`crm_deals.am_id`) and unowned contacts. Nothing outside that scope is
//! ever returned, even when the address matches.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::Json,
};
use diesel::prelude::*;
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

use super::TermQuery;
use crate::{authz, CrateState};

/// Enough to fill a typeahead without flooding the composer.
const SUGGESTION_LIMIT: i64 = 8;
/// Bounds the LIKE pattern a caller can send.
const MAX_TERM_CHARS: usize = 120;

#[derive(Debug, Serialize)]
pub struct RecipientSuggestion {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub company: Option<String>,
}

#[derive(Debug, QueryableByName)]
struct Row {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    first_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    company: Option<String>,
}

/// Escapes the LIKE metacharacters so a typed `%` matches a literal `%`.
fn like_pattern(term: &str) -> String {
    let escaped = term
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

fn display_name(first_name: Option<&str>, last_name: Option<&str>, email: &str) -> String {
    let name = [first_name, last_name]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        email.to_string()
    } else {
        name
    }
}

/// Branch a suggestion query may read.
///
/// A caller whose identity resolves but whose branch does not must see
/// nothing: falling back to the default bot's branch could expose another
/// tenant's contacts (the acceptance rule for #3083). Only a caller with no
/// identity at all — the desktop edition, where no auth is configured — gets
/// the crate default context.
fn suggestion_branch(
    resolved: Option<Uuid>,
    viewer: authz::Visibility,
    default_branch: Uuid,
) -> Option<Uuid> {
    match resolved {
        Some(branch_id) => Some(branch_id),
        None if viewer.user_id.is_none() => Some(default_branch),
        None => None,
    }
}

/// `GET /api/crm/contacts/suggestions?q=<name or address>`
pub async fn handle_crm_recipient_suggestions(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<TermQuery>,
) -> Json<Vec<RecipientSuggestion>> {
    let term = query.q.unwrap_or_else(Default::default);
    let term = term.trim();
    if term.is_empty() {
        return Json(Vec::new());
    }
    let term: String = term.chars().take(MAX_TERM_CHARS).collect();
    let pattern = like_pattern(&term);

    let Ok(mut conn) = state.db_pool.get() else {
        log::warn!("CRM recipient suggestions: no database connection");
        return Json(Vec::new());
    };
    let resolved = crate::scope::branch_from_jwt(&headers, &mut conn);
    let viewer = authz::caller_visibility(&mut conn, &headers);
    let Some(branch_id) = suggestion_branch(resolved, viewer, state.get_bot_context()) else {
        log::warn!("CRM recipient suggestions: the caller resolved but has no branch scope");
        return Json(Vec::new());
    };

    let rows = diesel::sql_query(
        "SELECT c.id, c.first_name, c.last_name, c.email, c.company \
         FROM crm_contacts c \
         WHERE c.branch_id = $1 \
           AND c.email IS NOT NULL AND c.email <> '' \
           AND (c.first_name ILIKE $2 OR c.last_name ILIKE $2 \
                OR c.email ILIKE $2 OR c.company ILIKE $2) \
           AND ($3 = true \
                OR c.owner_id IS NULL \
                OR c.owner_id = $4 \
                OR EXISTS (SELECT 1 FROM crm_deals d \
                           WHERE d.contact_id = c.id \
                             AND d.branch_id = c.branch_id \
                             AND d.am_id = $4)) \
         ORDER BY c.created_at DESC \
         LIMIT $5",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(&pattern)
    .bind::<diesel::sql_types::Bool, _>(viewer.is_admin)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(viewer.user_id)
    .bind::<diesel::sql_types::BigInt, _>(SUGGESTION_LIMIT)
    .load::<Row>(&mut conn)
    .unwrap_or_else(|error| {
        log::warn!("CRM recipient suggestions query failed: {error}");
        Vec::new()
    });

    Json(
        rows.into_iter()
            .map(|row| RecipientSuggestion {
                id: row.id,
                name: display_name(row.first_name.as_deref(), row.last_name.as_deref(), &row.email),
                email: row.email,
                company: row.company,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_metacharacters_are_escaped() {
        assert_eq!(like_pattern("100%"), "%100\\%%");
        assert_eq!(like_pattern("a_b"), "%a\\_b%");
    }

    #[test]
    fn display_name_falls_back_to_the_address() {
        assert_eq!(display_name(Some("Ana"), Some("Lima"), "ana@x.com"), "Ana Lima");
        assert_eq!(display_name(None, Some("  "), "ana@x.com"), "ana@x.com");
        assert_eq!(display_name(None, None, "ana@x.com"), "ana@x.com");
    }

    #[test]
    fn a_resolved_branch_is_always_used() {
        let branch = Uuid::new_v4();
        let viewer = authz::Visibility { is_admin: false, user_id: Some(Uuid::new_v4()) };
        assert_eq!(suggestion_branch(Some(branch), viewer, Uuid::nil()), Some(branch));
    }

    #[test]
    fn a_known_caller_without_a_branch_sees_nothing() {
        let viewer = authz::Visibility { is_admin: true, user_id: Some(Uuid::new_v4()) };
        assert_eq!(suggestion_branch(None, viewer, Uuid::new_v4()), None);
    }

    #[test]
    fn an_anonymous_caller_falls_back_to_the_default_branch() {
        let default = Uuid::new_v4();
        let viewer = authz::Visibility { is_admin: false, user_id: None };
        assert_eq!(suggestion_branch(None, viewer, default), Some(default));
    }
}
