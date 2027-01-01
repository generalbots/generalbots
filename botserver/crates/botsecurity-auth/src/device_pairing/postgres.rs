//! PostgreSQL-backed durable device pairing state (#4638).
//!
//! Canonical schema: `auth_device_pairings` and `auth_device_grants`
//! (migration `7.2.6-auth-device-pairings`). Pairing codes, login device tokens
//! and Free AI relay/refresh tokens are stored only as SHA-256 digests.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{normalize_code, PairingError, PairingKind, PairingState};

pub const STATUS_PENDING: &str = "pending";
pub const STATUS_APPROVED: &str = "approved";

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
    pub pairing_id: Option<Uuid>,
    pub purpose: String,
    pub device_label: Option<String>,
    pub scopes: serde_json::Value,
    pub platform: String,
    pub user_agent: String,
    pub ip_address: String,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub refresh_expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub active_tokens: i64,
}

#[derive(Debug, Clone, QueryableByName)]
pub struct ValidatedToken {
    #[diesel(sql_type = SqlUuid)]
    pub user_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub device_id: Uuid,
    #[diesel(sql_type = Text)]
    pub scope: String,
    #[diesel(sql_type = Text)]
    pub label: String,
    #[diesel(sql_type = Text)]
    pub platform: String,
}

#[derive(Debug, Clone)]
pub struct IssuedToken {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub expires_in: i64,
    pub grant_id: Uuid,
}

#[derive(Debug, Clone)]
pub struct RelayTokens {
    pub access: IssuedToken,
    pub refresh: IssuedToken,
    pub grant_id: Uuid,
}

/// A freshly created request plus the one-time plaintext code.
#[derive(Debug, Clone)]
pub struct CreatedPairing {
    pub request: PairingRequestRow,
    pub code: String,
}

#[derive(Debug, Clone, QueryableByName)]
pub struct PairingRequestRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub user_id: Uuid,
    #[diesel(sql_type = Text)]
    pub kind: String,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = Text)]
    pub source: String,
    #[diesel(sql_type = Text)]
    pub device_name: String,
    #[diesel(sql_type = Text)]
    pub device_platform: String,
    #[diesel(sql_type = Text)]
    pub user_agent: String,
    #[diesel(sql_type = Text)]
    pub ip_address: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub approver_user_agent: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub approver_ip: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    pub expires_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub approved_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub denied_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub cancelled_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub claimed_at: Option<DateTime<Utc>>,
}

impl PairingRequestRow {
    pub fn state(&self) -> PairingState {
        PairingState::parse(&self.status).unwrap_or(PairingState::Expired)
    }

    pub fn expires_at_unix(&self) -> i64 {
        self.expires_at.timestamp()
    }

    pub fn is_active(&self) -> bool {
        matches!(self.state(), PairingState::Pending | PairingState::Approved)
            && self.expires_at > Utc::now()
    }

    pub fn to_json(&self) -> serde_json::Value {
        let state = self.state();
        json!({
            "request_id": self.id,
            "status": state.as_str(),
            "purpose": self.kind,
            "source": self.source,
            "device_name": self.device_name,
            "device_label": self.device_name,
            "platform": self.device_platform,
            "expires_at": self.expires_at.to_rfc3339(),
            "expires_in": (self.expires_at.timestamp() - Utc::now().timestamp()).max(0),
            "created_at": self.created_at.to_rfc3339(),
            "approved_at": self.approved_at.map(|value| value.to_rfc3339()),
            "denied_at": self.denied_at.map(|value| value.to_rfc3339()),
            "cancelled_at": self.cancelled_at.map(|value| value.to_rfc3339()),
            "claimed_at": self.claimed_at.map(|value| value.to_rfc3339()),
        })
    }
}

/// SHA-256 of a normalized one-time pairing code.
pub fn hash_pairing_code(code: &str) -> String {
    hash_token(&normalize_code(code))
}

/// SHA-256 of a bearer/session/refresh token used for device revocation.
pub fn hash_token(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

pub fn hash_secret(value: &str) -> String {
    hash_token(value)
}

pub fn hash_code(value: &str) -> String {
    hash_pairing_code(value)
}

/// Opportunistically expires stale requests and tokens. Safe to call before
/// every pairing/token operation so idle replicas converge without a timer.
pub fn cleanup_expired(conn: &mut PgConnection) -> Result<(), PairingError> {
    diesel::sql_query(
        "UPDATE auth_device_pairings SET status = 'expired', updated_at = NOW() \
          WHERE status IN ('pending', 'approved') AND expires_at <= NOW()",
    )
    .execute(conn)?;
    diesel::sql_query(
        "UPDATE auth_device_grants SET revoked_at = NOW() \
          WHERE revoked_at IS NULL AND expires_at <= NOW() \
            AND (refresh_expires_at IS NULL OR refresh_expires_at <= NOW())",
    )
    .execute(conn)?;
    diesel::sql_query(
        "DELETE FROM auth_device_grants \
          WHERE COALESCE(refresh_expires_at, expires_at) < NOW() - INTERVAL '30 days'",
    )
    .execute(conn)?;
    diesel::sql_query(
        "DELETE FROM auth_device_pairings \
          WHERE status IN ('consumed', 'claimed', 'denied', 'cancelled', 'expired') \
            AND updated_at < NOW() - INTERVAL '30 days'",
    )
    .execute(conn)?;
    Ok(())
}

pub use super::grants::{
    device_label, grant_is_revoked, issue_login_token, issue_relay_tokens, issue_token,
    list_grants, record_grant, refresh_relay_tokens, revoke_grant, revoke_grants, touch_grant,
    validate_relay_token, validate_token,
};
pub use super::requests::{
    active_pairing, active_request, approve_request, cancel_pairings, cancel_request,
    clear_active_requests, claim_pairing, claim_request, create_pairing, create_request,
    deny_pairing, deny_request, latest_request,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_normalized_and_never_return_the_code() {
        assert_eq!(hash_pairing_code("PAIR-LOGN-4638"), hash_pairing_code(" pair logn 4638 "));
        assert_ne!(hash_pairing_code("PAIR-LOGN-4638"), "PAIR-LOGN-4638");
        assert_eq!(hash_pairing_code("").len(), 64);
        assert_eq!(hash_token("session-token").len(), 64);
        assert_eq!(hash_secret("SECRET"), hash_code("secret"));
    }

    #[test]
    fn sql_migrations_store_hashes_metadata_and_revocation_columns() {
        let base = include_str!("../../../../migrations/7.2.6-auth-device-pairings/up.sql");
        let extension =
            include_str!("../../../../migrations/7.2.6-auth-device-pairings-tokens/up.sql");
        for sql in [base, extension] {
            assert!(sql.contains("auth_device_pairings"));
            assert!(sql.contains("auth_device_grants"));
            assert!(sql.contains("code_hash VARCHAR(64) NOT NULL UNIQUE"));
            assert!(sql.contains("token_hash VARCHAR(64) NOT NULL UNIQUE"));
            assert!(sql.contains("revoked_at TIMESTAMPTZ NULL"));
            assert!(sql.contains("expires_at TIMESTAMPTZ NOT NULL")
                || sql.contains("refresh_expires_at TIMESTAMPTZ NULL"));
        }
        assert!(extension.contains("refresh_token_hash VARCHAR(64) NULL"));
        assert!(extension.contains("device_platform VARCHAR(120)"));
        assert!(base.contains("WHERE status = 'pending'"));
        assert!(extension.contains("WHERE status IN ('pending', 'approved')"));
    }
}
