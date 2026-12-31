//! Write permission for a path shared through `drive_shares` (#3031).
//!
//! The share dialog records `read` or `write` per (owner, recipient, bucket,
//! path), but no write handler consulted it: a recipient acting on the owner's
//! tree was either impossible or indistinguishable from the owner. This guard
//! answers the single question a write handler needs — may `caller` modify
//! `path` on behalf of `owner`? — and fails closed.

use super::{user_scope, AuthenticatedUser, FileScope};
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

/// Target bucket for a shared write (`user_id` names another owner) (#2996).
///
/// A client-supplied bucket is only a candidate here: the caller must still
/// have an explicit `write` share row for that exact bucket and path through
/// [`caller_may_write_shared`]. Passing the owner's personal bucket must keep
/// working even though it is not in the caller's tenant allow-list. A stale
/// caller-own bucket maps to the owner's default bucket, matching the request
/// with no bucket. Bot scope without a bucket falls back to the instance
/// default (never silently to the caller's personal bucket).
pub(super) fn shared_write_bucket(
    scope: &FileScope,
    requested_owner: &str,
    caller_id: &str,
    requested_bucket: Option<&str>,
    default_bucket: &str,
) -> Option<String> {
    let explicit = requested_bucket
        .map(str::trim)
        .filter(|bucket| !bucket.is_empty())
        .filter(|bucket| *bucket != user_scope::get_user_bucket(caller_id));
    match (explicit, scope) {
        (Some(bucket), _) => Some(bucket.to_string()),
        (None, FileScope::User) => Some(user_scope::get_user_bucket(requested_owner)),
        (None, FileScope::Bot) => (!default_bucket.is_empty()).then(|| default_bucket.to_string()),
    }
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

    const OWNER: &str = "6b8fb250-0000-0000-0000-000000000001";
    const CALLER: &str = "e482c6ff-0000-0000-0000-000000000002";

    #[test]
    fn shared_write_accepts_the_explicit_owner_personal_bucket() {
        let owner_bucket = user_scope::get_user_bucket(OWNER);
        assert_eq!(
            shared_write_bucket(
                &FileScope::User,
                OWNER,
                CALLER,
                Some(&owner_bucket),
                "default.gborg"
            ),
            Some(owner_bucket),
            "the owner's explicit bucket must reach the write grant check"
        );
    }

    #[test]
    fn shared_write_without_bucket_still_targets_the_owner_bucket() {
        let owner_bucket = user_scope::get_user_bucket(OWNER);
        assert_eq!(
            shared_write_bucket(&FileScope::User, OWNER, CALLER, None, "default.gborg"),
            Some(owner_bucket)
        );
    }

    #[test]
    fn shared_write_treats_a_stale_caller_bucket_as_a_hint() {
        let owner_bucket = user_scope::get_user_bucket(OWNER);
        let caller_bucket = user_scope::get_user_bucket(CALLER);
        assert_eq!(
            shared_write_bucket(
                &FileScope::User,
                OWNER,
                CALLER,
                Some(&caller_bucket),
                "default.gborg"
            ),
            Some(owner_bucket)
        );
    }

    #[test]
    fn shared_write_keeps_an_explicit_org_bucket_for_the_grant_check() {
        assert_eq!(
            shared_write_bucket(
                &FileScope::User,
                OWNER,
                CALLER,
                Some("acme.gborg"),
                "default.gborg"
            ),
            Some("acme.gborg".to_string())
        );
    }

    #[test]
    fn shared_write_bot_scope_without_bucket_uses_the_default() {
        assert_eq!(
            shared_write_bucket(&FileScope::Bot, OWNER, CALLER, None, "acme.gborg"),
            Some("acme.gborg".to_string())
        );
        assert_eq!(
            shared_write_bucket(&FileScope::Bot, OWNER, CALLER, None, ""),
            None
        );
    }
}
