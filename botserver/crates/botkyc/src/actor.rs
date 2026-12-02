//! Reviewer identity for the KYC audit trail (#3080).
//!
//! The decision trail stores the **verified JWT subject** (`decisions.actor`),
//! which is a UUID or a directory id — useful for audit, unreadable for the
//! reviewer. The panel and the contact timeline must name the person, so the
//! subject is mapped back to a `users` row of the caller's branch. Resolution is
//! branch-scoped: a subject is only named when that user is bound to the branch
//! through `user_organizations`, has chatted in it (`user_sessions`) or is a
//! contact of it. An unknown subject degrades to `None`, never to the UUID.
//!
//! The directory id is mapped the same way the auth layer maps it
//! (`users.id = UUIDv5("zitadel:{subject}")`); a subject that is already a UUID
//! is tried as-is first.

use diesel::prelude::*;
use uuid::Uuid;

/// Longest actor label returned to the UI.
const LABEL_MAX: usize = 120;

#[derive(diesel::QueryableByName)]
struct UserRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    username: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    email: Option<String>,
}

/// One user of the caller's branch, matched by id, username or e-mail.
///
/// The `EXISTS` predicates are the tenant boundary: the same `users` id in
/// another workspace is not a candidate here.
const LOOKUP_SQL: &str = "\
    SELECT u.username, u.email FROM users u \
    WHERE (u.id = $1 OR u.username = $3 OR lower(u.email) = lower($3)) \
      AND ( \
        EXISTS (SELECT 1 FROM user_organizations uo \
                JOIN branches b ON b.org_id = uo.org_id \
                WHERE uo.user_id = u.id AND b.id = $2) \
        OR EXISTS (SELECT 1 FROM user_sessions s \
                   WHERE s.branch_id = $2 AND (s.user_id = $3 OR s.user_id = u.id::text)) \
      ) \
    ORDER BY (u.id = $1) DESC LIMIT 1";

/// Whether a stored actor carries no identity at all.
pub fn is_neutral(actor: &str) -> bool {
    let trimmed = actor.trim();
    trimmed.is_empty() || trimmed.eq_ignore_ascii_case("system")
}

/// Ids that can name the same person for one subject.
///
/// A UUID subject is used as-is and also mapped through the `zitadel:` prefix;
/// any other subject only yields the stable UUIDv5 form. The list is small and
/// deduplicated so a resolution costs at most two lookups.
pub fn subject_candidates(actor: &str) -> Vec<Uuid> {
    let trimmed = actor.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mapped = Uuid::new_v5(&Uuid::NAMESPACE_DNS, format!("zitadel:{trimmed}").as_bytes());
    match Uuid::parse_str(trimmed) {
        Ok(uuid) if uuid == mapped => vec![uuid],
        Ok(uuid) => vec![uuid, mapped],
        Err(_) => vec![mapped],
    }
}

fn label_from(row: &UserRow) -> Option<String> {
    let email = row
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let username = row
        .username
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let label = email.or(username)?;
    Some(label.chars().take(LABEL_MAX).collect())
}

fn lookup(
    conn: &mut PgConnection,
    branch: Uuid,
    candidate: Uuid,
    actor: &str,
) -> Option<String> {
    let result: QueryResult<UserRow> = diesel::sql_query(LOOKUP_SQL)
        .bind::<diesel::sql_types::Uuid, _>(candidate)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(actor)
        .get_result(conn);
    match result {
        Ok(row) => label_from(&row),
        Err(diesel::result::Error::NotFound) => None,
        Err(error) => {
            // A broken lookup must not fail the pack: the decision itself is
            // already persisted, only the display label is missing.
            log::warn!("kyc: actor lookup for branch {branch} failed: {error}");
            None
        }
    }
}

/// Display label (e-mail preferred, then username) of a reviewer subject.
///
/// `None` means "not resolvable in this branch" — the caller renders a neutral
/// label. The raw subject is never returned.
pub fn display_name(conn: &mut PgConnection, branch: Uuid, actor: Option<&str>) -> Option<String> {
    let raw = actor?.trim();
    if is_neutral(raw) {
        return None;
    }
    for candidate in subject_candidates(raw) {
        if let Some(label) = lookup(conn, branch, candidate, raw) {
            return Some(label);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uuid_subject_is_tried_as_is_and_as_a_directory_id() {
        let uuid = Uuid::new_v4();
        let candidates = subject_candidates(&uuid.to_string());
        assert_eq!(candidates.first(), Some(&uuid));
        assert!(candidates.contains(&Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            format!("zitadel:{uuid}").as_bytes()
        )));
    }

    #[test]
    fn a_numeric_directory_id_maps_to_the_stable_users_id() {
        let candidates = subject_candidates("380726576955786242");
        assert_eq!(
            candidates,
            vec![Uuid::new_v5(
                &Uuid::NAMESPACE_DNS,
                b"zitadel:380726576955786242"
            )]
        );
    }

    #[test]
    fn a_neutral_subject_never_yields_a_candidate() {
        assert!(is_neutral(""));
        assert!(is_neutral("  "));
        assert!(is_neutral("SYSTEM"));
        assert!(subject_candidates("   ").is_empty());
    }
}
