//! #4129 — display labels for a document shared with the caller.
//!
//! The Files sidebar must name the owner and the caller's effective role
//! without leaking an account id. This module keeps the naming rules pure and
//! close to the ACL projection that authorizes the row; `export_acl` re-exports
//! them so every existing call site is unchanged.

use crate::access_control::Role;
use crate::state::DocState;
use diesel::prelude::*;
use diesel::sql_types::Text;

/// A display name for the owner of a shared row. Prefers the directory
/// username and falls back to the email local part; an id-shaped or
/// email-shaped value is never shown as if it were a name. `None` means the
/// sidebar shows a generic "shared with you" badge instead.
pub(crate) fn owner_display_name(state: &DocState, owner_id: &str) -> Option<String> {
    #[derive(QueryableByName)]
    struct OwnerRow {
        #[diesel(sql_type = Text)]
        username: String,
        #[diesel(sql_type = Text)]
        email: String,
    }
    let mut conn = state.pool.get().ok()?;
    let row = diesel::sql_query("SELECT username, email FROM users WHERE id::text = $1 LIMIT 1")
        .bind::<Text, _>(owner_id)
        .load::<OwnerRow>(&mut conn)
        .ok()
        .and_then(|rows| rows.into_iter().next())
        .or_else(|| {
            diesel::sql_query(
                "SELECT COALESCE(NULLIF(btrim(display_name), ''), NULLIF(btrim(username), ''), btrim(email)) AS username, \
                        email \
                 FROM user_email_accounts WHERE user_id::text = $1 \
                 ORDER BY is_primary DESC, updated_at DESC LIMIT 1",
            )
            .bind::<Text, _>(owner_id)
            .load::<OwnerRow>(&mut conn)
            .ok()
            .and_then(|rows| rows.into_iter().next())
        })?;
    preferred_owner_label(&row.username, &row.email)
}

fn preferred_owner_label(username: &str, email: &str) -> Option<String> {
    let name = username.trim();
    if is_display_name(name) {
        return Some(name.to_string());
    }
    let local = email.split('@').next().unwrap_or("").trim();
    if is_display_name(local) {
        return Some(local.to_string());
    }
    None
}

fn is_display_name(value: &str) -> bool {
    !value.is_empty() && !value.contains('@') && uuid::Uuid::parse_str(value).is_err()
}

/// Stable role spelling for the sidebar badge, never the enum's debug
/// representation. Unknown roles are rejected before they reach the renderer.
pub(crate) fn role_token(role: Role) -> &'static str {
    match role {
        Role::Viewer => "viewer",
        Role::Commenter => "commenter",
        Role::Editor => "editor",
        Role::Owner => "owner",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_label_prefers_a_name_and_never_an_id() {
        assert_eq!(
            preferred_owner_label("Alice", "alice@example.com"),
            Some("Alice".to_string())
        );
        // An email-shaped username uses its local part, not the address.
        assert_eq!(
            preferred_owner_label("bob@example.com", "bob@example.com"),
            Some("bob".to_string())
        );
        // A uuid is an account id, not a display name.
        assert_eq!(
            preferred_owner_label("550e8400-e29b-41d4-a716-446655440000", ""),
            None
        );
        assert_eq!(preferred_owner_label("", ""), None);
    }

    #[test]
    fn role_tokens_are_the_stable_sidebar_spellings() {
        assert_eq!(role_token(Role::Viewer), "viewer");
        assert_eq!(role_token(Role::Commenter), "commenter");
        assert_eq!(role_token(Role::Editor), "editor");
        assert_eq!(role_token(Role::Owner), "owner");
    }
}
