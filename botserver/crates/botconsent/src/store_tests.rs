//! Grant lifetime and scope matching (#3181): a `NULL` expiry is the ordinary
//! shape of an `Always` decision and means "no expiry", not "expired".
//!
//! The round-trip test at the end needs a live database, so it is skipped
//! unless `DATABASE_URL` points at a schema carrying `app_permissions`.

use chrono::{DateTime, Datelike, Duration, TimeZone, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use crate::enforce::ConsentContext;
use crate::models::AppPermissionRow;
use crate::store::{
    self, effective_expiry, end_of_month_utc, is_effective, scope_allows, GrantLifetime,
    GrantSpec,
};

/// Builds a row whose expiry is anchored on `base`, so tests that exercise
/// the exact expiry boundary compare against a known instant instead of
/// racing a fresh `Utc::now()`.
fn row_at(
    base: DateTime<Utc>,
    class: &str,
    granted: bool,
    expires_in_secs: Option<i64>,
) -> AppPermissionRow {
    AppPermissionRow {
        id: Uuid::new_v4(),
        user_id: Uuid::nil(),
        org_id: None,
        branch_id: None,
        app_id: "xrm".to_string(),
        action_class: class.to_string(),
        scope: serde_json::json!({}),
        granted,
        granted_via: "prompt".to_string(),
        expires_at: expires_in_secs.map(|secs| base + Duration::seconds(secs)),
        granted_at: base,
    }
}

fn row(class: &str, granted: bool, expires_in_secs: Option<i64>) -> AppPermissionRow {
    row_at(Utc::now(), class, granted, expires_in_secs)
}

#[test]
fn expiry_is_honored() {
    let now = Utc::now();
    assert!(is_effective(&row_at(now, "read", true, Some(3600)), now));
    assert!(!is_effective(&row_at(now, "read", true, Some(-1)), now));
    // Expiring exactly at `now` is already expired.
    assert!(!is_effective(&row_at(now, "read", true, Some(0)), now));
    // One second in the future still counts.
    assert!(is_effective(&row_at(now, "read", true, Some(1)), now));
    assert!(!is_effective(&row_at(now, "read", false, Some(3600)), now));
}

/// The bug of #3181: `grant(Always)` stores `expires_at = NULL`, and the lookup
/// treated every `NULL` as expired, so the card came back on every turn.
#[test]
fn always_grant_without_expiry_is_effective_forever() {
    let now = Utc::now();
    let always = row_at(now, "create", true, None);

    assert_eq!(effective_expiry(&always, now), GrantLifetime::Unlimited);
    assert!(is_effective(&always, now));
    // No amount of elapsed time turns an `Always` grant into an expired one.
    let far_future = now + Duration::days(3650);
    assert_eq!(effective_expiry(&always, far_future), GrantLifetime::Unlimited);
    assert!(is_effective(&always, far_future));
}

/// A one-hour grant keeps its expiry and ends exactly at it.
#[test]
fn one_hour_grant_expires_at_its_expiry() {
    let now = Utc::now();
    let hourly = row_at(now, "create", true, Some(60 * 60));
    let expires = now + Duration::seconds(60 * 60);

    assert_eq!(effective_expiry(&hourly, now), GrantLifetime::Until(expires));
    assert_eq!(
        effective_expiry(&hourly, expires - Duration::seconds(1)),
        GrantLifetime::Until(expires)
    );
    assert_eq!(
        effective_expiry(&hourly, expires),
        GrantLifetime::Expired
    );
}

/// Revocation is the only thing that ends an `Always` grant: the stored row
/// stops being effective once `granted` is false, whatever its expiry.
#[test]
fn revocation_ends_an_always_grant() {
    let now = Utc::now();
    let revoked = row_at(now, "create", false, None);
    assert_eq!(effective_expiry(&revoked, now), GrantLifetime::Expired);
    assert!(!is_effective(&revoked, now));
}

#[test]
fn payment_is_capped_to_current_cycle() {
    let now = Utc::now();
    let long_lived = row("payment", true, Some(90 * 24 * 3600));
    assert_eq!(
        effective_expiry(&long_lived, now),
        GrantLifetime::Until(end_of_month_utc(now))
    );

    let long_lived_read = row("read", true, Some(90 * 24 * 3600));
    let untouched = effective_expiry(&long_lived_read, now);
    assert_ne!(untouched, GrantLifetime::Until(end_of_month_utc(now)));
    assert_ne!(untouched, GrantLifetime::Expired);
}

#[test]
fn payment_within_cycle_survives() {
    let now = Utc::now();
    let soon = row("payment", true, Some(600));
    let expires = soon.expires_at.unwrap_or(now);
    assert_eq!(effective_expiry(&soon, now), GrantLifetime::Until(expires));
}

#[test]
fn month_rollover_december() {
    let dec = match Utc.with_ymd_and_hms(2026, 12, 15, 10, 0, 0) {
        chrono::LocalResult::Single(t) => t,
        _ => Utc::now(),
    };
    let end = end_of_month_utc(dec);
    assert_eq!(end.year(), 2027);
    assert_eq!(end.month(), 1);
    let jan = match Utc.with_ymd_and_hms(2026, 1, 31, 23, 59, 59) {
        chrono::LocalResult::Single(t) => t,
        _ => Utc::now(),
    };
    assert_eq!(end_of_month_utc(jan).month(), 2);
}

/// A sensitive class keeps its monthly re-prompt even for a legacy row whose
/// expiry is `NULL`: it is capped to the current cycle, never unlimited.
#[test]
fn payment_without_expiry_is_capped_to_the_cycle() {
    let now = Utc::now();
    let no_expiry = row_at(now, "payment", true, None);

    assert_eq!(
        effective_expiry(&no_expiry, now),
        GrantLifetime::Until(end_of_month_utc(now))
    );
    assert_eq!(
        effective_expiry(&no_expiry, end_of_month_utc(now)),
        GrantLifetime::Expired
    );

    let explicit = row("payment", true, Some(3600));
    let expected = explicit.granted_at + Duration::seconds(3600);
    assert_eq!(effective_expiry(&explicit, now), GrantLifetime::Until(expected));
}

fn context(thread: Option<&str>, run: Option<&str>) -> ConsentContext {
    ConsentContext {
        thread_id: thread.map(str::to_string),
        run_id: run.map(str::to_string),
        workspace_id: None,
    }
}

#[test]
fn legacy_scope_covers_every_call_and_unknown_kinds_cover_none() {
    let ctx = context(Some("t"), Some("r"));

    assert!(scope_allows(&serde_json::json!({}), &ctx));
    assert!(scope_allows(&serde_json::json!({ "kind": "always" }), &ctx));
    assert!(!scope_allows(&serde_json::json!({ "kind": "unknown" }), &ctx));
    assert!(!scope_allows(&serde_json::json!({ "kind": "once" }), &ctx));
}

#[test]
fn run_scope_requires_the_same_run_and_thread() {
    let scope = serde_json::json!({ "kind": "run", "thread_id": "t1", "run_id": "r1" });

    assert!(scope_allows(&scope, &context(Some("t1"), Some("r1"))));
    assert!(!scope_allows(&scope, &context(Some("t1"), Some("r2"))));
    assert!(!scope_allows(&scope, &context(Some("t2"), Some("r1"))));
    assert!(!scope_allows(&scope, &context(None, None)));
}

#[test]
fn thread_bound_scopes_without_a_thread_match_nothing() {
    for kind in ["run", "workspace", "conversation"] {
        let scope = serde_json::json!({ "kind": kind });
        assert!(!scope_allows(&scope, &context(None, None)), "{kind}");
        assert!(!scope_allows(&scope, &context(Some("t"), Some("r"))), "{kind}");
        let empty = serde_json::json!({ "kind": kind, "thread_id": "" });
        assert!(!scope_allows(&empty, &context(Some(""), Some("r"))), "{kind}");
    }
}

#[test]
fn conversation_scope_matches_only_the_same_thread() {
    let scope = serde_json::json!({ "kind": "conversation", "thread_id": "t1" });

    assert!(scope_allows(&scope, &context(Some("t1"), None)));
    assert!(!scope_allows(&scope, &context(Some("t2"), None)));
    assert!(!scope_allows(&scope, &context(None, None)));
}

#[test]
fn workspace_scope_matches_only_the_same_thread() {
    let scope = serde_json::json!({ "kind": "workspace", "thread_id": "t1" });

    assert!(scope_allows(&scope, &context(Some("t1"), None)));
    assert!(!scope_allows(&scope, &context(Some("t2"), None)));
    assert!(!scope_allows(&scope, &context(None, None)));
}

type TestPool = diesel::r2d2::Pool<diesel::r2d2::ConnectionManager<diesel::PgConnection>>;

/// Grant parameters for one fixture row.
fn grant_spec<'a>(
    user_id: Uuid,
    app_id: &'a str,
    action_class: &'a str,
    scope: &'a serde_json::Value,
    expires_at: Option<DateTime<Utc>>,
) -> GrantSpec<'a> {
    GrantSpec {
        user_id,
        app_id,
        action_class,
        scope,
        granted_via: "prompt",
        expires_at,
    }
}

/// A pool for the storage round trip, or `None` when no test database is
/// configured (the caller skips instead of failing).
fn test_pool() -> Option<TestPool> {
    let url = std::env::var("DATABASE_URL").ok()?;
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(url);
    match diesel::r2d2::Pool::builder()
        .max_size(2)
        .connection_timeout(std::time::Duration::from_secs(5))
        .build(manager)
    {
        Ok(pool) => Some(pool),
        Err(e) => {
            tracing::warn!("skipping the consent grant round trip: database unreachable: {e}");
            None
        }
    }
}

/// The id `effective_grant_for` returns, or `None` when the call must prompt.
fn lookup(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    app_id: &str,
    class: &str,
    ctx: &ConsentContext,
) -> Option<Uuid> {
    store::effective_grant_for(conn, user_id, app_id, class, ctx)
        .expect("the grant lookup must succeed")
        .map(|row| row.id)
}

/// End-to-end over the real store: `Always` survives the lookup, `1 hour`
/// expires, revocation ends it, and another action/thread never matches.
///
/// Needs `app_permissions`; the fixture rows are removed afterwards.
#[test]
fn stored_grants_round_trip_through_the_database() {
    use crate::schema::app_permissions::dsl;

    let Some(pool) = test_pool() else {
        return;
    };
    let Ok(mut conn) = pool.get() else {
        return;
    };
    if diesel::sql_query("SELECT 1 FROM app_permissions LIMIT 1")
        .execute(&mut conn)
        .is_err()
    {
        tracing::warn!("skipping the consent grant round trip: app_permissions is not present");
        return;
    }

    let user_id = Uuid::new_v4();
    let other_user = Uuid::new_v4();
    let app_id = "consent-round-trip";
    let default_ctx = ConsentContext::default();
    let always_scope = serde_json::json!({ "kind": "always" });
    let thread_scope = serde_json::json!({ "kind": "conversation", "thread_id": "t1" });

    // `Always` stores no expiry and is returned by the next lookup (#3181).
    let always = store::grant(&mut conn, grant_spec(user_id, app_id, "create", &always_scope, None))
        .expect("an Always grant must be stored");
    assert_eq!(always.expires_at, None, "Always stores no expiry");
    assert_eq!(
        lookup(&mut conn, user_id, app_id, "create", &default_ctx),
        Some(always.id),
        "Always must be effective on the next lookup"
    );

    // A one-hour grant is effective now; a past expiry is not.
    let hourly = Utc::now() + Duration::hours(1);
    store::grant(&mut conn, grant_spec(user_id, app_id, "publish", &always_scope, Some(hourly)))
        .expect("a one-hour grant must be stored");
    assert!(
        lookup(&mut conn, user_id, app_id, "publish", &default_ctx).is_some(),
        "a one-hour grant must be effective"
    );
    let past = Utc::now() - Duration::seconds(1);
    store::grant(&mut conn, grant_spec(user_id, app_id, "share", &always_scope, Some(past)))
        .expect("an expired grant must still be stored");
    assert!(
        lookup(&mut conn, user_id, app_id, "share", &default_ctx).is_none(),
        "a past expiry must not be effective"
    );

    // Another action class never matches the stored grant.
    assert!(lookup(&mut conn, user_id, app_id, "update", &default_ctx).is_none());

    // Another conversation never matches a conversation-scoped grant.
    store::grant(&mut conn, grant_spec(user_id, app_id, "vm_file_read", &thread_scope, None))
        .expect("a conversation grant must be stored");
    assert!(
        lookup(&mut conn, user_id, app_id, "vm_file_read", &context(Some("t1"), None)).is_some()
    );
    assert!(
        lookup(&mut conn, user_id, app_id, "vm_file_read", &context(Some("t2"), None)).is_none(),
        "another thread must not match"
    );

    // Only the owner can revoke, and a revocation ends the Always grant.
    assert!(!store::revoke(&mut conn, always.id, other_user).expect("foreign revoke answers"));
    assert!(
        lookup(&mut conn, user_id, app_id, "create", &default_ctx).is_some(),
        "another user must not revoke my grant"
    );
    assert!(store::revoke(&mut conn, always.id, user_id).expect("revoke answers"));
    assert!(
        lookup(&mut conn, user_id, app_id, "create", &default_ctx).is_none(),
        "a revoked grant must not be effective"
    );
    assert!(!store::revoke(&mut conn, always.id, user_id).expect("second revoke answers"));

    diesel::delete(dsl::app_permissions.filter(dsl::user_id.eq(user_id)))
        .execute(&mut conn)
        .expect("the fixture rows must be removable");
}
