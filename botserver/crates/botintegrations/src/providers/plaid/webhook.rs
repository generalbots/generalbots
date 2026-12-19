//! Plaid webhook verification and refresh coalescing (#4391).
//!
//! Plaid signs webhook deliveries with a `Plaid-Verification` JWT that carries
//! the SHA-256 digest of the request body. The pure checker below validates the
//! JWT structure, algorithm, freshness and body digest before an injected
//! signature verifier confirms the signature. Notifications only schedule a
//! coalesced refresh; they never write ledger rows or advance a cursor directly.

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const PLAID_VERIFICATION_HEADER: &str = "plaid-verification";
pub const PLAID_WEBHOOK_TRANSACTIONS: &str = "TRANSACTIONS";
pub const PLAID_WEBHOOK_ITEM: &str = "ITEM";
pub const PLAID_SYNC_UPDATES_AVAILABLE: &str = "SYNC_UPDATES_AVAILABLE";
pub const PLAID_TRANSACTIONS_REMOVED: &str = "TRANSACTIONS_REMOVED";
pub const PLAID_ITEM_ERROR: &str = "ERROR";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaidWebhookError {
    MissingVerificationHeader,
    MalformedVerificationToken,
    UnsupportedAlgorithm(String),
    MissingKeyId,
    StaleVerificationToken,
    InvalidBodyDigest,
    InvalidSignature,
}

impl PlaidWebhookError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::MissingVerificationHeader => "webhook_verification_missing",
            Self::MalformedVerificationToken => "webhook_verification_malformed",
            Self::UnsupportedAlgorithm(_) => "webhook_verification_algorithm",
            Self::MissingKeyId => "webhook_verification_key_missing",
            Self::StaleVerificationToken => "webhook_verification_stale",
            Self::InvalidBodyDigest => "webhook_body_digest_mismatch",
            Self::InvalidSignature => "webhook_signature_invalid",
        }
    }
}

impl std::fmt::Display for PlaidWebhookError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for PlaidWebhookError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaidVerificationClaims {
    pub key_id: String,
    pub issued_at: i64,
    pub body_sha256: String,
    pub algorithm: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaidNotification {
    pub webhook_id: Option<String>,
    pub webhook_type: String,
    pub webhook_code: String,
    pub item_id: Option<String>,
    pub environment: Option<String>,
    pub new_transactions: Option<i64>,
    pub removed_transactions: Option<Vec<String>>,
    pub error_code: Option<String>,
    pub received_at: i64,
}

impl PlaidNotification {
    pub fn notification_id(&self) -> String {
        if let Some(id) = self
            .webhook_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return id.to_string();
        }
        format!(
            "{}:{}:{}:{}:{}:{}",
            self.item_id.as_deref().unwrap_or(""),
            self.webhook_type,
            self.webhook_code,
            self.new_transactions.unwrap_or(0),
            self.removed_transactions.as_ref().map(Vec::len).unwrap_or(0),
            self.error_code.as_deref().unwrap_or("")
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaidNotificationAction {
    SyncRequested,
    ReauthorizationRequired,
    ProductUnavailable,
    Ignore,
}

pub fn parse_plaid_notification(body: &Value, now: i64) -> Option<PlaidNotification> {
    let webhook_type = body
        .get("webhook_type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())?
        .to_string();
    let webhook_code = body
        .get("webhook_code")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())?
        .to_string();
    let item_id = body
        .get("item_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let webhook_id = body
        .get("webhook_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let environment = body
        .get("environment")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let new_transactions = body.get("new_transactions").and_then(Value::as_i64);
    let removed_transactions = body
        .get("removed_transactions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        });
    let error_code = body
        .get("error")
        .and_then(|error| error.get("error_code"))
        .or_else(|| body.get("error_code"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Some(PlaidNotification {
        webhook_id,
        webhook_type,
        webhook_code,
        item_id,
        environment,
        new_transactions,
        removed_transactions,
        error_code,
        received_at: now,
    })
}

pub fn plaid_notification_action(notification: &PlaidNotification) -> PlaidNotificationAction {
    let webhook_type = notification.webhook_type.to_ascii_uppercase();
    let webhook_code = notification.webhook_code.to_ascii_uppercase();
    if webhook_type == PLAID_WEBHOOK_TRANSACTIONS {
        if matches!(
            webhook_code.as_str(),
            "SYNC_UPDATES_AVAILABLE"
                | "INITIAL_UPDATE"
                | "HISTORICAL_UPDATE"
                | "DEFAULT_UPDATE"
                | "TRANSACTIONS_REMOVED"
        ) {
            return PlaidNotificationAction::SyncRequested;
        }
        return PlaidNotificationAction::Ignore;
    }
    if webhook_type == PLAID_WEBHOOK_ITEM && webhook_code == PLAID_ITEM_ERROR {
        let error_code = notification.error_code.as_deref().unwrap_or("");
        if matches!(error_code, "PRODUCTS_NOT_SUPPORTED" | "PRODUCT_NOT_ENABLED") {
            return PlaidNotificationAction::ProductUnavailable;
        }
        return PlaidNotificationAction::ReauthorizationRequired;
    }
    PlaidNotificationAction::Ignore
}

fn decode_part(part: &str) -> Result<Vec<u8>, PlaidWebhookError> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(part)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(part))
        .map_err(|_| PlaidWebhookError::MalformedVerificationToken)
}

fn sha256_hex(body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    let mut rendered = String::with_capacity(digest.len() * 2);
    for byte in digest {
        rendered.push_str(&format!("{byte:02x}"));
    }
    rendered
}

/// Decode only the JOSE header to learn which Plaid verification key id the
/// delivery claims. The header is untrusted until signature verification.
pub fn plaid_verification_key_id(header: Option<&str>) -> Result<String, PlaidWebhookError> {
    let header = header
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(PlaidWebhookError::MissingVerificationHeader)?;
    let encoded_header = header
        .split('.')
        .next()
        .filter(|part| !part.is_empty())
        .ok_or(PlaidWebhookError::MalformedVerificationToken)?;
    let token_header: Value = serde_json::from_slice(&decode_part(encoded_header)?)
        .map_err(|_| PlaidWebhookError::MalformedVerificationToken)?;
    let algorithm = token_header
        .get("alg")
        .and_then(Value::as_str)
        .unwrap_or("");
    if algorithm != "ES256" {
        return Err(PlaidWebhookError::UnsupportedAlgorithm(algorithm.to_string()));
    }
    token_header
        .get("kid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or(PlaidWebhookError::MissingKeyId)
}

/// Validate the `Plaid-Verification` JWT claims and body digest, then run the
/// supplied signature verifier over the signing input and decoded signature.
pub fn verify_plaid_verification<F>(
    header: Option<&str>,
    body: &[u8],
    now: i64,
    max_age_seconds: i64,
    verify_signature: F,
) -> Result<PlaidVerificationClaims, PlaidWebhookError>
where
    F: FnOnce(&PlaidVerificationClaims, &str, &[u8]) -> bool,
{
    let header = header
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(PlaidWebhookError::MissingVerificationHeader)?;
    let mut parts = header.split('.');
    let encoded_header = parts
        .next()
        .filter(|part| !part.is_empty())
        .ok_or(PlaidWebhookError::MalformedVerificationToken)?;
    let encoded_payload = parts
        .next()
        .filter(|part| !part.is_empty())
        .ok_or(PlaidWebhookError::MalformedVerificationToken)?;
    let encoded_signature = parts
        .next()
        .filter(|part| !part.is_empty())
        .ok_or(PlaidWebhookError::MalformedVerificationToken)?;
    if parts.next().is_some() {
        return Err(PlaidWebhookError::MalformedVerificationToken);
    }
    let token_header: Value = serde_json::from_slice(&decode_part(encoded_header)?)
        .map_err(|_| PlaidWebhookError::MalformedVerificationToken)?;
    let algorithm = token_header
        .get("alg")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if algorithm != "ES256" {
        return Err(PlaidWebhookError::UnsupportedAlgorithm(algorithm));
    }
    let key_id = token_header
        .get("kid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(PlaidWebhookError::MissingKeyId)?
        .to_string();
    let token_payload: Value = serde_json::from_slice(&decode_part(encoded_payload)?)
        .map_err(|_| PlaidWebhookError::MalformedVerificationToken)?;
    let issued_at = token_payload
        .get("iat")
        .and_then(Value::as_i64)
        .ok_or(PlaidWebhookError::MalformedVerificationToken)?;
    if (now - issued_at).abs() > max_age_seconds.max(1) {
        return Err(PlaidWebhookError::StaleVerificationToken);
    }
    let claimed_digest = token_payload
        .get("request_body_sha256")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(PlaidWebhookError::MalformedVerificationToken)?
        .to_ascii_lowercase();
    if claimed_digest != sha256_hex(body) {
        return Err(PlaidWebhookError::InvalidBodyDigest);
    }
    let claims = PlaidVerificationClaims {
        key_id,
        issued_at,
        body_sha256: claimed_digest,
        algorithm,
    };
    let signature = decode_part(encoded_signature)?;
    let signing_input = format!("{encoded_header}.{encoded_payload}");
    if !verify_signature(&claims, &signing_input, &signature) {
        return Err(PlaidWebhookError::InvalidSignature);
    }
    Ok(claims)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaidRefreshRequest {
    pub item_id: String,
    pub connection_id: Option<String>,
    pub notification_id: String,
    pub first_requested_at: i64,
    pub last_requested_at: i64,
    pub coalesced_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaidRefreshDecision {
    Accepted,
    Coalesced,
    Duplicate,
    Ignored,
}

/// Coalesce bursts of Plaid update webhooks per Item and deduplicate replayed
/// notifications. A notification only schedules work; it never advances a
/// cursor or writes financial events.
#[derive(Debug, Clone, Default)]
pub struct PlaidRefreshQueue {
    seen: BTreeSet<String>,
    pending: BTreeMap<String, PlaidRefreshRequest>,
}

impl PlaidRefreshQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enqueue(
        &mut self,
        notification: &PlaidNotification,
        connection_id: Option<&str>,
        coalesce_window_seconds: i64,
    ) -> PlaidRefreshDecision {
        let action = plaid_notification_action(notification);
        if action == PlaidNotificationAction::Ignore {
            return PlaidRefreshDecision::Ignored;
        }
        let notification_id = notification.notification_id();
        if !self.seen.insert(notification_id.clone()) {
            return PlaidRefreshDecision::Duplicate;
        }
        if action != PlaidNotificationAction::SyncRequested {
            return PlaidRefreshDecision::Accepted;
        }
        let Some(item_id) = notification
            .item_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
        else {
            return PlaidRefreshDecision::Ignored;
        };
        let now = notification.received_at;
        if let Some(existing) = self.pending.get_mut(&item_id) {
            if now.saturating_sub(existing.last_requested_at) <= coalesce_window_seconds.max(1) {
                existing.last_requested_at = now;
                existing.coalesced_count = existing.coalesced_count.saturating_add(1);
                return PlaidRefreshDecision::Coalesced;
            }
            *existing = PlaidRefreshRequest {
                item_id,
                connection_id: connection_id.map(str::to_string),
                notification_id,
                first_requested_at: now,
                last_requested_at: now,
                coalesced_count: 1,
            };
            return PlaidRefreshDecision::Accepted;
        }
        self.pending.insert(
            item_id.clone(),
            PlaidRefreshRequest {
                item_id,
                connection_id: connection_id.map(str::to_string),
                notification_id,
                first_requested_at: now,
                last_requested_at: now,
                coalesced_count: 1,
            },
        );
        PlaidRefreshDecision::Accepted
    }

    pub fn take_pending(&mut self, item_id: &str) -> Option<PlaidRefreshRequest> {
        self.pending.remove(item_id.trim())
    }

    pub fn pending_for(&self, item_id: &str) -> Option<&PlaidRefreshRequest> {
        self.pending.get(item_id.trim())
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn is_seen(&self, notification_id: &str) -> bool {
        self.seen.contains(notification_id.trim())
    }
}
