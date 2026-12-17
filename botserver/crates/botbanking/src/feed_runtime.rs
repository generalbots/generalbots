//! Retry, serialization, bounded-window and provider-event rules (#4387).
//!
//! Standard-library only so the offline `botcheck` regression can exercise
//! rate limiting, interrupted runs, duplicate webhooks and revoked consent
//! without a server or live provider.

use std::collections::BTreeMap;

use crate::feed_provider::ProviderFetchError;

/// Bounded retry policy for transient provider failures and rate limiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay_seconds: u64,
    pub max_delay_seconds: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            base_delay_seconds: 2,
            max_delay_seconds: 60,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchFailureKind {
    AuthOrScope,
    NotFound,
    RateLimited,
    Transient,
    InvalidResponse,
}

pub fn classify_fetch_failure(error: &ProviderFetchError) -> FetchFailureKind {
    match error {
        ProviderFetchError::Unauthorized | ProviderFetchError::ConsentRevoked => {
            FetchFailureKind::AuthOrScope
        }
        ProviderFetchError::NotFound => FetchFailureKind::NotFound,
        ProviderFetchError::RateLimited { .. } => FetchFailureKind::RateLimited,
        ProviderFetchError::Transient(_) => FetchFailureKind::Transient,
        ProviderFetchError::InvalidResponse(_) => FetchFailureKind::InvalidResponse,
    }
}

/// Returns the bounded delay before the next attempt, or `None` when the
/// failure is not retryable or attempts are exhausted. Rate-limit hints are
/// respected but capped by the policy maximum.
pub fn retry_delay_after(
    policy: RetryPolicy,
    attempts_failed: u32,
    error: &ProviderFetchError,
) -> Option<u64> {
    if !error.is_retryable() || attempts_failed >= policy.max_attempts {
        return None;
    }
    let exponent = attempts_failed.saturating_sub(1).min(20);
    let multiplier = 1_u64.checked_shl(exponent).unwrap_or(u64::MAX);
    let backoff = policy
        .base_delay_seconds
        .saturating_mul(multiplier)
        .min(policy.max_delay_seconds);
    match error {
        ProviderFetchError::RateLimited { retry_after_seconds } => {
            let hinted = retry_after_seconds.unwrap_or(backoff);
            Some(hinted.max(1).min(policy.max_delay_seconds.max(1)))
        }
        _ => Some(backoff.max(1)),
    }
}

/// Serializes provider jobs per authorized connection + account. A lease can
/// be taken over only after expiry; concurrent refreshes never overlap.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AccountJobRegistry {
    leases: BTreeMap<(String, String), JobLease>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobLease {
    pub token: String,
    pub locked_until: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobError {
    AlreadyRunning,
    LeaseNotOwned,
}

impl AccountJobRegistry {
    pub fn acquire(
        &mut self,
        connection_id: &str,
        source_account_id: &str,
        token: &str,
        now: i64,
        lease_seconds: i64,
    ) -> Result<(), JobError> {
        let key = (
            connection_id.trim().to_string(),
            source_account_id.trim().to_string(),
        );
        if let Some(existing) = self.leases.get(&key) {
            if existing.locked_until > now && existing.token != token {
                return Err(JobError::AlreadyRunning);
            }
        }
        self.leases.insert(
            key,
            JobLease {
                token: token.to_string(),
                locked_until: now.saturating_add(lease_seconds.max(1)),
            },
        );
        Ok(())
    }

    pub fn release(&mut self, connection_id: &str, source_account_id: &str, token: &str) -> Result<(), JobError> {
        let key = (
            connection_id.trim().to_string(),
            source_account_id.trim().to_string(),
        );
        match self.leases.get(&key) {
            Some(lease) if lease.token == token => {
                self.leases.remove(&key);
                Ok(())
            }
            _ => Err(JobError::LeaseNotOwned),
        }
    }

    pub fn is_running(&self, connection_id: &str, source_account_id: &str, now: i64) -> bool {
        let key = (
            connection_id.trim().to_string(),
            source_account_id.trim().to_string(),
        );
        self.leases
            .get(&key)
            .map(|lease| lease.locked_until > now)
            .unwrap_or(false)
    }
}

/// Verified provider event notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedEvent {
    pub provider_slug: String,
    pub event_id: String,
    pub connection_id: String,
    pub source_account_id: String,
    pub signature_verified: bool,
    pub signature_timestamp: Option<i64>,
    pub received_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventDecision {
    Accepted,
    Coalesced,
    Duplicate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventError {
    Unauthenticated,
    MissingEventId,
    StaleSignature,
}

/// Authenticates, deduplicates and coalesces repeated triggers. A provider
/// event only schedules work; it can never advance a checkpoint directly.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EventCoalescer {
    seen: BTreeMap<String, i64>,
    pending: BTreeMap<String, i64>,
    max_seen: usize,
}

impl EventCoalescer {
    pub fn new(max_seen: usize) -> Self {
        Self {
            max_seen: max_seen.max(16),
            ..Self::default()
        }
    }

    pub fn accept(
        &mut self,
        event: &FeedEvent,
        now: i64,
        max_skew_seconds: i64,
        coalesce_window_seconds: i64,
    ) -> Result<EventDecision, EventError> {
        if !event.signature_verified {
            return Err(EventError::Unauthenticated);
        }
        let event_id = event.event_id.trim();
        if event_id.is_empty() {
            return Err(EventError::MissingEventId);
        }
        if let Some(timestamp) = event.signature_timestamp {
            if (now - timestamp).abs() > max_skew_seconds.max(1) {
                return Err(EventError::StaleSignature);
            }
        }
        let provider = event.provider_slug.trim().to_ascii_lowercase();
        let key = format!("{provider}:{}", event_id.to_string());
        if self.seen.contains_key(&key) {
            return Ok(EventDecision::Duplicate);
        }
        self.seen.insert(key, now);
        if self.seen.len() > self.max_seen {
            if let Some(oldest) = self
                .seen
                .iter()
                .min_by_key(|(_, timestamp)| **timestamp)
                .map(|(key, _)| key.clone())
            {
                self.seen.remove(&oldest);
            }
        }
        let trigger_key = format!(
            "{provider}:{}:{}",
            event.connection_id.trim(),
            event.source_account_id.trim()
        );
        if let Some(previous) = self.pending.get(&trigger_key) {
            if now - *previous <= coalesce_window_seconds.max(1) {
                self.pending.insert(trigger_key, now);
                return Ok(EventDecision::Coalesced);
            }
        }
        self.pending.insert(trigger_key, now);
        Ok(EventDecision::Accepted)
    }

    pub fn clear_trigger(&mut self, provider_slug: &str, connection_id: &str, source_account_id: &str) {
        let key = format!(
            "{}:{}:{}",
            provider_slug.trim().to_ascii_lowercase(),
            connection_id.trim(),
            source_account_id.trim()
        );
        self.pending.remove(&key);
    }

    pub fn has_seen(&self, provider_slug: &str, event_id: &str) -> bool {
        let key = format!(
            "{}:{}",
            provider_slug.trim().to_ascii_lowercase(),
            event_id.trim()
        );
        self.seen.contains_key(&key)
    }
}

/// A revoked/expired grant can neither accept new work nor advance a cursor.
pub fn checkpoint_advance_allowed(consent_active: bool, verified_run: bool) -> bool {
    consent_active && verified_run
}
