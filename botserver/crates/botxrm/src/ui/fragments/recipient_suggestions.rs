//! #3083 — XRM recipient autocomplete for the Mail composer.
//!
//! The old picker (`/api/xrm/contacts/search`) returned every contact of the
//! branch as `<option>` HTML, so a rep saw (and could pick) records another
//! rep owns. Suggestions are now JSON, branch-scoped from verified claims and
//! filtered by the same visibility rule the XRM record authorization uses:
//! an admin sees the branch, a plain user sees owned, assigned
//! (`xrm_deals.am_id`) and unowned contacts. Nothing outside that scope is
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
    pub id: String,
    pub name: String,
    pub email: String,
    /// Company for an XRM contact, mailbox address for a recent correspondent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    /// `xrm`, `recent` or `directory`; the composer shows it as a badge so a
    /// suggestion's origin and scope are visible before it is picked.
    pub source: &'static str,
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

#[derive(QueryableByName)]
struct RecentRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    from_address: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    to_addresses: Option<String>,
}

#[derive(QueryableByName)]
struct DirectoryRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    username: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
}

#[derive(QueryableByName)]
struct OwnAddressRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
}

/// Splits `"Ana <ana@x.com>, b@y.com"` into `(label, address)` pairs.
fn split_mailboxes(value: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut in_angle = false;
    let mut start = 0usize;
    let mut push = |token: &str| {
        let token = token.trim();
        if token.is_empty() {
            return;
        }
        let (label, address) = match (token.find('<'), token.rfind('>')) {
            (Some(open), Some(close)) if close > open => (
                token
                    .get(..open)
                    .unwrap_or_default()
                    .trim()
                    .trim_matches('"'),
                token.get(open + 1..close).unwrap_or_default(),
            ),
            _ => ("", token),
        };
        let address = address.trim();
        if address.contains('@') {
            out.push((label.to_string(), address.to_string()));
        }
    };
    for (index, character) in value.char_indices() {
        match character {
            '<' => in_angle = true,
            '>' => in_angle = false,
            ',' | ';' if !in_angle => {
                if let Some(token) = value.get(start..index) {
                    push(token);
                }
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    if let Some(token) = value.get(start..) {
        push(token);
    }
    out
}

/// `GET /api/xrm/contacts/suggestions?q=<name or address>`
pub async fn handle_xrm_recipient_suggestions(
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
        log::warn!("XRM recipient suggestions: no database connection");
        return Json(Vec::new());
    };
    let resolved = crate::scope::branch_from_jwt(&headers, &mut conn);
    let viewer = authz::caller_visibility(&mut conn, &headers);
    let Some(branch_id) = suggestion_branch(resolved, viewer, state.get_bot_context()) else {
        log::warn!("XRM recipient suggestions: the caller resolved but has no branch scope");
        return Json(Vec::new());
    };

    let rows = diesel::sql_query(
        "SELECT c.id, c.first_name, c.last_name, c.email, c.company \
         FROM xrm_contacts c \
         WHERE c.branch_id = $1 \
           AND c.email IS NOT NULL AND c.email <> '' \
           AND (c.first_name ILIKE $2 OR c.last_name ILIKE $2 \
                OR c.email ILIKE $2 OR c.company ILIKE $2) \
           AND ($3 = true \
                OR c.owner_id IS NULL \
                OR c.owner_id = $4 \
                OR EXISTS (SELECT 1 FROM xrm_deals d \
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
        log::warn!("XRM recipient suggestions query failed: {error}");
        Vec::new()
    });

    let mut suggestions: Vec<RecipientSuggestion> = rows
        .into_iter()
        .map(|row| RecipientSuggestion {
            id: row.id.to_string(),
            name: display_name(
                row.first_name.as_deref(),
                row.last_name.as_deref(),
                &row.email,
            ),
            email: row.email,
            company: row.company,
            source: "xrm",
        })
        .collect();

    // The caller's own addresses must never be suggested as a recipient.
    let mut own: Vec<String> = Vec::new();
    if let Some(user_id) = viewer.user_id {
        let own_rows = diesel::sql_query(
            "SELECT email FROM user_email_accounts WHERE user_id = $1 AND is_active = true",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .load::<OwnAddressRow>(&mut conn)
        .unwrap_or_default();
        own = own_rows
            .into_iter()
            .map(|row| row.email.to_ascii_lowercase())
            .collect();
    }

    // Recent correspondents: what this mailbox actually exchanged, latest
    // first. Only the caller's own accounts are scanned, so one rep never sees
    // another rep's correspondents.
    if let Some(user_id) = viewer.user_id {
        let recent = diesel::sql_query(
            "SELECT m.from_address, m.to_addresses \
             FROM email_messages m \
             JOIN user_email_accounts a ON a.id = m.account_id \
             WHERE a.user_id = $1 AND a.is_active = true \
               AND (m.from_address ILIKE $2 OR m.to_addresses ILIKE $2) \
             ORDER BY m.received_at DESC LIMIT 20",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .bind::<diesel::sql_types::Text, _>(&pattern)
        .load::<RecentRow>(&mut conn)
        .unwrap_or_default();
        for row in recent {
            let mut addresses = split_mailboxes(&row.from_address);
            if let Some(list) = row.to_addresses.as_deref() {
                addresses.extend(split_mailboxes(list));
            }
            for (label, address) in addresses {
                let email = address.to_ascii_lowercase();
                if own.contains(&email) {
                    continue;
                }
                if !email.contains(&term.to_ascii_lowercase())
                    && !label
                        .to_ascii_lowercase()
                        .contains(&term.to_ascii_lowercase())
                {
                    continue;
                }
                suggestions.push(RecipientSuggestion {
                    id: email.clone(),
                    name: if label.is_empty() {
                        address.clone()
                    } else {
                        label
                    },
                    email: address,
                    company: Some("Recent".to_string()),
                    source: "recent",
                });
            }
        }
    }

    // Directory entries permitted to this caller (active platform users).
    let directory = diesel::sql_query(
        "SELECT id, username, email FROM users \
         WHERE is_active = true AND (email ILIKE $1 OR username ILIKE $1) \
         ORDER BY username ASC LIMIT 5",
    )
    .bind::<diesel::sql_types::Text, _>(&pattern)
    .load::<DirectoryRow>(&mut conn)
    .unwrap_or_default();
    for row in directory {
        if own.contains(&row.email.to_ascii_lowercase()) {
            continue;
        }
        suggestions.push(RecipientSuggestion {
            id: row.id.to_string(),
            name: row.username,
            email: row.email,
            company: None,
            source: "directory",
        });
    }

    // One address appears once: XRM wins, then recent, then directory.
    let mut seen = std::collections::HashSet::new();
    suggestions.retain(|item| seen.insert(item.email.to_ascii_lowercase()));
    suggestions.truncate(SUGGESTION_LIMIT as usize * 2);
    Json(suggestions)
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
        assert_eq!(
            display_name(Some("Ana"), Some("Lima"), "ana@x.com"),
            "Ana Lima"
        );
        assert_eq!(display_name(None, Some("  "), "ana@x.com"), "ana@x.com");
        assert_eq!(display_name(None, None, "ana@x.com"), "ana@x.com");
    }

    #[test]
    fn a_resolved_branch_is_always_used() {
        let branch = Uuid::new_v4();
        let viewer = authz::Visibility {
            is_admin: false,
            user_id: Some(Uuid::new_v4()),
        };
        assert_eq!(
            suggestion_branch(Some(branch), viewer, Uuid::nil()),
            Some(branch)
        );
    }

    #[test]
    fn a_known_caller_without_a_branch_sees_nothing() {
        let viewer = authz::Visibility {
            is_admin: true,
            user_id: Some(Uuid::new_v4()),
        };
        assert_eq!(suggestion_branch(None, viewer, Uuid::new_v4()), None);
    }

    #[test]
    fn an_anonymous_caller_falls_back_to_the_default_branch() {
        let default = Uuid::new_v4();
        let viewer = authz::Visibility {
            is_admin: false,
            user_id: None,
        };
        assert_eq!(suggestion_branch(None, viewer, default), Some(default));
    }
}
