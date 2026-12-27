//! Sanitized publishing connection model for Integrations and publishing flows.
//!
//! Built from the existing `ConnectionRecord` DTO, so `vault_path` and every
//! credential field are already absent. Only capability metadata, target
//! selectors and health are exposed.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::capability::{CapabilityMatrix, ProviderCapability};
use super::types::{ProviderId, PublishTarget};
use crate::models::ConnectionRecord;

const EXPIRY_WARNING_HOURS: i64 = 72;

/// Derived connection health shown by the Integrations UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionHealth {
    Healthy,
    ExpiringSoon,
    Unverified,
    Error,
    Expired,
    NeedsReauth,
    Revoked,
}

impl ConnectionHealth {
    pub fn as_str(self) -> &'static str {
        match self {
            ConnectionHealth::Healthy => "healthy",
            ConnectionHealth::ExpiringSoon => "expiring_soon",
            ConnectionHealth::Unverified => "unverified",
            ConnectionHealth::Error => "error",
            ConnectionHealth::Expired => "expired",
            ConnectionHealth::NeedsReauth => "needs_reauth",
            ConnectionHealth::Revoked => "revoked",
        }
    }

    pub fn can_publish(self) -> bool {
        matches!(self, ConnectionHealth::Healthy | ConnectionHealth::ExpiringSoon)
    }
}

/// Public publishing connection view. No secrets, vault paths or raw config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishingConnection {
    pub id: Uuid,
    pub provider: ProviderId,
    pub display_name: String,
    pub auth_kind: String,
    pub status: String,
    pub health: ConnectionHealth,
    pub granted_scopes: Vec<String>,
    pub target: PublishTarget,
    pub selected_target: String,
    pub credential_version: i64,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_refreshed_at: Option<DateTime<Utc>>,
    pub last_tested_at: Option<DateTime<Utc>>,
    pub last_test_status: Option<String>,
    pub reconnect_required: bool,
    pub reconnect_supported: bool,
    pub can_publish: bool,
    pub capability: Option<ProviderCapability>,
}

pub fn compute_health(
    status: &str,
    expires_at: Option<DateTime<Utc>>,
    last_test_status: Option<&str>,
    now: DateTime<Utc>,
) -> ConnectionHealth {
    let lowered = status.trim().to_ascii_lowercase();
    if lowered == "revoked" || lowered == "disabled" {
        return ConnectionHealth::Revoked;
    }
    if lowered == "expired" {
        return ConnectionHealth::Expired;
    }
    if let Some(expires) = expires_at {
        if expires <= now {
            return ConnectionHealth::Expired;
        }
        if expires <= now + Duration::hours(EXPIRY_WARNING_HOURS) {
            return ConnectionHealth::ExpiringSoon;
        }
    }
    if lowered != "active" {
        return ConnectionHealth::NeedsReauth;
    }
    match last_test_status.map(|value| value.trim().to_ascii_lowercase()) {
        None => ConnectionHealth::Unverified,
        Some(value) if matches!(value.as_str(), "ready" | "ok" | "active" | "healthy") => {
            ConnectionHealth::Healthy
        }
        Some(_) => ConnectionHealth::Error,
    }
}

/// Rejects providers that are not part of the publishing capability matrix.
pub fn from_connection_record(
    record: ConnectionRecord,
    matrix: &CapabilityMatrix,
    now: DateTime<Utc>,
) -> Option<PublishingConnection> {
    let capability = matrix.capability(&record.provider_slug)?.clone();
    let expires_at = record.expires_at.clone();
    let health = compute_health(
        &record.status,
        record.expires_at,
        record.last_test_status.as_deref(),
        now,
    );
    let target = PublishTarget::from_configuration(&record.configuration);
    let selected_target = target.summary();
    let reconnect_supported =
        capability.token_refresh || capability.auth_kind.eq_ignore_ascii_case("oauth2");
    let reconnect_required = matches!(
        health,
        ConnectionHealth::Expired | ConnectionHealth::NeedsReauth | ConnectionHealth::Error
    );
    Some(PublishingConnection {
        id: record.id,
        provider: capability.provider_id.clone(),
        display_name: record.display_name,
        auth_kind: record.auth_kind,
        status: record.status,
        health,
        granted_scopes: record.granted_scopes,
        target,
        selected_target,
        credential_version: record.credential_version,
        expires_at,
        last_refreshed_at: record.last_refreshed_at,
        last_tested_at: record.last_tested_at,
        last_test_status: record.last_test_status,
        reconnect_required,
        reconnect_supported,
        can_publish: health.can_publish(),
        capability: Some(capability),
    })
}

/// Maps all publishing-capable connections in a workspace.
pub fn publishing_connections(
    records: Vec<ConnectionRecord>,
    matrix: &CapabilityMatrix,
    now: DateTime<Utc>,
) -> Vec<PublishingConnection> {
    records
        .into_iter()
        .filter_map(|record| from_connection_record(record, matrix, now))
        .collect()
}
