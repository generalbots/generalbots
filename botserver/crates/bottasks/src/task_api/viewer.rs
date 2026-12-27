//! Who is asking, and which assignee the list is filtered to (issue #3211).
//!
//! The REST list and the HTMX list fragment both accept an assignee filter:
//!
//! * `?assigned_to=me` — the caller's own inbox,
//! * `?assignee_id=<uuid>` — an explicit person,
//! * nothing — the whole branch.
//!
//! The branch predicate is always applied by the caller on top of this filter,
//! so an assignee id can never widen a read outside the caller's tenant.

use axum::http::HeaderMap;
use diesel::prelude::*;
use uuid::Uuid;

/// The assignee predicate a list request asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssigneeFilter {
    /// No assignee predicate (whole branch).
    Any,
    /// The caller's own user id.
    Me,
    /// One explicit assignee.
    Id(Uuid),
    /// A value arrived but is not a usable id.
    Invalid,
}

/// Reads `assigned_to` / `assignee_id` from a list query.
///
/// An explicit `assignee_id` wins over `assigned_to`; both absent means
/// "everything in the branch". Never guesses: a malformed value is
/// [`AssigneeFilter::Invalid`] so the handler can answer 400 instead of
/// silently returning the unfiltered list.
pub(crate) fn parse_assignee_filter(
    assigned_to: Option<&str>,
    assignee_id: Option<&str>,
) -> AssigneeFilter {
    if let Some(raw) = non_empty(assignee_id) {
        return match Uuid::parse_str(raw) {
            Ok(id) => AssigneeFilter::Id(id),
            Err(_) => AssigneeFilter::Invalid,
        };
    }
    match non_empty(assigned_to) {
        None => AssigneeFilter::Any,
        Some(value) if value.eq_ignore_ascii_case("me") => AssigneeFilter::Me,
        Some(value) => match Uuid::parse_str(value) {
            Ok(id) => AssigneeFilter::Id(id),
            Err(_) => AssigneeFilter::Invalid,
        },
    }
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// The signed-in user's `users.id` from the verified token, an opaque suite
/// session cache entry, or the legacy session row.
///
/// The email claim wins because `users.id` is not the directory subject id in
/// every deployment; the subject is accepted only when it folds to a `users`
/// row. Numeric Zitadel subjects (and opaque `gb_*` cookie sessions) are
/// canonicalized through the shared UUIDv5 derivation so a cookie-only suite
/// session resolves to the same owner as a Bearer token. Returns `None` for
/// anonymous callers — callers must fail closed.
pub(crate) fn viewer_user_id(conn: &mut PgConnection, headers: &HeaderMap) -> Option<Uuid> {
    if let Some(email) = botsecurity_core::tenant::email_from_request(headers) {
        if let Some(id) = user_id_for_email(conn, &email) {
            return Some(id);
        }
    }
    if let Some(subject) = botsecurity_core::tenant::user_id_from_request(headers) {
        if let Some(id) = canonical_subject_uuid(&subject) {
            if user_exists(conn, id) {
                return Some(id);
            }
        }
    }
    crate::task_api::utils::session_user_id(conn, headers)
}

fn canonical_subject_uuid(subject: &str) -> Option<Uuid> {
    botsecurity_core::canonical_identity::canonical_user_id(subject)
}

fn user_id_for_email(conn: &mut PgConnection, email: &str) -> Option<Uuid> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }

    diesel::sql_query("SELECT id FROM users WHERE email = $1 LIMIT 1")
        .bind::<diesel::sql_types::Text, _>(email)
        .get_result::<Row>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.id)
}

fn user_exists(conn: &mut PgConnection, user_id: Uuid) -> bool {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        found: bool,
    }

    diesel::sql_query("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1) AS found")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<Row>(conn)
        .map(|row| row.found)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::{canonical_subject_uuid, parse_assignee_filter, AssigneeFilter};
    use uuid::Uuid;

    #[test]
    fn a_directory_subject_folds_to_the_canonical_users_id() {
        let numeric = canonical_subject_uuid("380726576955786242")
            .expect("numeric subject canonicalizes");
        let expected = Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            b"zitadel:380726576955786242",
        );
        assert_eq!(numeric, expected);
        let uuid = Uuid::new_v4();
        assert_eq!(canonical_subject_uuid(&uuid.to_string()), Some(uuid));
        assert_eq!(canonical_subject_uuid("   "), None);
    }

    #[test]
    fn no_parameter_means_the_whole_branch() {
        assert_eq!(parse_assignee_filter(None, None), AssigneeFilter::Any);
        assert_eq!(
            parse_assignee_filter(Some("  "), Some("")),
            AssigneeFilter::Any
        );
    }

    #[test]
    fn assigned_to_me_selects_the_caller_inbox() {
        assert_eq!(parse_assignee_filter(Some("me"), None), AssigneeFilter::Me);
        assert_eq!(parse_assignee_filter(Some("ME"), None), AssigneeFilter::Me);
        assert_eq!(
            parse_assignee_filter(Some(" me "), None),
            AssigneeFilter::Me
        );
    }

    #[test]
    fn an_explicit_assignee_id_wins_over_assigned_to() {
        let id = Uuid::new_v4();
        let raw = id.to_string();
        assert_eq!(
            parse_assignee_filter(Some("me"), Some(&raw)),
            AssigneeFilter::Id(id)
        );
    }

    #[test]
    fn assigned_to_may_carry_a_uuid() {
        let id = Uuid::new_v4();
        assert_eq!(
            parse_assignee_filter(Some(&id.to_string()), None),
            AssigneeFilter::Id(id)
        );
    }

    #[test]
    fn a_malformed_value_is_invalid_never_silently_unfiltered() {
        assert_eq!(
            parse_assignee_filter(Some("somebody"), None),
            AssigneeFilter::Invalid
        );
        assert_eq!(
            parse_assignee_filter(None, Some("not-a-uuid")),
            AssigneeFilter::Invalid
        );
    }
}
