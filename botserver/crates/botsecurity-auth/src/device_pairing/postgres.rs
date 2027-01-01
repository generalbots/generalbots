//! PostgreSQL-backed device pairing state (#4638).
//!
//! The signed-in page issues a short-lived request; the login page or browser
//! extension consumes it once. Codes and issued session tokens are stored as
//! SHA-256 hashes only, so a database snapshot or another replica can never
//! recover a bearer credential. State survives process restarts and works
//! across botserver replicas until the request expires or is revoked.

use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Int4, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::OptionalExtension;
use rand::RngCore;
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{format_code, normalize_code, PairingError, PairingKind, CODE_TTL_SECS};

/// Stored request states. `approved` is retained for older rows and future
/// explicit-approval flows; a claim consumes a pending request directly.
const STATUS_PENDING: &str = "pending";
const MAX_CODE_ATTEMPTS: i32 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedPairing {
    pub id: Uuid,
    pub code: String,
    pub kind: PairingKind,
    pub expires_at: i64,
    pub device_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivePairing {
    pub id: Uuid,
    pub kind: PairingKind,
    pub expires_at: i64,
    pub device_label: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedPairing {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: PairingKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceGrant {
    pub id: Uuid,
    pub purpose: String,
    pub device_label: Option<String>,
    pub scopes: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(QueryableByName)]
struct ActiveRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    purpose: String,
    #[diesel(sql_type = Timestamptz)]
    expires_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Text>)]
    device_label: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct ClaimUpdateRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Text)]
    purpose: String,
}

#[derive(QueryableByName)]
struct ClaimStateRow {
    #[diesel(sql_type = Text)]
    purpose: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Bool)]
    expired: bool,
}

#[derive(QueryableByName)]
struct GrantRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    purpose: String,
    #[diesel(sql_type = Nullable<Text>)]
    device_label: Option<String>,
    #[diesel(sql_type = Jsonb)]
    scopes: serde_json::Value,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_seen_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    expires_at: Option<DateTime<Utc>>,
}

#[derive(QueryableByName)]
struct PurposeRow {
    #[diesel(sql_type = Text)]
    purpose: String,
}

#[derive(QueryableByName)]
struct RevokedRow {
    #[diesel(sql_type = Bool)]
    revoked: bool,
}

fn normalize_label(raw: Option<&str>) -> Option<String> {
    let value: String = raw?.chars().filter(|ch| !ch.is_control()).collect();
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(120).collect())
}

/// SHA-256 of a normalized one-time pairing code.
pub fn hash_pairing_code(code: &str) -> String {
    let normalized = normalize_code(code);
    format!("{:x}", Sha256::digest(normalized.as_bytes()))
}

/// SHA-256 of a bearer/session token used for paired-device revocation.
pub fn hash_token(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

fn generate_code() -> String {
    // 32 unambiguous uppercase characters, 12 positions (~60 bits).
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut bytes);
    let raw: String = bytes
        .iter()
        .map(|byte| ALPHABET[(*byte as usize) % ALPHABET.len()] as char)
        .collect();
    format_code(&raw)
}

fn prune_expired(conn: &mut PgConnection) {
    let _ = diesel::sql_query(
        "UPDATE auth_device_pairings SET status = 'expired', updated_at = NOW() \
          WHERE status = 'pending' AND expires_at <= NOW()",
    )
    .execute(conn);
    let _ = diesel::sql_query(
        "DELETE FROM auth_device_pairings \
          WHERE expires_at <= NOW() - INTERVAL '1 day' \
            AND status IN ('consumed', 'denied', 'cancelled', 'expired')",
    )
    .execute(conn);
}

/// Create a new pending request, cancelling any older pending request for the
/// same user and purpose inside one transaction.
pub fn create_pairing(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PairingKind,
    device_label: Option<&str>,
) -> Result<IssuedPairing, PairingError> {
    prune_expired(conn);
    let label = normalize_label(device_label);
    let now = Utc::now();
    let expires_at = now + Duration::seconds(CODE_TTL_SECS);
    for _ in 0..5 {
        let code = generate_code();
        let code_hash = hash_pairing_code(&code);
        let id = Uuid::new_v4();
        let result = conn.transaction::<(), diesel::result::Error, _>(|tx| {
            diesel::sql_query(
                "UPDATE auth_device_pairings SET status = 'cancelled', updated_at = NOW() \
                  WHERE user_id = $1 AND purpose = $2 AND status = 'pending'",
            )
            .bind::<SqlUuid, _>(user_id)
            .bind::<Text, _>(kind.as_str())
            .execute(tx)?;
            diesel::sql_query(
                "INSERT INTO auth_device_pairings \
                 (id, user_id, purpose, code_hash, status, expires_at, device_label, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, 'pending', $5, $6, $7, $7)",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(user_id)
            .bind::<Text, _>(kind.as_str())
            .bind::<Text, _>(&code_hash)
            .bind::<Timestamptz, _>(expires_at)
            .bind::<Nullable<Text>, _>(label.as_deref())
            .bind::<Timestamptz, _>(now)
            .execute(tx)?;
            Ok(())
        });
        match result {
            Ok(()) => {
                return Ok(IssuedPairing {
                    id,
                    code,
                    kind,
                    expires_at: expires_at.timestamp(),
                    device_label: label,
                })
            }
            Err(error) => {
                let text = error.to_string().to_lowercase();
                if text.contains("duplicate key") || text.contains("unique") {
                    continue;
                }
                return Err(PairingError::Unavailable);
            }
        }
    }
    Err(PairingError::Unavailable)
}

/// Return the current pending request for `(user_id, kind)` without exposing
/// its code. The initiating page already has the raw code from `create_pairing`.
pub fn active_pairing(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PairingKind,
) -> Option<ActivePairing> {
    prune_expired(conn);
    let row = diesel::sql_query(
        "SELECT id, purpose, expires_at, device_label, created_at \
           FROM auth_device_pairings \
          WHERE user_id = $1 AND purpose = $2 AND status = 'pending' \
            AND expires_at > NOW() \
          ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(kind.as_str())
    .get_result::<ActiveRow>(conn)
    .optional()
    .ok()
    .flatten()?;
    Some(ActivePairing {
        id: row.id,
        kind: PairingKind::parse(&row.purpose)?,
        expires_at: row.expires_at.timestamp(),
        device_label: row.device_label,
        created_at: row.created_at.timestamp(),
    })
}

/// Atomically consume a pending request once. Wrong purpose, denied, cancelled,
/// already consumed, unknown and expired codes never authorize a caller.
pub fn claim_pairing(
    conn: &mut PgConnection,
    code: &str,
    expected_kind: PairingKind,
) -> Result<ClaimedPairing, PairingError> {
    let normalized = normalize_code(code);
    if normalized.is_empty() {
        return Err(PairingError::Invalid);
    }
    let code_hash = hash_pairing_code(&normalized);
    let claimed = diesel::sql_query(
        "UPDATE auth_device_pairings \
            SET status = 'consumed', consumed_at = NOW(), updated_at = NOW(), \
                attempts = LEAST(attempts + 1, $3) \
          WHERE code_hash = $1 AND purpose = $2 AND status = 'pending' AND expires_at > NOW() \
          RETURNING id, user_id, purpose",
    )
    .bind::<Text, _>(&code_hash)
    .bind::<Text, _>(expected_kind.as_str())
    .bind::<Int4, _>(MAX_CODE_ATTEMPTS)
    .get_result::<ClaimUpdateRow>(conn)
    .optional()
    .map_err(|_| PairingError::Unavailable)?;
    if let Some(row) = claimed {
        let kind = PairingKind::parse(&row.purpose).ok_or(PairingError::Invalid)?;
        return Ok(ClaimedPairing {
            id: row.id,
            user_id: row.user_id,
            kind,
        });
    }
    let state = diesel::sql_query(
        "SELECT purpose, status, (expires_at <= NOW()) AS expired \
           FROM auth_device_pairings WHERE code_hash = $1 LIMIT 1",
    )
    .bind::<Text, _>(&code_hash)
    .get_result::<ClaimStateRow>(conn)
    .optional()
    .map_err(|_| PairingError::Unavailable)?;
    if let Some(row) = state {
        if row.purpose == expected_kind.as_str() && row.status == STATUS_PENDING && row.expired {
            let _ = diesel::sql_query(
                "UPDATE auth_device_pairings SET status = 'expired', updated_at = NOW() \
                  WHERE code_hash = $1 AND status = 'pending' AND expires_at <= NOW()",
            )
            .bind::<Text, _>(&code_hash)
            .execute(conn);
            return Err(PairingError::Expired);
        }
    }
    Err(PairingError::Invalid)
}

/// Deny a pending request from the confirmation screen. Unknown/replayed codes
/// are a no-op so the response cannot enumerate valid handles.
pub fn deny_pairing(
    conn: &mut PgConnection,
    code: &str,
    expected_kind: PairingKind,
) -> Result<(), PairingError> {
    let normalized = normalize_code(code);
    if normalized.is_empty() {
        return Ok(());
    }
    let code_hash = hash_pairing_code(&normalized);
    diesel::sql_query(
        "UPDATE auth_device_pairings \
            SET status = 'denied', denied_at = NOW(), updated_at = NOW() \
          WHERE code_hash = $1 AND purpose = $2 AND status = 'pending'",
    )
    .bind::<Text, _>(&code_hash)
    .bind::<Text, _>(expected_kind.as_str())
    .execute(conn)
    .map_err(|_| PairingError::Unavailable)?;
    Ok(())
}

/// Cancel pending requests for one user (optionally only one purpose).
pub fn cancel_pairings(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: Option<PairingKind>,
) -> Result<usize, PairingError> {
    let purpose = kind.map(PairingKind::as_str).unwrap_or("");
    let updated = diesel::sql_query(
        "UPDATE auth_device_pairings \
            SET status = 'cancelled', updated_at = NOW() \
          WHERE user_id = $1 AND status = 'pending' AND ($2 = '' OR purpose = $2)",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(purpose)
    .execute(conn)
    .map_err(|_| PairingError::Unavailable)?;
    Ok(updated)
}

/// Persist the paired device grant for an issued session token.
pub fn record_grant(
    conn: &mut PgConnection,
    user_id: Uuid,
    pairing_id: Uuid,
    kind: PairingKind,
    token: &str,
    device_label: Option<&str>,
) -> Result<Uuid, String> {
    let id = Uuid::new_v4();
    let token_hash = hash_token(token);
    let scopes = match kind {
        PairingKind::FreeAi => json!(["free-router"]),
        PairingKind::Login => json!(["login-session"]),
    };
    let label = normalize_label(device_label);
    diesel::sql_query(
        "INSERT INTO auth_device_grants \
         (id, user_id, pairing_id, purpose, device_label, token_hash, scopes, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(user_id)
    .bind::<SqlUuid, _>(pairing_id)
    .bind::<Text, _>(kind.as_str())
    .bind::<Nullable<Text>, _>(label.as_deref())
    .bind::<Text, _>(&token_hash)
    .bind::<Jsonb, _>(&scopes)
    .execute(conn)
    .map_err(|error| format!("device grant insert: {error}"))?;
    Ok(id)
}

/// Active paired-device grants for Settings.
pub fn list_grants(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Vec<DeviceGrant>, String> {
    let rows = diesel::sql_query(
        "SELECT id, purpose, device_label, scopes, created_at, last_seen_at, expires_at \
           FROM auth_device_grants \
          WHERE user_id = $1 AND revoked_at IS NULL \
            AND (expires_at IS NULL OR expires_at > NOW()) \
          ORDER BY created_at DESC LIMIT 50",
    )
    .bind::<SqlUuid, _>(user_id)
    .load::<GrantRow>(conn)
    .map_err(|error| format!("device grant list: {error}"))?;
    Ok(rows
        .into_iter()
        .map(|row| DeviceGrant {
            id: row.id,
            purpose: row.purpose,
            device_label: row.device_label,
            scopes: row.scopes,
            created_at: row.created_at,
            last_seen_at: row.last_seen_at,
            expires_at: row.expires_at,
        })
        .collect())
}

/// Revoke one grant owned by `user_id`; returns its purpose when revoked.
pub fn revoke_grant(
    conn: &mut PgConnection,
    user_id: Uuid,
    grant_id: Uuid,
) -> Result<Option<String>, PairingError> {
    let row = diesel::sql_query(
        "UPDATE auth_device_grants SET revoked_at = NOW() \
          WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL RETURNING purpose",
    )
    .bind::<SqlUuid, _>(grant_id)
    .bind::<SqlUuid, _>(user_id)
    .get_result::<PurposeRow>(conn)
    .optional()
    .map_err(|_| PairingError::Unavailable)?;
    Ok(row.map(|r| r.purpose))
}

/// Revoke all active grants for a user (optionally scoped to one purpose).
pub fn revoke_grants(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: Option<PairingKind>,
) -> Result<usize, PairingError> {
    let purpose = kind.map(PairingKind::as_str).unwrap_or("");
    let updated = diesel::sql_query(
        "UPDATE auth_device_grants SET revoked_at = NOW() \
          WHERE user_id = $1 AND revoked_at IS NULL AND ($2 = '' OR purpose = $2)",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(purpose)
    .execute(conn)
    .map_err(|_| PairingError::Unavailable)?;
    Ok(updated)
}

/// True when a token belongs to a grant that was revoked or expired. Tokens
/// without a device grant (ordinary browser sessions) are unaffected.
pub fn grant_is_revoked(conn: &mut PgConnection, token_hash: &str) -> Result<bool, String> {
    let row = diesel::sql_query(
        "SELECT EXISTS( \
            SELECT 1 FROM auth_device_grants \
             WHERE token_hash = $1 \
               AND (revoked_at IS NOT NULL OR (expires_at IS NOT NULL AND expires_at <= NOW())) \
         ) AS revoked",
    )
    .bind::<Text, _>(token_hash)
    .get_result::<RevokedRow>(conn)
    .optional()
    .map_err(|error| format!("device grant revocation lookup: {error}"))?;
    Ok(row.is_some_and(|row| row.revoked))
}

/// Update last_seen_at for a paired device when it reconnects.
pub fn touch_grant(conn: &mut PgConnection, token_hash: &str) {
    let _ = diesel::sql_query(
        "UPDATE auth_device_grants SET last_seen_at = NOW() \
          WHERE token_hash = $1 AND revoked_at IS NULL",
    )
    .bind::<Text, _>(token_hash)
    .execute(conn);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_normalized_and_never_return_the_code() {
        assert_eq!(hash_pairing_code("PAIR-LOGN-4638"), hash_pairing_code(" pair logn 4638 "));
        assert_ne!(hash_pairing_code("PAIR-LOGN-4638"), "PAIR-LOGN-4638");
        assert_eq!(hash_pairing_code("").len(), 64);
        assert_eq!(hash_token("session-token").len(), 64);
    }

    #[test]
    fn generated_codes_are_twelve_scannable_characters() {
        let code = generate_code();
        assert_eq!(code.len(), 14);
        assert_eq!(normalize_code(&code).len(), 12);
        assert_eq!(format_code(&normalize_code(&code)), code);
    }

    #[test]
    fn labels_strip_control_characters_and_bound_length() {
        let label = normalize_label(Some("Phone\u{0000}\nBrowser")).unwrap_or_default();
        assert_eq!(label, "PhoneBrowser");
        assert_eq!(normalize_label(Some("   ")), None);
        assert_eq!(normalize_label(Some(&"a".repeat(200))).map(|v| v.len()), Some(120));
    }

    #[test]
    fn sql_migration_stores_hashes_and_revocation_columns() {
        let sql = include_str!("../../../../migrations/7.2.6-auth-device-pairings/up.sql");
        assert!(sql.contains("auth_device_pairings"));
        assert!(sql.contains("auth_device_grants"));
        assert!(sql.contains("code_hash VARCHAR(64) NOT NULL UNIQUE"));
        assert!(sql.contains("token_hash VARCHAR(64) NOT NULL UNIQUE"));
        assert!(sql.contains("revoked_at TIMESTAMPTZ NULL"));
        assert!(sql.contains("expires_at TIMESTAMPTZ NOT NULL"));
        assert!(sql.contains("WHERE status = 'pending'"));
    }
}
