//! Device pairing request lifecycle on the canonical `auth_device_pairings` table.

use chrono::{Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::OptionalExtension;
use uuid::Uuid;

use super::postgres::{
    hash_pairing_code, ActivePairing, ClaimedPairing, CreatedPairing, IssuedPairing,
    PairingRequestRow, STATUS_APPROVED, STATUS_PENDING,
};
use super::{
    format_code, generated_code, DeviceMetadata, PairingError, PairingKind, PairingState,
    CODE_TTL_SECS,
};

const REQUEST_COLUMNS: &str = "id, user_id, purpose::text AS kind, status::text AS status, \
    COALESCE(source, 'owner')::text AS source, \
    COALESCE(device_label, '')::text AS device_name, \
    COALESCE(device_platform, '')::text AS device_platform, \
    COALESCE(user_agent, '') AS user_agent, \
    COALESCE(ip_address, '')::text AS ip_address, \
    approver_user_agent, approver_ip::text AS approver_ip, \
    expires_at, created_at, approved_at, denied_at, cancelled_at, \
    consumed_at AS claimed_at";

fn label_for(device: &DeviceMetadata) -> Option<String> {
    if !device.device_name.is_empty() {
        Some(device.device_name.clone())
    } else if !device.platform.is_empty() {
        Some(device.platform.clone())
    } else {
        None
    }
}

fn state_error(state: PairingState) -> PairingError {
    match state {
        PairingState::Pending => PairingError::NotApproved,
        PairingState::Denied => PairingError::Denied,
        PairingState::Cancelled => PairingError::Cancelled,
        PairingState::Claimed => PairingError::AlreadyUsed,
        PairingState::Expired => PairingError::Expired,
        PairingState::Approved => PairingError::InvalidTransition,
    }
}

/// Creates a durable request. Owner-created requests are preapproved so the
/// other device can claim them with the one-time code once.
pub fn create_request(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PairingKind,
    preapproved: bool,
    source: &str,
    device: &DeviceMetadata,
) -> Result<CreatedPairing, PairingError> {
    super::postgres::cleanup_expired(conn)?;
    let label = label_for(device);
    let now = Utc::now();
    let expires_at = now + Duration::seconds(CODE_TTL_SECS);
    let status = if preapproved {
        STATUS_APPROVED
    } else {
        STATUS_PENDING
    };
    let approved_at = preapproved.then_some(now);
    let approver_user_agent = if preapproved {
        Some(device.user_agent.as_str())
    } else {
        None
    };
    let approver_ip = if preapproved {
        Some(device.ip_address.as_str())
    } else {
        None
    };
    conn.transaction::<CreatedPairing, PairingError, _>(|tx| {
        diesel::sql_query(
            "UPDATE auth_device_pairings SET status = 'cancelled', cancelled_at = NOW(), \
             updated_at = NOW() WHERE user_id = $1 AND purpose = $2 \
             AND status IN ('pending', 'approved')",
        )
        .bind::<SqlUuid, _>(user_id)
        .bind::<Text, _>(kind.as_str())
        .execute(tx)?;
        let id = Uuid::new_v4();
        let code = format_code(&generated_code().replace('-', ""));
        let code_hash = hash_pairing_code(&code);
        let sql = format!(
            "INSERT INTO auth_device_pairings \
             (id, user_id, purpose, code_hash, status, source, device_label, \
              device_platform, user_agent, ip_address, approver_user_agent, approver_ip, \
              expires_at, created_at, updated_at, approved_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $14, $15) \
             RETURNING {REQUEST_COLUMNS}"
        );
        let request = diesel::sql_query(sql)
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(user_id)
            .bind::<Text, _>(kind.as_str())
            .bind::<Text, _>(&code_hash)
            .bind::<Text, _>(status)
            .bind::<Text, _>(source)
            .bind::<Nullable<Text>, _>(label.as_deref())
            .bind::<Text, _>(&device.platform)
            .bind::<Text, _>(&device.user_agent)
            .bind::<Text, _>(&device.ip_address)
            .bind::<Nullable<Text>, _>(approver_user_agent)
            .bind::<Nullable<Text>, _>(approver_ip)
            .bind::<Timestamptz, _>(expires_at)
            .bind::<Timestamptz, _>(now)
            .bind::<Nullable<Timestamptz>, _>(approved_at)
            .get_result::<PairingRequestRow>(tx)?;
        Ok(CreatedPairing { request, code })
    })
}

/// Compatibility wrapper for callers that only have a device label.
pub fn create_pairing(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PairingKind,
    device_label: Option<&str>,
) -> Result<IssuedPairing, PairingError> {
    let metadata = DeviceMetadata::new(device_label, None, None, None);
    let created = create_request(conn, user_id, kind, true, "owner", &metadata)?;
    Ok(IssuedPairing {
        id: created.request.id,
        code: created.code,
        kind,
        expires_at: created.request.expires_at_unix(),
        device_label: if created.request.device_name.is_empty() {
            None
        } else {
            Some(created.request.device_name.clone())
        },
    })
}

/// Latest request for a user/purpose, optionally filtered by request id.
pub fn latest_request(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PairingKind,
    request_id: Option<Uuid>,
) -> Result<Option<PairingRequestRow>, PairingError> {
    super::postgres::cleanup_expired(conn)?;
    let row = if let Some(request_id) = request_id {
        let sql = format!(
            "SELECT {REQUEST_COLUMNS} FROM auth_device_pairings \
             WHERE user_id = $1 AND purpose = $2 AND id = $3 LIMIT 1"
        );
        diesel::sql_query(sql)
            .bind::<SqlUuid, _>(user_id)
            .bind::<Text, _>(kind.as_str())
            .bind::<SqlUuid, _>(request_id)
            .get_result::<PairingRequestRow>(conn)
            .optional()?
    } else {
        let sql = format!(
            "SELECT {REQUEST_COLUMNS} FROM auth_device_pairings \
             WHERE user_id = $1 AND purpose = $2 ORDER BY created_at DESC LIMIT 1"
        );
        diesel::sql_query(sql)
            .bind::<SqlUuid, _>(user_id)
            .bind::<Text, _>(kind.as_str())
            .get_result::<PairingRequestRow>(conn)
            .optional()?
    };
    Ok(row)
}

/// Latest still-active (pending/approved) request for a user/purpose.
pub fn active_request(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PairingKind,
) -> Result<Option<PairingRequestRow>, PairingError> {
    super::postgres::cleanup_expired(conn)?;
    let sql = format!(
        "SELECT {REQUEST_COLUMNS} FROM auth_device_pairings \
         WHERE user_id = $1 AND purpose = $2 AND status IN ('pending', 'approved') \
         ORDER BY created_at DESC LIMIT 1"
    );
    let row = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(user_id)
        .bind::<Text, _>(kind.as_str())
        .get_result::<PairingRequestRow>(conn)
        .optional()?;
    Ok(row)
}

/// Compatibility wrapper returning the active request metadata.
pub fn active_pairing(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PairingKind,
) -> Option<ActivePairing> {
    let row = active_request(conn, user_id, kind).ok().flatten()?;
    Some(ActivePairing {
        id: row.id,
        kind: PairingKind::parse(&row.kind)?,
        expires_at: row.expires_at_unix(),
        device_label: if row.device_name.is_empty() {
            None
        } else {
            Some(row.device_name)
        },
        created_at: row.created_at.timestamp(),
    })
}

fn lock_request(
    tx: &mut PgConnection,
    user_id: Option<Uuid>,
    request_id: Option<Uuid>,
    code_hash: Option<&str>,
) -> Result<Option<PairingRequestRow>, PairingError> {
    let sql = format!(
        "SELECT {REQUEST_COLUMNS} FROM auth_device_pairings \
         WHERE ($1::uuid IS NULL OR user_id = $1) \
           AND ($2::uuid IS NULL OR id = $2) \
           AND ($3::text IS NULL OR code_hash = $3) \
         ORDER BY created_at DESC LIMIT 1 FOR UPDATE"
    );
    let row = diesel::sql_query(sql)
        .bind::<Nullable<SqlUuid>, _>(user_id)
        .bind::<Nullable<SqlUuid>, _>(request_id)
        .bind::<Nullable<Text>, _>(code_hash)
        .get_result::<PairingRequestRow>(tx)
        .optional()?;
    Ok(row)
}

/// Moves a pending request to approved (idempotent for already-approved rows).
pub fn approve_request(
    conn: &mut PgConnection,
    user_id: Uuid,
    request_id: Option<Uuid>,
    code: Option<&str>,
    approver: &DeviceMetadata,
) -> Result<PairingRequestRow, PairingError> {
    super::postgres::cleanup_expired(conn)?;
    let code_hash = code
        .map(super::normalize_code)
        .filter(|value| !value.is_empty())
        .map(|value| hash_pairing_code(&value));
    conn.transaction::<PairingRequestRow, PairingError, _>(|tx| {
        let Some(row) = lock_request(tx, Some(user_id), request_id, code_hash.as_deref())? else {
            return Err(PairingError::Invalid);
        };
        let state = row.state();
        if state == PairingState::Approved {
            return Ok(row);
        }
        if state != PairingState::Pending {
            return Err(state_error(state));
        }
        let sql = format!(
            "UPDATE auth_device_pairings SET status = 'approved', approved_at = NOW(), \
             approver_user_agent = $2, approver_ip = $3, updated_at = NOW() \
             WHERE id = $1 RETURNING {REQUEST_COLUMNS}"
        );
        let updated = diesel::sql_query(sql)
            .bind::<SqlUuid, _>(row.id)
            .bind::<Text, _>(&approver.user_agent)
            .bind::<Text, _>(&approver.ip_address)
            .get_result::<PairingRequestRow>(tx)?;
        Ok(updated)
    })
}

fn transition_terminal(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    request_id: Option<Uuid>,
    code: Option<&str>,
    target: PairingState,
) -> Result<PairingRequestRow, PairingError> {
    super::postgres::cleanup_expired(conn)?;
    let code_hash = code
        .map(super::normalize_code)
        .filter(|value| !value.is_empty())
        .map(|value| hash_pairing_code(&value));
    conn.transaction::<PairingRequestRow, PairingError, _>(|tx| {
        let Some(row) = lock_request(tx, user_id, request_id, code_hash.as_deref())? else {
            return Err(PairingError::Invalid);
        };
        let state = row.state();
        if state == target {
            return Ok(row);
        }
        if !matches!(state, PairingState::Pending | PairingState::Approved) {
            return Err(state_error(state));
        }
        let column = match target {
            PairingState::Denied => "denied_at",
            PairingState::Cancelled => "cancelled_at",
            _ => return Err(PairingError::InvalidTransition),
        };
        let sql = format!(
            "UPDATE auth_device_pairings SET status = $2, {column} = NOW(), updated_at = NOW() \
             WHERE id = $1 RETURNING {REQUEST_COLUMNS}"
        );
        let updated = diesel::sql_query(sql)
            .bind::<SqlUuid, _>(row.id)
            .bind::<Text, _>(target.as_str())
            .get_result::<PairingRequestRow>(tx)?;
        Ok(updated)
    })
}

pub fn deny_request(
    conn: &mut PgConnection,
    user_id: Uuid,
    request_id: Option<Uuid>,
    code: Option<&str>,
) -> Result<PairingRequestRow, PairingError> {
    transition_terminal(conn, Some(user_id), request_id, code, PairingState::Denied)
}

pub fn cancel_request(
    conn: &mut PgConnection,
    user_id: Uuid,
    request_id: Option<Uuid>,
    code: Option<&str>,
) -> Result<PairingRequestRow, PairingError> {
    transition_terminal(conn, Some(user_id), request_id, code, PairingState::Cancelled)
}

/// Confirmation-screen cancellation by one-time code (no owner session needed).
pub fn deny_pairing(
    conn: &mut PgConnection,
    code: &str,
    expected_kind: PairingKind,
) -> Result<(), PairingError> {
    let normalized = super::normalize_code(code);
    if normalized.is_empty() {
        return Ok(());
    }
    let code_hash = hash_pairing_code(&normalized);
    diesel::sql_query(
        "UPDATE auth_device_pairings \
            SET status = 'denied', denied_at = NOW(), updated_at = NOW() \
          WHERE code_hash = $1 AND purpose = $2 AND status IN ('pending', 'approved')",
    )
    .bind::<Text, _>(&code_hash)
    .bind::<Text, _>(expected_kind.as_str())
    .execute(conn)?;
    Ok(())
}

/// Cancels pending/approved requests for one user (optionally one purpose).
pub fn cancel_pairings(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: Option<PairingKind>,
) -> Result<usize, PairingError> {
    let purpose = kind.map(PairingKind::as_str).unwrap_or("");
    let updated = diesel::sql_query(
        "UPDATE auth_device_pairings \
            SET status = 'cancelled', cancelled_at = NOW(), updated_at = NOW() \
          WHERE user_id = $1 AND status IN ('pending', 'approved') \
            AND ($2 = '' OR purpose = $2)",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(purpose)
    .execute(conn)?;
    Ok(updated)
}

pub fn clear_active_requests(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PairingKind,
) -> Result<u64, PairingError> {
    Ok(cancel_pairings(conn, user_id, Some(kind))? as u64)
}

/// Atomically consumes an approved request once. Wrong purpose, denied,
/// cancelled, unapproved, already-claimed, unknown and expired codes fail.
pub fn claim_request(
    conn: &mut PgConnection,
    code: &str,
    expected_kind: PairingKind,
    metadata: &DeviceMetadata,
) -> Result<ClaimedPairing, PairingError> {
    super::postgres::cleanup_expired(conn)?;
    let normalized = super::normalize_code(code);
    if normalized.is_empty() {
        return Err(PairingError::Invalid);
    }
    let code_hash = hash_pairing_code(&normalized);
    conn.transaction::<ClaimedPairing, PairingError, _>(|tx| {
        let Some(row) = lock_request(tx, None, None, Some(&code_hash))? else {
            return Err(PairingError::Invalid);
        };
        if row.kind != expected_kind.as_str() {
            return Err(PairingError::Invalid);
        }
        if row.state() == PairingState::Expired || row.expires_at <= Utc::now() {
            diesel::sql_query(
                "UPDATE auth_device_pairings SET status = 'expired', updated_at = NOW() \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .execute(tx)?;
            return Err(PairingError::Expired);
        }
        let state = row.state();
        if state != PairingState::Approved {
            return Err(state_error(state));
        }
        let label = label_for(metadata);
        diesel::sql_query(
            "UPDATE auth_device_pairings \
                SET status = 'claimed', consumed_at = NOW(), updated_at = NOW(), \
                    device_label = COALESCE(device_label, $2), \
                    device_platform = $3, user_agent = $4, ip_address = $5 \
              WHERE id = $1",
        )
        .bind::<SqlUuid, _>(row.id)
        .bind::<Nullable<Text>, _>(label.as_deref())
        .bind::<Text, _>(&metadata.platform)
        .bind::<Text, _>(&metadata.user_agent)
        .bind::<Text, _>(&metadata.ip_address)
        .execute(tx)?;
        Ok(ClaimedPairing {
            id: row.id,
            user_id: row.user_id,
            kind: expected_kind,
        })
    })
}

/// Compatibility wrapper using the fixture default metadata.
pub fn claim_pairing(
    conn: &mut PgConnection,
    code: &str,
    expected_kind: PairingKind,
) -> Result<ClaimedPairing, PairingError> {
    claim_request(conn, code, expected_kind, &DeviceMetadata::default())
}
