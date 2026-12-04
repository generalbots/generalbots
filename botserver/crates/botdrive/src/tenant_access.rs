//! Tenant boundary for a client-supplied Drive bucket (#3172, #3173, #3174).
//!
//! The Drive API enforces its tenant boundary in `drive_handlers::resolve_bucket`:
//! a bucket named by the client is honored only when it belongs to the caller.
//! Feature crates that read objects straight from the repository (Docs, Sheets)
//! never went through that handler, so a caller could name *any* bucket and the
//! repository would use the instance credentials to read it.
//!
//! This module extracts the same decision as a reusable, DB-backed check. It is
//! deliberately storage-agnostic: it answers whether the caller may address a
//! bucket, and the caller then refuses with `403` instead of falling back to
//! reading the requested bucket.
//!
//! Allowed buckets match the Drive handler semantics:
//!
//! * the caller's personal `user-{id}` bucket;
//! * the instance default bucket (`state.bucket_name`);
//! * every `{slug}.gborg` bucket the caller belongs to through
//!   `user_organizations` or the signup-derived `crm_contacts` binding, plus
//!   the bot buckets those orgs resolve to;
//! * any bucket when the caller is a platform admin.
//!
//! The membership lookups need an identity: callers that only carry the
//! verified user id (Docs/Sheets) still get the `user_organizations` and
//! `crm_contacts` paths because the email is read from `users` when it was not
//! supplied.

use botlib::db_pool::DbPool;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, PooledConnection};
use diesel::sql_types::{BigInt, Nullable, Text, Uuid as SqlUuid};
use log::warn;
use uuid::Uuid;

use crate::user_scope;

/// Typed answer to "may this caller address this bucket?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TenantAccess {
    /// The bucket belongs to the caller's tenant (or the caller is an admin).
    Allowed,
    /// The request must be refused before the repository is touched.
    Denied,
}

impl TenantAccess {
    pub fn is_allowed(&self) -> bool {
        *self == Self::Allowed
    }
}

/// A caller asking to address one specific Drive bucket.
#[derive(Debug, Clone, Copy)]
pub struct BucketRequest<'a> {
    /// Verified user id (a UUID for platform users). It may be a non-UUID for
    /// single-user installs; those simply have no DB membership rows.
    pub user_id: &'a str,
    /// Optional email, when the handler already holds it. The helper reads it
    /// from `users` otherwise.
    pub email: Option<&'a str>,
    /// The instance default bucket (`state.bucket_name`).
    pub default_bucket: &'a str,
    /// The bucket the request names; treated as a request, never as authority.
    pub requested_bucket: &'a str,
}

impl<'a> BucketRequest<'a> {
    /// A request from an identity whose email is not known to the handler.
    pub fn new(user_id: &'a str, default_bucket: &'a str, requested_bucket: &'a str) -> Self {
        Self {
            user_id,
            email: None,
            default_bucket,
            requested_bucket,
        }
    }

    /// Supplies an already-known email (Drive handlers have it on the token).
    pub fn with_email(mut self, email: Option<&'a str>) -> Self {
        self.email = email.filter(|value| !value.trim().is_empty());
        self
    }
}

/// Decides whether `request` may address `request.requested_bucket`.
///
/// The personal and instance-default buckets are granted without a DB lookup:
/// both are derived from the caller or the install, so they are safe even when
/// the database is unreachable. Every other bucket needs a membership lookup;
/// a DB failure denies instead of guessing.
pub fn authorize(pool: &DbPool, request: BucketRequest<'_>) -> TenantAccess {
    let requested = request.requested_bucket.trim();
    if requested.is_empty() {
        return TenantAccess::Denied;
    }

    // Personal + instance buckets never need a membership check.
    let baseline = allowed_bucket_names(request.user_id, request.default_bucket, &[]);
    if tenant_allows(&baseline, requested) {
        return TenantAccess::Allowed;
    }

    let Ok(mut conn) = pool.get() else {
        warn!(
            "tenant access: denied '{}' for user {:?} (DB pool unavailable)",
            requested, request.user_id
        );
        return TenantAccess::Denied;
    };

    if platform_admin(&mut conn, request.user_id, request.email) {
        return TenantAccess::Allowed;
    }

    let email = resolve_email(&mut conn, request.user_id, request.email);
    let org_buckets = org_bucket_names(&mut conn, request.user_id, email.as_deref());
    let allowed = allowed_bucket_names(request.user_id, request.default_bucket, &org_buckets);
    if tenant_allows(&allowed, requested) {
        TenantAccess::Allowed
    } else {
        warn!(
            "tenant access: denied bucket '{}' for user {:?} (not a member)",
            requested, request.user_id
        );
        TenantAccess::Denied
    }
}

/// Every bucket name a caller is entitled to address.
///
/// Used by the Drive handlers, which need the list (not a single decision).
pub fn allowed_buckets(
    pool: &DbPool,
    user_id: &str,
    email: Option<&str>,
    default_bucket: &str,
) -> Vec<String> {
    let mut allowed = allowed_bucket_names(user_id, default_bucket, &[]);
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("tenant access: membership lookup skipped (DB pool error): {e}");
            return allowed;
        }
    };
    let email = resolve_email(&mut conn, user_id, email);
    let org_buckets = org_bucket_names(&mut conn, user_id, email.as_deref());
    for bucket in allowed_bucket_names(user_id, default_bucket, &org_buckets) {
        push_unique(&mut allowed, &bucket);
    }
    allowed
}

/// Platform-admin override: an explicit `superadmin` claim, or membership of
/// the reserved root org (`organizations.slug = 'default'`).
///
/// A plain org "admin" role stays confined to its own tenant: RBAC models org
/// admins in the global `admin` group, so broadening this check would let one
/// tenant read another's buckets.
pub fn is_platform_admin(
    pool: &DbPool,
    user_id: &str,
    email: Option<&str>,
    super_admin: bool,
) -> bool {
    if super_admin {
        return true;
    }
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("tenant access: platform-admin check skipped (DB pool error): {e}");
            return false;
        }
    };
    platform_admin(&mut conn, user_id, email)
}

/// The pure part of the decision table: an exact, non-empty bucket match.
pub fn tenant_allows(allowed: &[String], requested: &str) -> bool {
    let requested = requested.trim();
    !requested.is_empty() && allowed.iter().any(|bucket| bucket == requested)
}

/// Builds the allow-list from the identities that need no DB call.
///
/// `org_buckets` carries the `{slug}.gborg` (and per-org bot) buckets resolved
/// by the membership query; tests call this directly.
pub fn allowed_bucket_names(
    user_id: &str,
    default_bucket: &str,
    org_buckets: &[String],
) -> Vec<String> {
    let mut allowed = Vec::new();
    push_unique(&mut allowed, &user_scope::get_user_bucket(user_id));
    push_unique(&mut allowed, default_bucket);
    for bucket in org_buckets {
        push_unique(&mut allowed, bucket);
    }
    allowed
}

/// Whether `path` stays inside the caller's own `users/{owner}/` namespace.
///
/// A path that does not use the `users/` convention (an org workspace layout
/// such as `{branch}.gbai/{bot}.gbdrive/...`) is not narrowed here: the bucket
/// check already proves the caller belongs to that tenant. A path that *does*
/// name a `users/<segment>/` prefix must name the caller, so one member cannot
/// read another member's private files by path even inside a shared bucket.
pub fn path_belongs_to_owner(path: &str, owner: &str) -> bool {
    let trimmed = path.trim().trim_start_matches('/');
    let owner = owner.trim();
    if trimmed.is_empty() || owner.is_empty() {
        return trimmed.is_empty();
    }
    let Some(rest) = trimmed.strip_prefix("users/") else {
        return true;
    };
    let segment = rest.split('/').next().unwrap_or("");
    segment.eq_ignore_ascii_case(owner)
}

fn push_unique(allowed: &mut Vec<String>, bucket: &str) {
    let bucket = bucket.trim();
    if bucket.is_empty() || allowed.iter().any(|existing| existing == bucket) {
        return;
    }
    allowed.push(bucket.to_string());
}

fn resolve_email(
    conn: &mut PooledConnection<ConnectionManager<PgConnection>>,
    user_id: &str,
    supplied: Option<&str>,
) -> Option<String> {
    if let Some(email) = supplied.map(str::trim).filter(|value| !value.is_empty()) {
        return Some(email.to_string());
    }
    let uuid = parse_user_uuid(user_id)?;
    #[derive(diesel::QueryableByName)]
    struct EmailRow {
        #[diesel(sql_type = Nullable<Text>)]
        email: Option<String>,
    }
    diesel::sql_query("SELECT u.email AS email FROM users u WHERE u.id = $1")
        .bind::<SqlUuid, _>(uuid)
        .get_result::<EmailRow>(conn)
        .optional()
        .ok()
        .flatten()
        .and_then(|row| row.email)
        .filter(|email| !email.trim().is_empty())
}

fn platform_admin(
    conn: &mut PooledConnection<ConnectionManager<PgConnection>>,
    user_id: &str,
    email: Option<&str>,
) -> bool {
    let uuid = parse_user_uuid(user_id);
    let email = email.map(str::trim).filter(|value| !value.is_empty());
    if uuid.is_none() && email.is_none() {
        return false;
    }
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        count: i64,
    }
    diesel::sql_query(
        "SELECT COUNT(*) AS count FROM user_organizations uo \
         JOIN organizations o ON o.org_id = uo.org_id \
         JOIN users u ON u.id = uo.user_id \
         WHERE o.slug = 'default' \
           AND (uo.user_id = $1 OR lower(u.email) = lower($2))",
    )
    .bind::<Nullable<SqlUuid>, _>(uuid)
    .bind::<Nullable<Text>, _>(email)
    .get_result::<CountRow>(conn)
    .map(|row| row.count > 0)
    .unwrap_or(false)
}

fn org_bucket_names(
    conn: &mut PooledConnection<ConnectionManager<PgConnection>>,
    user_id: &str,
    email: Option<&str>,
) -> Vec<String> {
    let mut buckets = Vec::new();
    for row in org_memberships(conn, user_id, email) {
        // Org workspace bucket: `{tenant}.gborg`. The legacy `-org` suffix is a
        // DB alias and never part of the physical bucket name.
        push_unique(
            &mut buckets,
            &botbasic_core::utils::org_drive_bucket(&row.slug),
        );
        let bot_rows: Result<Vec<BotName>, _> =
            diesel::sql_query("SELECT b.name AS name FROM bots b WHERE b.org_id = $1::uuid")
                .bind::<Text, _>(&row.org_id)
                .load(conn);
        match bot_rows {
            Ok(bots) => {
                for bot in bots {
                    let bucket =
                        botbasic_core::utils::bot_drive_location_for_name(conn, &bot.name).bucket;
                    push_unique(&mut buckets, &bucket);
                }
            }
            Err(e) => warn!(
                "tenant access: bot bucket lookup failed for org {}: {e}",
                row.org_id
            ),
        }
    }
    buckets
}

fn org_memberships(
    conn: &mut PooledConnection<ConnectionManager<PgConnection>>,
    user_id: &str,
    email: Option<&str>,
) -> Vec<OrgRow> {
    let uuid = parse_user_uuid(user_id);
    let email = email.map(str::trim).filter(|value| !value.is_empty());
    if uuid.is_none() && email.is_none() {
        return Vec::new();
    }
    let rows: Result<Vec<OrgRow>, _> = diesel::sql_query(
        "SELECT o.slug AS slug, o.org_id::text AS org_id FROM user_organizations uo \
         JOIN organizations o ON o.org_id = uo.org_id \
         WHERE uo.user_id = $1 \
         UNION \
         SELECT o.slug AS slug, o.org_id::text AS org_id FROM crm_contacts c \
         JOIN branches br ON br.id = c.branch_id \
         JOIN organizations o ON o.org_id = br.org_id \
         WHERE lower(c.email) = lower($2)",
    )
    .bind::<Nullable<SqlUuid>, _>(uuid)
    .bind::<Nullable<Text>, _>(email)
    .load(conn);
    match rows {
        Ok(rows) => rows,
        Err(e) => {
            warn!("tenant access: membership lookup failed for user {user_id}: {e}");
            Vec::new()
        }
    }
}

fn parse_user_uuid(user_id: &str) -> Option<Uuid> {
    Uuid::parse_str(user_id.trim()).ok()
}

#[derive(Debug, diesel::QueryableByName)]
struct OrgRow {
    #[diesel(sql_type = Text)]
    slug: String,
    #[diesel(sql_type = Text)]
    org_id: String,
}

#[derive(Debug, diesel::QueryableByName)]
struct BotName {
    #[diesel(sql_type = Text)]
    name: String,
}

#[cfg(test)]
#[path = "tenant_access_tests.rs"]
mod tests;
