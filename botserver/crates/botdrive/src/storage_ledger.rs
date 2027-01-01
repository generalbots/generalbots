//! Authoritative per-organization Drive storage ledger (#4646).
//!
//! The plan catalog in `botbilling::storage` decides the byte cap from the
//! persisted subscription (`billing_recurring`); `storage_quotas` stores one
//! locked row per organization with committed usage plus in-flight
//! reservations. Every write path reserves bytes before touching the object
//! store, commits on success and aborts on failure; delete/trash paths release
//! committed bytes. The reconciliation job repairs existing rows and fills
//! `drive_files.file_size` from object-store metadata.

use std::collections::HashMap;

use botbilling::storage::{evaluate_storage_reservation, storage_limit_for_plan, StorageReservationOutcome};
use botbilling::LimitValue;
use botlib::db_pool::DbPool;
use botlib::traits::DriveRepository;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::{DateTime, Utc};
use diesel::connection::Connection;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use log::warn;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct StorageScope {
    pub org_id: Uuid,
    pub branch_id: Option<Uuid>,
    pub plan_id: String,
    pub limit: LimitValue,
}

impl StorageScope {
    pub fn limit_bytes(&self) -> Option<u64> {
        self.limit.value()
    }

    pub fn is_unlimited(&self) -> bool {
        self.limit.is_unlimited()
    }
}

#[derive(Debug, Clone)]
pub struct OrgStorageUsage {
    pub org_id: Uuid,
    pub plan_id: String,
    pub used_bytes: u64,
    pub reserved_bytes: u64,
    pub limit_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
    pub percentage_used: f64,
    pub unlimited: bool,
    pub last_calculated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct StorageReservation {
    pub scope: StorageScope,
    pub reserved_bytes: u64,
    pub net_bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageQuotaError {
    Exceeded {
        plan_id: String,
        used_bytes: u64,
        reserved_bytes: u64,
        limit_bytes: u64,
        requested_bytes: u64,
    },
    Unavailable(String),
    ScopeUnavailable(String),
}

impl std::fmt::Display for StorageQuotaError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exceeded {
                plan_id,
                used_bytes,
                reserved_bytes,
                limit_bytes,
                requested_bytes,
            } => formatter.write_str(&format!(
                "storage quota exceeded for plan {plan_id}: used {used_bytes}, reserved {reserved_bytes}, limit {limit_bytes}, requested {requested_bytes}"
            )),
            Self::Unavailable(detail) => formatter.write_str(detail),
            Self::ScopeUnavailable(detail) => formatter.write_str(detail),
        }
    }
}

impl std::error::Error for StorageQuotaError {}

impl From<diesel::result::Error> for StorageQuotaError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Unavailable(error.to_string())
    }
}

#[derive(diesel::QueryableByName)]
struct SubscriptionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    branch_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    plan_key: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = BigInt)]
    amount_minor: i64,
}

#[derive(diesel::QueryableByName)]
struct OrgIdRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct BranchScopeRow {
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct LedgerTotalsRow {
    #[diesel(sql_type = BigInt)]
    used_bytes: i64,
    #[diesel(sql_type = BigInt)]
    reserved_bytes: i64,
}

#[derive(diesel::QueryableByName)]
struct LedgerUsageRow {
    #[diesel(sql_type = Nullable<Text>)]
    plan_id: Option<String>,
    #[diesel(sql_type = BigInt)]
    quota_bytes: i64,
    #[diesel(sql_type = Bool)]
    unlimited: bool,
    #[diesel(sql_type = BigInt)]
    used_bytes: i64,
    #[diesel(sql_type = BigInt)]
    reserved_bytes: i64,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_calculated_at: Option<DateTime<Utc>>,
}

/// Extract the DB lookup identity from an authenticated principal.
pub fn user_identity(user: Option<&AuthenticatedUser>) -> (Option<String>, Option<String>) {
    match user {
        Some(user) => {
            let id = if user.user_id.is_nil() {
                None
            } else {
                Some(user.user_id.to_string())
            };
            let email = user
                .email
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty() && *value != "session-user")
                .map(str::to_string);
            (id, email)
        }
        None => (None, None),
    }
}

/// Pure contract-limit selection shared by the DB resolver and unit tests.
/// A pinned partner policy wins over the platform catalog; otherwise the
/// explicit contract plan key is resolved through the catalog.
fn resolve_storage_limit_for_contract(
    partner: Option<&botbilling::partner_quota::ResolvedQuotaPolicy>,
    plan_key: Option<&str>,
    description: Option<&str>,
    amount_minor: i64,
) -> Result<(String, LimitValue), StorageQuotaError> {
    if let Some(pin) = partner {
        return Ok((pin.plan_id.clone(), pin.storage_limit()));
    }
    let plan_id = botbilling::entitlements::resolve_plan_key_for_contract(
        plan_key,
        description,
        amount_minor,
    )
    .map_err(|error| StorageQuotaError::Unavailable(error.to_string()))?;
    Ok(storage_limit_for_plan(Some(&plan_id)))
}

fn resolve_subscription_limit(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
) -> Result<(String, LimitValue), StorageQuotaError> {
    let row = diesel::sql_query(
        "SELECT br.id AS id, br.branch_id AS branch_id, br.plan_key AS plan_key, \
                br.description AS description, \
                COALESCE(br.amount, 0)::bigint AS amount_minor \
         FROM billing_recurring br \
         LEFT JOIN branches b ON b.id = br.branch_id \
         WHERE br.status IN ('active', 'trialing') \
           AND (br.org_id = $1 OR ($2::uuid IS NOT NULL AND b.org_id = $1)) \
         ORDER BY CASE WHEN br.branch_id = $2 THEN 0 WHEN br.branch_id IS NULL THEN 1 ELSE 2 END, \
                  br.created_at DESC \
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .get_result::<SubscriptionRow>(conn)
    .optional()?;
    let Some(row) = row else {
        // Missing subscription fails closed to the Free tier.
        return Ok(storage_limit_for_plan(Some("free")));
    };
    let input = botbilling::partner_quota::ContractResolutionInput {
        contract_id: row.id,
        plan_key: row.plan_key.clone(),
        org_id,
        // When the caller requested a branch, verify the pin against that
        // branch so a neighbor contract cannot leak its pinned policy.
        branch_id: branch_id.or(row.branch_id),
    };
    let partner = botbilling::partner_quota::resolve_partner_contract_with_conn(conn, &input)
        .map_err(|error| StorageQuotaError::Unavailable(error.to_string()))?;
    resolve_storage_limit_for_contract(
        partner.as_ref(),
        row.plan_key.as_deref(),
        row.description.as_deref(),
        row.amount_minor,
    )
}

fn scope_for_ids(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
) -> Result<StorageScope, StorageQuotaError> {
    let (plan_id, limit) = resolve_subscription_limit(conn, org_id, branch_id)?;
    Ok(StorageScope {
        org_id,
        branch_id,
        plan_id,
        limit,
    })
}

fn scope_for_branch_id(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<StorageScope, StorageQuotaError> {
    let row = diesel::sql_query("SELECT id AS branch_id, org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<BranchScopeRow>(conn)
        .optional()?
        .ok_or_else(|| {
            StorageQuotaError::ScopeUnavailable(format!("branch {branch_id} is not bound to an organization"))
        })?;
    scope_for_ids(conn, row.org_id, Some(row.branch_id))
}

fn branch_slug_from_key(key: &str) -> Option<String> {
    let trimmed = key.trim_start_matches('/');
    let index = trimmed.find(".gbai/")?;
    let slug = &trimmed[..index];
    if slug.is_empty() || slug.contains('/') {
        None
    } else {
        Some(slug.to_string())
    }
}

fn scope_for_org_bucket(
    conn: &mut PgConnection,
    bucket: &str,
    key: &str,
) -> Result<StorageScope, StorageQuotaError> {
    let tenant_slug = bucket.strip_suffix(".gborg").unwrap_or(bucket);
    if tenant_slug.is_empty() {
        return Err(StorageQuotaError::ScopeUnavailable(format!(
            "bucket '{bucket}' has no tenant slug"
        )));
    }
    let alias = format!("{tenant_slug}-org");
    let org = diesel::sql_query(
        "SELECT org_id FROM organizations \
         WHERE slug = $1 OR slug = $2 \
         ORDER BY CASE WHEN slug = $1 THEN 0 ELSE 1 END \
         LIMIT 1",
    )
    .bind::<Text, _>(tenant_slug)
    .bind::<Text, _>(&alias)
    .get_result::<OrgIdRow>(conn)
    .optional()?
    .ok_or_else(|| {
        StorageQuotaError::ScopeUnavailable(format!(
            "organization for bucket '{bucket}' was not found"
        ))
    })?;
    let branch_id = match branch_slug_from_key(key) {
        Some(slug) => diesel::sql_query(
            "SELECT id AS branch_id, org_id FROM branches \
             WHERE org_id = $1 AND slug = $2 \
             LIMIT 1",
        )
        .bind::<SqlUuid, _>(org.org_id)
        .bind::<Text, _>(slug)
        .get_result::<BranchScopeRow>(conn)
        .optional()?
        .map(|row| row.branch_id),
        None => None,
    };
    scope_for_ids(conn, org.org_id, branch_id)
}

fn scope_for_bot_bucket(
    conn: &mut PgConnection,
    bucket: &str,
) -> Result<Option<StorageScope>, StorageQuotaError> {
    let bot_name = match bucket.strip_suffix(".gbai") {
        Some(name) if !name.is_empty() => name,
        _ => return Ok(None),
    };
    let row = diesel::sql_query(
        "SELECT br.id AS branch_id, br.org_id AS org_id \
         FROM bots b JOIN branches br ON br.id = b.branch_id \
         WHERE b.name = $1 OR b.slug = $1 \
         ORDER BY CASE WHEN b.name = $1 THEN 0 ELSE 1 END \
         LIMIT 1",
    )
    .bind::<Text, _>(bot_name)
    .get_result::<BranchScopeRow>(conn)
    .optional()?;
    match row {
        Some(row) => Ok(Some(scope_for_ids(
            conn,
            row.org_id,
            Some(row.branch_id),
        )?)),
        None => Ok(None),
    }
}

fn scope_for_user_binding(
    conn: &mut PgConnection,
    user_id: Option<&str>,
    email: Option<&str>,
) -> Result<Option<StorageScope>, StorageQuotaError> {
    if let Some(uuid) = user_id.and_then(|value| Uuid::parse_str(value.trim()).ok()) {
        let row = diesel::sql_query(
            "SELECT b.id AS branch_id, b.org_id AS org_id \
             FROM user_organizations uo \
             JOIN branches b ON b.org_id = uo.org_id AND b.is_active = true \
             WHERE uo.user_id = $1 \
             ORDER BY uo.is_default DESC, b.created_at ASC \
             LIMIT 1",
        )
        .bind::<SqlUuid, _>(uuid)
        .get_result::<BranchScopeRow>(conn)
        .optional()?;
        if let Some(row) = row {
            return Ok(Some(scope_for_ids(
                conn,
                row.org_id,
                Some(row.branch_id),
            )?));
        }
    }
    if let Some(email) = email.filter(|value| !value.trim().is_empty()) {
        let row = diesel::sql_query(
            "SELECT b.id AS branch_id, b.org_id AS org_id \
             FROM xrm_contacts c JOIN branches b ON b.id = c.branch_id \
             WHERE lower(c.email) = lower($1) \
             LIMIT 1",
        )
        .bind::<Text, _>(email)
        .get_result::<BranchScopeRow>(conn)
        .optional()?;
        if let Some(row) = row {
            return Ok(Some(scope_for_ids(
                conn,
                row.org_id,
                Some(row.branch_id),
            )?));
        }
        let row = diesel::sql_query(
            "SELECT b.id AS branch_id, b.org_id AS org_id \
             FROM users u \
             JOIN user_organizations uo ON uo.user_id = u.id \
             JOIN branches b ON b.org_id = uo.org_id AND b.is_active = true \
             WHERE lower(u.email) = lower($1) \
             ORDER BY uo.is_default DESC, b.created_at ASC \
             LIMIT 1",
        )
        .bind::<Text, _>(email)
        .get_result::<BranchScopeRow>(conn)
        .optional()?;
        if let Some(row) = row {
            return Ok(Some(scope_for_ids(
                conn,
                row.org_id,
                Some(row.branch_id),
            )?));
        }
    }
    Ok(None)
}

fn resolve_scope(
    conn: &mut PgConnection,
    bucket: &str,
    key: &str,
    user_id: Option<&str>,
    email: Option<&str>,
    branch_hint: Option<Uuid>,
) -> Result<StorageScope, StorageQuotaError> {
    if let Some(branch_id) = branch_hint.filter(|id| !id.is_nil()) {
        return scope_for_branch_id(conn, branch_id);
    }
    let bucket = bucket.trim();
    if bucket.ends_with(".gborg") {
        return scope_for_org_bucket(conn, bucket, key);
    }
    if let Some(scope) = scope_for_bot_bucket(conn, bucket)? {
        return Ok(scope);
    }
    if let Some(scope) = scope_for_user_binding(conn, user_id, email)? {
        return Ok(scope);
    }
    Err(StorageQuotaError::ScopeUnavailable(format!(
        "no organization/branch scope for bucket '{bucket}'"
    )))
}

/// Resolve the organization scope for an arbitrary bucket/key write.
pub fn resolve_scope_for_key(
    pool: &DbPool,
    bucket: &str,
    key: &str,
    user_id: Option<&str>,
    email: Option<&str>,
    branch_hint: Option<Uuid>,
) -> Result<StorageScope, StorageQuotaError> {
    let mut conn = pool
        .get()
        .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
    resolve_scope(&mut conn, bucket, key, user_id, email, branch_hint)
}

/// Release committed bytes from an already-resolved organization scope.
pub fn release_bytes_for_scope(
    pool: &DbPool,
    scope: &StorageScope,
    bytes: u64,
) -> Result<(), StorageQuotaError> {
    if bytes == 0 {
        return Ok(());
    }
    let mut conn = pool
        .get()
        .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
    diesel::sql_query(
        "UPDATE storage_quotas \
         SET used_bytes = GREATEST(used_bytes - $2, 0), updated_at = NOW() \
         WHERE org_id = $1",
    )
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<BigInt, _>(bytes.min(i64::MAX as u64) as i64)
    .execute(&mut conn)?;
    Ok(())
}

/// Resolve the caller's primary organization scope (used by quota API).
pub fn resolve_scope_for_user(
    pool: &DbPool,
    user_id: Option<&str>,
    email: Option<&str>,
) -> Result<StorageScope, StorageQuotaError> {
    let mut conn = pool
        .get()
        .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
    scope_for_user_binding(&mut conn, user_id, email)?
        .ok_or_else(|| StorageQuotaError::ScopeUnavailable("no organization binding for caller".to_string()))
}

fn ensure_ledger_row(
    conn: &mut PgConnection,
    scope: &StorageScope,
) -> Result<(), StorageQuotaError> {
    let quota_bytes = scope.limit_bytes().unwrap_or(0).min(i64::MAX as u64) as i64;
    diesel::sql_query(
        "INSERT INTO storage_quotas \
            (org_id, branch_id, plan_id, quota_bytes, unlimited, used_bytes, reserved_bytes, \
             warning_threshold_percent, last_calculated_at, updated_at) \
         SELECT $1, $2, $3, $4, $5, \
                COALESCE(SUM(GREATEST(COALESCE(df.file_size, 0), 0)), 0)::bigint, \
                0, 90, NOW(), NOW() \
         FROM drive_files df \
         JOIN branches b ON b.id = df.branch_id \
         WHERE b.org_id = $1 AND COALESCE(df.file_path, '') NOT LIKE '.trash/%' \
         ON CONFLICT (org_id) WHERE org_id IS NOT NULL DO UPDATE SET \
            branch_id = COALESCE(EXCLUDED.branch_id, storage_quotas.branch_id), \
            plan_id = EXCLUDED.plan_id, \
            quota_bytes = EXCLUDED.quota_bytes, \
            unlimited = EXCLUDED.unlimited, \
            updated_at = NOW()",
    )
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<Nullable<SqlUuid>, _>(scope.branch_id)
    .bind::<Text, _>(&scope.plan_id)
    .bind::<BigInt, _>(quota_bytes)
    .bind::<Bool, _>(scope.is_unlimited())
    .execute(conn)?;
    Ok(())
}

fn lock_totals(
    conn: &mut PgConnection,
    org_id: Uuid,
) -> Result<(u64, u64), StorageQuotaError> {
    let row = diesel::sql_query(
        "SELECT used_bytes, reserved_bytes FROM storage_quotas \
         WHERE org_id = $1 FOR UPDATE",
    )
    .bind::<SqlUuid, _>(org_id)
    .get_result::<LedgerTotalsRow>(conn)
    .optional()?;
    require_ledger_totals(row.map(|row| (row.used_bytes, row.reserved_bytes)))
}

/// Missing usage is a hard failure, never an implicit zero/unlimited ledger.
pub fn require_ledger_totals(
    row: Option<(i64, i64)>,
) -> Result<(u64, u64), StorageQuotaError> {
    let (used, reserved) = row.ok_or_else(|| {
        StorageQuotaError::Unavailable(
            "storage usage ledger row is missing; refusing write (fail closed)".to_string(),
        )
    })?;
    Ok((used.max(0) as u64, reserved.max(0) as u64))
}

/// Atomically reserve bytes for `net_bytes` (positive creates/replacements).
/// Negative net changes (shrinking overwrite) need no reservation and only
/// release committed bytes on commit.
pub fn reserve_for_scope(
    pool: &DbPool,
    scope: &StorageScope,
    net_bytes: i64,
) -> Result<StorageReservation, StorageQuotaError> {
    let mut conn = pool
        .get()
        .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
    let requested = net_bytes.max(0) as u64;
    conn.transaction::<StorageReservation, StorageQuotaError, _>(|conn| {
        ensure_ledger_row(conn, scope)?;
        let (used_bytes, reserved_bytes) = lock_totals(conn, scope.org_id)?;
        if requested > 0 {
            match evaluate_storage_reservation(used_bytes, reserved_bytes, requested, scope.limit)
            {
                StorageReservationOutcome::Allowed { .. } => {
                    diesel::sql_query(
                        "UPDATE storage_quotas \
                         SET reserved_bytes = reserved_bytes + $2, updated_at = NOW() \
                         WHERE org_id = $1",
                    )
                    .bind::<SqlUuid, _>(scope.org_id)
                    .bind::<BigInt, _>(requested.min(i64::MAX as u64) as i64)
                    .execute(conn)?;
                }
                StorageReservationOutcome::Exceeded { limit_bytes, .. } => {
                    return Err(StorageQuotaError::Exceeded {
                        plan_id: scope.plan_id.clone(),
                        used_bytes,
                        reserved_bytes,
                        limit_bytes,
                        requested_bytes: requested,
                    });
                }
            }
        }
        Ok(StorageReservation {
            scope: scope.clone(),
            reserved_bytes: requested,
            net_bytes,
        })
    })
}

fn net_delta(new_size: u64, old_size: u64) -> i64 {
    if new_size >= old_size {
        (new_size - old_size).min(i64::MAX as u64) as i64
    } else {
        -((old_size - new_size).min(i64::MAX as u64) as i64)
    }
}

/// Resolve scope and reserve the net change for a write to `bucket/key`.
pub fn reserve_write(
    pool: &DbPool,
    bucket: &str,
    key: &str,
    user_id: Option<&str>,
    email: Option<&str>,
    branch_hint: Option<Uuid>,
    new_size: u64,
    old_size: u64,
) -> Result<StorageReservation, StorageQuotaError> {
    let scope = {
        let mut conn = pool
            .get()
            .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
        resolve_scope(
            &mut conn,
            bucket,
            key,
            user_id,
            email,
            branch_hint,
        )?
    };
    reserve_for_scope(pool, &scope, net_delta(new_size, old_size))
}

/// Background imports already know their branch; resolve the organization
/// from that binding.
pub fn reserve_write_for_branch(
    pool: &DbPool,
    branch_id: Uuid,
    bucket: &str,
    key: &str,
    new_size: u64,
    old_size: u64,
) -> Result<StorageReservation, StorageQuotaError> {
    reserve_write(
        pool,
        bucket,
        key,
        None,
        None,
        Some(branch_id),
        new_size,
        old_size,
    )
}

/// Commit a successful write: move the reservation into committed usage and
/// apply the net size delta (which may release bytes on a shrinking replace).
pub fn commit_reservation(
    pool: &DbPool,
    reservation: &StorageReservation,
) -> Result<(), StorageQuotaError> {
    let mut conn = pool
        .get()
        .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
    let reserved = reservation.reserved_bytes.min(i64::MAX as u64) as i64;
    if reservation.net_bytes >= 0 {
        diesel::sql_query(
            "UPDATE storage_quotas \
             SET used_bytes = used_bytes + $2, \
                 reserved_bytes = GREATEST(reserved_bytes - $3, 0), \
                 updated_at = NOW() \
             WHERE org_id = $1",
        )
        .bind::<SqlUuid, _>(reservation.scope.org_id)
        .bind::<BigInt, _>(reservation.net_bytes)
        .bind::<BigInt, _>(reserved)
        .execute(&mut conn)?;
    } else {
        let release = reservation.net_bytes.unsigned_abs().min(i64::MAX as u64) as i64;
        diesel::sql_query(
            "UPDATE storage_quotas \
             SET used_bytes = GREATEST(used_bytes - $2, 0), \
                 reserved_bytes = GREATEST(reserved_bytes - $3, 0), \
                 updated_at = NOW() \
             WHERE org_id = $1",
        )
        .bind::<SqlUuid, _>(reservation.scope.org_id)
        .bind::<BigInt, _>(release)
        .bind::<BigInt, _>(reserved)
        .execute(&mut conn)?;
    }
    Ok(())
}

/// Release an in-flight reservation without changing committed usage.
pub fn abort_reservation(
    pool: &DbPool,
    reservation: &StorageReservation,
) -> Result<(), StorageQuotaError> {
    let mut conn = pool
        .get()
        .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
    let reserved = reservation.reserved_bytes.min(i64::MAX as u64) as i64;
    diesel::sql_query(
        "UPDATE storage_quotas \
         SET reserved_bytes = GREATEST(reserved_bytes - $2, 0), updated_at = NOW() \
         WHERE org_id = $1",
    )
    .bind::<SqlUuid, _>(reservation.scope.org_id)
    .bind::<BigInt, _>(reserved)
    .execute(&mut conn)?;
    Ok(())
}

/// Release committed bytes after a delete/trash operation.
pub fn release_bytes_for_key(
    pool: &DbPool,
    bucket: &str,
    key: &str,
    user_id: Option<&str>,
    email: Option<&str>,
    branch_hint: Option<Uuid>,
    bytes: u64,
) -> Result<(), StorageQuotaError> {
    if bytes == 0 {
        return Ok(());
    }
    let mut conn = pool
        .get()
        .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
    let scope = resolve_scope(&mut conn, bucket, key, user_id, email, branch_hint)?;
    diesel::sql_query(
        "UPDATE storage_quotas \
         SET used_bytes = GREATEST(used_bytes - $2, 0), updated_at = NOW() \
         WHERE org_id = $1",
    )
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<BigInt, _>(bytes.min(i64::MAX as u64) as i64)
    .execute(&mut conn)?;
    Ok(())
}

/// Read the authoritative organization ledger row, deriving a missing row
/// from `drive_files` first. Any DB failure is an error (fail closed).
pub fn org_usage(pool: &DbPool, scope: &StorageScope) -> Result<OrgStorageUsage, StorageQuotaError> {
    let mut conn = pool
        .get()
        .map_err(|e| StorageQuotaError::Unavailable(format!("db pool: {e}")))?;
    conn.transaction::<OrgStorageUsage, StorageQuotaError, _>(|conn| {
        ensure_ledger_row(conn, scope)?;
        let row = diesel::sql_query(
            "SELECT plan_id, quota_bytes, unlimited, used_bytes, reserved_bytes, last_calculated_at \
             FROM storage_quotas WHERE org_id = $1",
        )
        .bind::<SqlUuid, _>(scope.org_id)
        .get_result::<LedgerUsageRow>(conn)
        .optional()?
        .ok_or_else(|| {
            StorageQuotaError::Unavailable(
                "storage usage ledger row is missing (fail closed)".to_string(),
            )
        })?;
        let used_bytes = row.used_bytes.max(0) as u64;
        let reserved_bytes = row.reserved_bytes.max(0) as u64;
        let unlimited = row.unlimited;
        let limit_bytes = if unlimited {
            None
        } else {
            Some(row.quota_bytes.max(0) as u64)
        };
        let occupied = used_bytes.saturating_add(reserved_bytes);
        let available_bytes = limit_bytes.map(|limit| limit.saturating_sub(occupied));
        let percentage_used = match limit_bytes {
            Some(limit) if limit > 0 => (occupied as f64 / limit as f64) * 100.0,
            _ => 0.0,
        };
        Ok(OrgStorageUsage {
            org_id: scope.org_id,
            plan_id: row.plan_id.unwrap_or_else(|| scope.plan_id.clone()),
            used_bytes,
            reserved_bytes,
            limit_bytes,
            available_bytes,
            percentage_used,
            unlimited,
            last_calculated_at: row.last_calculated_at,
        })
    })
}

/// Map a quota failure to the documented fail-closed HTTP response. Over-cap
/// writes answer 507 with current usage and plan limit in the body; missing
/// ledger/scope data answers 503 and never falls back to unlimited.
pub fn quota_error_response(
    error: StorageQuotaError,
) -> (axum::http::StatusCode, axum::Json<serde_json::Value>) {
    match error {
        StorageQuotaError::Exceeded {
            plan_id,
            used_bytes,
            reserved_bytes,
            limit_bytes,
            requested_bytes,
        } => {
            warn!(
                "drive storage quota exceeded: plan={} used={} reserved={} limit={} requested={}",
                plan_id, used_bytes, reserved_bytes, limit_bytes, requested_bytes
            );
            (
                axum::http::StatusCode::INSUFFICIENT_STORAGE,
                axum::Json(serde_json::json!({
                    "error": "storage_quota_exceeded",
                    "message": format!(
                        "Storage quota exceeded for plan '{plan_id}': {used_bytes} bytes used, {requested_bytes} bytes requested, limit {limit_bytes} bytes."
                    ),
                    "plan_id": plan_id,
                    "used_bytes": used_bytes,
                    "reserved_bytes": reserved_bytes,
                    "limit_bytes": limit_bytes,
                    "requested_bytes": requested_bytes,
                    "current_usage_bytes": used_bytes.saturating_add(reserved_bytes),
                    "plan_limit_bytes": limit_bytes,
                    "upgrade_required": true,
                })),
            )
        }
        StorageQuotaError::Unavailable(detail) => {
            warn!("drive storage quota unavailable (fail closed): {detail}");
            (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                axum::Json(serde_json::json!({
                    "error": "storage_quota_unavailable",
                    "message": "Storage quota could not be verified; the write was refused.",
                    "fail_closed": true,
                })),
            )
        }
        StorageQuotaError::ScopeUnavailable(detail) => {
            warn!("drive storage scope unavailable (fail closed): {detail}");
            (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                axum::Json(serde_json::json!({
                    "error": "storage_quota_unavailable",
                    "message": "The organization for this storage target could not be resolved; the write was refused.",
                    "fail_closed": true,
                })),
            )
        }
    }
}

/// Best-effort commit helper for handlers: a ledger update failure is logged
/// and repaired by reconciliation, but never turns a stored write into a 500.
pub fn commit_write_best_effort(pool: &DbPool, reservation: &StorageReservation) {
    if let Err(error) = commit_reservation(pool, reservation) {
        warn!("drive storage ledger commit failed (will reconcile): {error}");
    }
}

pub fn abort_write_best_effort(pool: &DbPool, reservation: &StorageReservation) {
    if let Err(error) = abort_reservation(pool, reservation) {
        warn!("drive storage ledger abort failed: {error}");
    }
}

#[derive(diesel::QueryableByName)]
struct ReconcileOrgRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = Text)]
    slug: String,
}

#[derive(diesel::QueryableByName)]
struct ReconcileFileRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    file_path: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    path: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    file_size: Option<i64>,
}

fn suffix_index(objects: &[botlib::traits::DriveObjectInfo]) -> HashMap<String, u64> {
    let mut index = HashMap::new();
    for object in objects {
        let key = object.key.trim_start_matches('/');
        if key.is_empty() || key.ends_with('/') || key.starts_with(".trash/") {
            continue;
        }
        let mut rest = key;
        index.insert(rest.to_string(), object.size);
        if let Some((first, relative)) = key.split_once('/') {
            if first.ends_with(".gbai") {
                if let Some(dot) = relative.find(".gb") {
                    let bot = &relative[..dot];
                    if !bot.is_empty() && !bot.contains('/') {
                        index
                            .entry(format!("{bot}.gbai/{relative}"))
                            .or_insert(object.size);
                    }
                }
            }
        }
        while let Some((_, tail)) = rest.split_once('/') {
            if tail.is_empty() {
                break;
            }
            index.entry(tail.to_string()).or_insert(object.size);
            rest = tail;
        }
    }
    index
}

/// Reconcile every organization's ledger from the object store (preferred
/// when a `.gborg` bucket lists) or `drive_files`, and fill missing/zero
/// `drive_files.file_size` values from the same listing. Safe to run on boot
/// and periodically; errors are returned as a summary string for the caller
/// to log.
pub async fn reconcile_storage_ledgers(
    drive: Option<&std::sync::Arc<dyn DriveRepository>>,
    pool: &DbPool,
) -> Result<usize, String> {
    let orgs: Vec<ReconcileOrgRow> = {
        let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
        diesel::sql_query("SELECT org_id, slug FROM organizations ORDER BY created_at ASC")
            .load::<ReconcileOrgRow>(&mut conn)
            .map_err(|e| format!("list organizations: {e}"))?
    };
    let mut reconciled = 0usize;
    for org in orgs {
        let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
        let scope = scope_for_ids(&mut conn, org.org_id, None)
            .map_err(|e| format!("scope for org {}: {e}", org.slug))?;
        let files: Vec<ReconcileFileRow> = diesel::sql_query(
            "SELECT df.id, df.file_path, df.path, df.file_size \
             FROM drive_files df JOIN branches b ON b.id = df.branch_id \
             WHERE b.org_id = $1 AND COALESCE(df.file_path, '') NOT LIKE '.trash/%'",
        )
        .bind::<SqlUuid, _>(org.org_id)
        .load::<ReconcileFileRow>(&mut conn)
        .map_err(|e| format!("list drive_files for org {}: {e}", org.slug))?;
        let db_total = files
            .iter()
            .fold(0u64, |acc, row| {
                acc.saturating_add(row.file_size.unwrap_or(0).max(0) as u64)
            });
        drop(conn);

        let mut object_total: Option<u64> = None;
        let mut object_index: Option<HashMap<String, u64>> = None;
        if let Some(drive) = drive {
            let tenant = org.slug.strip_suffix("-org").unwrap_or(&org.slug);
            let mut candidates = vec![format!("{tenant}.gborg")];
            let alias = format!("{}.gborg", org.slug);
            if !candidates.iter().any(|c| c == &alias) {
                candidates.push(alias);
            }
            for bucket in candidates {
                if let Ok(objects) = drive.list_objects_with_metadata(&bucket, None).await {
                    let total = objects
                        .iter()
                        .filter(|object| {
                            !object.key.starts_with(".trash/") && !object.key.ends_with('/')
                        })
                        .fold(0u64, |acc, object| acc.saturating_add(object.size));
                    object_index = Some(suffix_index(&objects));
                    object_total = Some(total);
                    break;
                }
            }
        }

        // Update file_size rows from object metadata when the listing worked.
        if let Some(index) = &object_index {
            let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
            for row in &files {
                let known = row.file_path.as_deref().and_then(|p| index.get(p).copied()).or_else(
                    || row.path.as_deref().and_then(|p| index.get(p).copied()),
                );
                let Some(size) = known else { continue };
                if row.file_size == Some(size as i64) {
                    continue;
                }
                if let Err(error) = diesel::sql_query(
                    "UPDATE drive_files SET file_size = $2, updated_at = NOW() WHERE id = $1",
                )
                .bind::<SqlUuid, _>(row.id)
                .bind::<BigInt, _>(size.min(i64::MAX as u64) as i64)
                .execute(&mut conn)
                {
                    warn!("storage reconcile: file_size update failed for {}: {error}", row.id);
                }
            }
        }

        let used_bytes = match object_total {
            Some(total) => total.max(db_total),
            None => db_total,
        };
        let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
        let quota_bytes = scope.limit_bytes().unwrap_or(0).min(i64::MAX as u64) as i64;
        diesel::sql_query(
            "INSERT INTO storage_quotas \
                (org_id, branch_id, plan_id, quota_bytes, unlimited, used_bytes, reserved_bytes, \
                 warning_threshold_percent, last_calculated_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, 0, 90, NOW(), NOW()) \
             ON CONFLICT (org_id) WHERE org_id IS NOT NULL DO UPDATE SET \
                plan_id = EXCLUDED.plan_id, \
                quota_bytes = EXCLUDED.quota_bytes, \
                unlimited = EXCLUDED.unlimited, \
                used_bytes = EXCLUDED.used_bytes, \
                last_calculated_at = NOW(), \
                updated_at = NOW()",
        )
        .bind::<SqlUuid, _>(org.org_id)
        .bind::<Nullable<SqlUuid>, _>(scope.branch_id)
        .bind::<Text, _>(&scope.plan_id)
        .bind::<BigInt, _>(quota_bytes)
        .bind::<Bool, _>(scope.is_unlimited())
        .bind::<BigInt, _>(used_bytes.min(i64::MAX as u64) as i64)
        .execute(&mut conn)
        .map_err(|e| format!("reconcile ledger for org {}: {e}", org.slug))?;
        reconciled += 1;
    }
    Ok(reconciled)
}

#[cfg(test)]
mod tests {
    use super::net_delta;
    use super::quota_error_response;
    use super::require_ledger_totals;
    use super::resolve_storage_limit_for_contract;
    use super::suffix_index;
    use super::StorageQuotaError;
    use axum::http::StatusCode;
    use botbilling::partner_quota::{
        fixture_contract_a_snapshot, fixture_contract_b_snapshot, PartnerPlanRegistry,
    };
    use botbilling::storage::{evaluate_storage_reservation, StorageReservationOutcome};
    use botbilling::LimitValue;
    use botlib::traits::DriveObjectInfo;

    fn object(key: &str, size: u64) -> DriveObjectInfo {
        DriveObjectInfo {
            key: key.to_string(),
            etag: None,
            size,
        }
    }

    #[test]
    fn pinned_partner_storage_cap_overrides_platform_catalog_limit() {
        let fx = botbilling::partner_quota::PartnerQuotaFixture::deterministic();
        let mut registry = PartnerPlanRegistry::new();
        let a = fixture_contract_a_snapshot(&fx).expect("partner a snapshot");
        let b = fixture_contract_b_snapshot(&fx).expect("partner b snapshot");
        registry.publish_revision(a.clone()).expect("publish a");
        registry.publish_revision(b).expect("publish b");
        registry
            .pin_contract_snapshot(&fx.contract_a_scope(), &a)
            .expect("pin a");
        let resolved = registry
            .resolve(&fx.contract_a_request(None))
            .expect("pinned contract resolves");
        let (plan_id, limit) = resolve_storage_limit_for_contract(
            Some(&resolved),
            Some("Standard"),
            None,
            0,
        )
        .expect("pinned limit resolves");
        assert_eq!(plan_id, format!("partner:{}:1", fx.offer_a_id));
        assert_eq!(limit, LimitValue::Limited(5 * 1024 * 1024 * 1024));
        // The pinned 5 GiB cap is much lower than Standard's 50 GB catalog cap.
        let cap = limit.value().expect("finite partner cap");
        assert!(evaluate_storage_reservation(cap, 0, 0, limit).is_allowed());
        assert!(matches!(
            evaluate_storage_reservation(cap, 0, 1, limit),
            StorageReservationOutcome::Exceeded { limit_bytes, .. } if limit_bytes == cap
        ));
    }

    #[test]
    fn platform_contract_still_uses_the_catalog_without_a_partner_pin() {
        let (free_key, free_limit) =
            resolve_storage_limit_for_contract(None, Some("free"), None, 0)
                .expect("free catalog limit");
        assert_eq!(free_key, "free");
        assert_eq!(free_limit, LimitValue::Limited(20 * 1024 * 1024));
        assert!(matches!(
            resolve_storage_limit_for_contract(None, Some("partner:missing"), None, 0),
            Err(StorageQuotaError::Unavailable(_))
        ));
    }

    #[test]
    fn net_delta_handles_growth_shrink_and_overflow() {
        assert_eq!(net_delta(100, 0), 100);
        assert_eq!(net_delta(100, 40), 60);
        assert_eq!(net_delta(40, 100), -60);
        assert_eq!(net_delta(0, 0), 0);
        assert_eq!(net_delta(u64::MAX, 0), i64::MAX);
        assert_eq!(net_delta(0, u64::MAX), -i64::MAX);
    }

    #[test]
    fn suffix_index_resolves_relative_and_bucket_prefixed_paths() {
        let index = suffix_index(&[
            object("main.gbai/acme.gbdrive/report.pdf", 1_200),
            object(".trash/main.gbai/acme.gbdrive/old.pdf", 9_999),
            object("main.gbai/", 0),
        ]);
        assert_eq!(
            index.get("main.gbai/acme.gbdrive/report.pdf").copied(),
            Some(1_200)
        );
        assert_eq!(index.get("acme.gbdrive/report.pdf").copied(), Some(1_200));
        assert_eq!(
            index
                .get("acme.gbai/acme.gbdrive/report.pdf")
                .copied(),
            Some(1_200)
        );
        assert!(!index.contains_key(".trash/main.gbai/acme.gbdrive/old.pdf"));
    }

    #[test]
    fn missing_ledger_totals_fail_closed() {
        let error = require_ledger_totals(None).expect_err("missing usage must be refused");
        assert!(matches!(error, StorageQuotaError::Unavailable(_)));
        assert_eq!(require_ledger_totals(Some((42, 8))).ok(), Some((42, 8)));
        assert_eq!(require_ledger_totals(Some((-1, -2))).ok(), Some((0, 0)));
    }

    #[test]
    fn over_cap_response_is_507_with_usage_and_plan_limit() {
        let (status, body) = quota_error_response(StorageQuotaError::Exceeded {
            plan_id: "free".to_string(),
            used_bytes: 20 * 1024 * 1024 - 10,
            reserved_bytes: 0,
            limit_bytes: 20 * 1024 * 1024,
            requested_bytes: 100,
        });
        assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
        assert_eq!(body.0["error"], "storage_quota_exceeded");
        assert_eq!(body.0["used_bytes"], 20 * 1024 * 1024 - 10);
        assert_eq!(body.0["limit_bytes"], 20 * 1024 * 1024);
        assert_eq!(body.0["plan_id"], "free");
        assert_eq!(body.0["upgrade_required"], true);
    }

    #[test]
    fn ledger_or_scope_failures_answer_503_and_never_allow() {
        let (status, body) =
            quota_error_response(StorageQuotaError::Unavailable("db down".to_string()));
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body.0["error"], "storage_quota_unavailable");
        assert_eq!(body.0["fail_closed"], true);

        let (status, body) = quota_error_response(StorageQuotaError::ScopeUnavailable(
            "no org".to_string(),
        ));
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body.0["error"], "storage_quota_unavailable");
        assert_eq!(body.0["fail_closed"], true);
    }
}
