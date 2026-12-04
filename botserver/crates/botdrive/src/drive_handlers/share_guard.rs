//! Write permission for a path shared through `drive_shares` (#3031).
//!
//! The share dialog records `read` or `write` per (owner, recipient, bucket,
//! path), but no write handler consulted it: a recipient acting on the owner's
//! tree was either impossible or indistinguishable from the owner. This guard
//! answers the single question a write handler needs — may `caller` modify
//! `path` on behalf of `owner`? — and fails closed.

use super::AuthenticatedUser;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Text};

#[derive(QueryableByName)]
struct AllowedRow {
    #[diesel(sql_type = Bool)]
    allowed: bool,
}

/// Identity strings a `drive_shares.recipient_id` may carry: the email the
/// share dialog stores, and the platform user id.
pub(super) fn recipient_candidates(caller: &AuthenticatedUser) -> (String, String) {
    let email = caller.email.clone().unwrap_or_else(Default::default);
    let id = if caller.user_id.is_nil() {
        String::new()
    } else {
        caller.user_id.to_string()
    };
    (email, id)
}

/// Returns `true` only for an explicit `write` grant covering `path` (the path
/// itself or any descendant).
pub fn caller_may_write_shared(
    conn: &mut PgConnection,
    owner_id: &str,
    caller: &AuthenticatedUser,
    bucket: &str,
    path: &str,
) -> bool {
    let (email, uuid) = recipient_candidates(caller);
    let rows = diesel::sql_query(
        "SELECT EXISTS ( \
           SELECT 1 FROM drive_shares \
           WHERE owner_id = $1 \
             AND bucket = $2 \
             AND lower(permissions) = 'write' \
             AND (lower(recipient_id) = lower($3) OR lower(recipient_id) = lower($4)) \
             AND ($5 = path OR $5 LIKE path || '/%') \
         ) AS allowed",
    )
    .bind::<Text, _>(owner_id)
    .bind::<Text, _>(bucket)
    .bind::<Text, _>(&email)
    .bind::<Text, _>(&uuid)
    .bind::<Text, _>(path)
    .load::<AllowedRow>(conn);

    match rows {
        Ok(mut rows) => rows.pop().map(|row| row.allowed).unwrap_or(false),
        Err(e) => {
            log::warn!("drive share guard: lookup failed: {e}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipient_candidates_skip_a_nil_user_id() {
        let mut user = AuthenticatedUser::default();
        user.email = Some("bob@example.com".to_string());
        let (email, uuid) = recipient_candidates(&user);
        assert_eq!(email, "bob@example.com");
        assert!(uuid.is_empty());
    }
}
