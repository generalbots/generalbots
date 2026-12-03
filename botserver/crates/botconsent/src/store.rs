//! Persistence for `app_permissions` grants and the `consent_audit` trail.
//!
//! A grant is *effective* when `granted = true` and it has either no expiry or
//! an expiry in the future. `NULL` is not "expired": it is the ordinary shape
//! of an `Always` decision (`ConsentScope::Always::lifetime_secs()` is `None`),
//! so it lasts until an explicit revocation (#3181). Sensitive classes (see
//! [`crate::models::ALWAYS_REPROMPT`]) have their expiry clamped to the end of
//! the current UTC month — including a stored `NULL`, which is capped to the
//! cycle it was created in — which forces a fresh prompt every cycle even after
//! an "always" decision.

use chrono::{DateTime, Datelike, Utc};
use chrono::TimeZone;
use diesel::prelude::*;
use serde_json::Value;
use uuid::Uuid;

use crate::models::{is_reprompt_class, AppPermissionRow, ConsentAuditRow};
use crate::schema::{app_permissions, consent_audit};

/// Outcome label written to `consent_audit.outcome`.
pub const OUTCOME_GRANTED: &str = "granted";
pub const OUTCOME_PENDING: &str = "pending";
pub const OUTCOME_PENDING_DESTRUCTIVE: &str = "pending_destructive";
pub const OUTCOME_DENIED: &str = "denied";

/// Last instant of the current UTC month (first instant of the next month).
pub fn end_of_month_utc(now: DateTime<Utc>) -> DateTime<Utc> {
    let (year, month) = (now.year(), now.month());
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    match Utc.with_ymd_and_hms(next_year, next_month, 1, 0, 0, 0) {
        chrono::LocalResult::Single(t) => t,
        _ => now,
    }
}

/// Lifetime at `now` of a stored grant, after the sensitive-class cycle cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantLifetime {
    /// No expiry at all: an `Always` decision outside the sensitive classes.
    /// It stays effective until the row is revoked or the action scope changes.
    Unlimited,
    /// Effective while `now < end`; the grant must be re-prompted at `end`.
    Until(DateTime<Utc>),
    /// Not effective: `granted = false`, or the (possibly capped) expiry passed.
    Expired,
}

/// Effective remaining lifetime of a grant at `now`, applying the sensitive
/// class cycle cap. [`GrantLifetime::Expired`] means the call must re-prompt.
///
/// A `NULL` expiry on a normal class means "never expires" (an `Always`
/// grant). On a sensitive class a `NULL` expiry is capped to the end of the
/// cycle in which the grant was created, so a legacy row can never outlive the
/// monthly re-prompt.
pub fn effective_expiry(row: &AppPermissionRow, now: DateTime<Utc>) -> GrantLifetime {
    if !row.granted {
        return GrantLifetime::Expired;
    }
    if is_reprompt_class(&row.action_class) {
        // The cycle that matters is the one that started at grant time, so a
        // legacy `NULL` row (nothing stored at grant time) ends with its own
        // cycle instead of rolling forward forever.
        let cycle_end = end_of_month_utc(now);
        let grant_cycle_end = end_of_month_utc(row.granted_at).min(cycle_end);
        let capped = row.expires_at.map_or(grant_cycle_end, |raw| raw.min(cycle_end));
        return if capped > now {
            GrantLifetime::Until(capped)
        } else {
            GrantLifetime::Expired
        };
    }
    match row.expires_at {
        None => GrantLifetime::Unlimited,
        Some(at) if at > now => GrantLifetime::Until(at),
        Some(_) => GrantLifetime::Expired,
    }
}

/// Whether a stored grant satisfies a call at `now`.
#[must_use]
pub fn is_effective(row: &AppPermissionRow, now: DateTime<Utc>) -> bool {
    effective_expiry(row, now) != GrantLifetime::Expired
}

/// Parameters for [`grant`] bundled to keep the signature compact.
pub struct GrantSpec<'a> {
    pub user_id: Uuid,
    pub app_id: &'a str,
    pub action_class: &'a str,
    pub scope: &'a Value,
    pub granted_via: &'a str,
    pub expires_at: Option<DateTime<Utc>>,
}

/// Inserts a new grant or refreshes the existing one for the unique
/// `(user_id, app_id, action_class)` triple. A normal class without an explicit
/// expiry stores `NULL`, which means "no expiry" (an `Always` grant effective
/// until revoked). Sensitive classes without an explicit expiry get end-of-month
/// UTC so "always" never outlives one cycle.
pub fn grant(
    conn: &mut PgConnection,
    spec: GrantSpec<'_>,
) -> Result<AppPermissionRow, String> {
    let now = Utc::now();
    let expires_at = spec.expires_at.or_else(|| {
        is_reprompt_class(spec.action_class).then(|| end_of_month_utc(now))
    });
    let new_row = AppPermissionRow {
        id: Uuid::new_v4(),
        user_id: spec.user_id,
        org_id: None,
        branch_id: None,
        app_id: spec.app_id.to_string(),
        action_class: spec.action_class.to_string(),
        scope: spec.scope.clone(),
        granted: true,
        granted_via: spec.granted_via.to_string(),
        expires_at,
        granted_at: now,
    };

    diesel::insert_into(app_permissions::table)
        .values(&new_row)
        .on_conflict((
            app_permissions::user_id,
            app_permissions::app_id,
            app_permissions::action_class,
        ))
        .do_update()
        .set((
            app_permissions::scope.eq(spec.scope),
            app_permissions::granted.eq(true),
            app_permissions::granted_via.eq(spec.granted_via),
            app_permissions::expires_at.eq(expires_at),
            app_permissions::granted_at.eq(now),
        ))
        .returning(app_permissions::all_columns)
        .get_result(conn)
        .map_err(|e| format!("grant upsert failed: {e}"))
}

/// Revokes one owned grant. Returns `true` when a row was deleted.
pub fn revoke(conn: &mut PgConnection, permission_id: Uuid, owner_user_id: Uuid) -> Result<bool, String> {
    use app_permissions::dsl;
    let deleted = diesel::delete(
        app_permissions::dsl::app_permissions
            .filter(dsl::id.eq(permission_id))
            .filter(dsl::user_id.eq(owner_user_id)),
    )
    .execute(conn)
    .map_err(|e| format!("revoke failed: {e}"))?;
    Ok(deleted > 0)
}

/// `LIKE` pattern of every virtual machine grant of one conversation: the
/// gate stores them under `app_id = "vm:<agent>:<thread>"`. A `Uuid` has no
/// `LIKE` wildcard characters, so the pattern matches that thread only.
#[must_use]
pub fn conversation_vm_app_pattern(thread_id: Uuid) -> String {
    format!("vm:%:{thread_id}")
}

/// Deletes every virtual machine grant of a conversation that was deleted,
/// for every agent. Returns how many rows went.
pub fn revoke_conversation_vm_grants(conn: &mut PgConnection, thread_id: Uuid) -> Result<usize, String> {
    use app_permissions::dsl;
    diesel::delete(
        app_permissions::dsl::app_permissions
            .filter(dsl::app_id.like(conversation_vm_app_pattern(thread_id))),
    )
    .execute(conn)
    .map_err(|e| format!("revoke conversation grants failed: {e}"))
}

/// Lists every stored grant (including expired/revoked rows) for a user.
pub fn list_for_user(conn: &mut PgConnection, user_id: Uuid) -> Result<Vec<AppPermissionRow>, String> {
    use app_permissions::dsl;
    app_permissions::dsl::app_permissions
        .filter(dsl::user_id.eq(user_id))
        .order(dsl::granted_at.desc())
        .load::<AppPermissionRow>(conn)
        .map_err(|e| format!("list grants failed: {e}"))
}

/// Returns the currently effective grant for `(user, app, class)`, honoring
/// `granted = true`, "no expiry means `Always`" and the sensitive-class cycle
/// recompute. `None` means a prompt (or denial) is required.
pub fn effective_grant(
    conn: &mut PgConnection,
    user_id: Uuid,
    app_id: &str,
    action_class: &str,
) -> Result<Option<AppPermissionRow>, String> {
    effective_grant_for(
        conn,
        user_id,
        app_id,
        action_class,
        &crate::enforce::ConsentContext::default(),
    )
}

/// Scope-aware lookup. A `run` grant only matches the same run; a `workspace`
/// or `conversation` grant only matches the same thread; a legacy empty scope
/// keeps the old always-until-expiry behavior.
pub fn effective_grant_for(
    conn: &mut PgConnection,
    user_id: Uuid,
    app_id: &str,
    action_class: &str,
    context: &crate::enforce::ConsentContext,
) -> Result<Option<AppPermissionRow>, String> {
    use app_permissions::dsl;
    let row = dsl::app_permissions
        .filter(dsl::user_id.eq(user_id))
        .filter(dsl::app_id.eq(app_id))
        .filter(dsl::action_class.eq(action_class))
        .filter(dsl::granted.eq(true))
        .first::<AppPermissionRow>(conn)
        .optional()
        .map_err(|e| format!("grant lookup failed: {e}"))?;
    let now = Utc::now();
    Ok(row.filter(|r| is_effective(r, now) && scope_allows(&r.scope, context)))
}

/// Whether a stored scope covers this call. A thread-bound kind without a
/// stored thread covers nothing (it used to cover every thread), and an
/// unknown kind covers nothing (it used to be treated as global).
#[must_use]
pub fn scope_allows(scope: &Value, context: &crate::enforce::ConsentContext) -> bool {
    let kind = scope.get("kind").and_then(Value::as_str).unwrap_or("");
    let same_thread = || match (scope.get("thread_id").and_then(Value::as_str), context.thread_id.as_deref()) {
        (Some(stored), Some(current)) => !stored.is_empty() && stored == current,
        _ => false,
    };
    match kind {
        "" | "always" => true,
        "run" => {
            let stored_run = scope.get("run_id").and_then(Value::as_str);
            let thread_ok = same_thread();
            let run_ok = match (stored_run, context.run_id.as_deref()) {
                (Some(stored), Some(current)) => stored == current,
                (None, _) => true,
                (Some(_), None) => false,
            };
            thread_ok && run_ok
        }
        "workspace" | "conversation" => same_thread(),
        _ => false,
    }
}

/// Appends one audit entry; audit failures are logged and never abort the
/// enforcement flow.
pub fn audit(
    conn: &mut PgConnection,
    permission_id: Option<Uuid>,
    user_id: Option<Uuid>,
    request: &Value,
    outcome: &str,
    decided_by: Option<Uuid>,
) {
    let row = ConsentAuditRow {
        id: Uuid::new_v4(),
        permission_id,
        user_id,
        request: request.clone(),
        outcome: outcome.to_string(),
        decided_by,
        created_at: Utc::now(),
    };
    if let Err(e) =
        diesel::insert_into(consent_audit::table).values(&row).execute(conn)
    {
        tracing::error!("consent audit insert failed: {e}");
    }
}
