//! #4099 — rolling contact frequency policy for the audience preview.
//!
//! A campaign send is eligible only while the contact has fewer qualifying
//! deliveries than the policy limit inside the rolling window that ends at the
//! proposed send time. This module is pure: it receives a synthetic delivery
//! ledger and never reserves, writes or consumes a slot. Preview, edit and
//! cancel therefore cannot trigger a send.
//!
//! The rolling window is open on the left and closed on the right:
//! `(scheduled_at - window_days, scheduled_at]`. A delivery exactly one window
//! old has already left the window, so `next_eligible_at` is
//! `oldest_excess_delivery + window_days`.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

use super::model::SegmentError;

/// Default cap used by the preview when the caller enables the limit without
/// choosing a number.
pub const DEFAULT_LIMIT: i64 = 2;
/// Default rolling window, in days.
pub const DEFAULT_WINDOW_DAYS: i64 = 7;
/// Upper bound that keeps an accidental huge window from scanning years.
pub const MAX_WINDOW_DAYS: i64 = 365;
/// Upper bound for the cap (a whole number, never a fraction).
pub const MAX_LIMIT: i64 = 100;
/// Delivery statuses that consumed a slot.
const DEFAULT_DELIVERY_TYPES: [&str; 2] = ["sent", "delivered"];

const fn default_limit() -> i64 {
    DEFAULT_LIMIT
}

const fn default_window_days() -> i64 {
    DEFAULT_WINDOW_DAYS
}

/// A configured rolling contact frequency rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrequencyPolicy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_id: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
    #[serde(default = "default_window_days")]
    pub window_days: i64,
    /// Channels that share the counter. Empty (or `multi`) means every channel.
    #[serde(default)]
    pub channels: Vec<String>,
    /// Delivery statuses that consume a slot. Empty means `sent` + `delivered`.
    #[serde(default)]
    pub delivery_types: Vec<String>,
}

impl Default for FrequencyPolicy {
    fn default() -> Self {
        Self {
            policy_id: None,
            limit: DEFAULT_LIMIT,
            window_days: DEFAULT_WINDOW_DAYS,
            channels: Vec::new(),
            delivery_types: Vec::new(),
        }
    }
}

impl FrequencyPolicy {
    /// Validates the numeric bounds before any ledger is read.
    pub fn validate(&self) -> Result<(), SegmentError> {
        if self.limit < 1 || self.limit > MAX_LIMIT {
            return Err(SegmentError::InvalidValue {
                field: "frequency.limit".to_string(),
                expected: "a whole number between 1 and 100",
            });
        }
        if self.window_days < 1 || self.window_days > MAX_WINDOW_DAYS {
            return Err(SegmentError::InvalidValue {
                field: "frequency.window_days".to_string(),
                expected: "a whole number of days between 1 and 365",
            });
        }
        Ok(())
    }

    /// Stable identity for the policy so the preview can detect a change.
    pub fn id(&self) -> String {
        match self.policy_id.as_deref().map(str::trim) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => format!("rolling:{}/{}d", self.limit, self.window_days),
        }
    }

    /// Start of the rolling window (excluded from the count).
    pub fn window_start(&self, scheduled_at: DateTime<Utc>) -> DateTime<Utc> {
        scheduled_at - Duration::days(self.window_days)
    }

    fn normalized_channels(&self) -> Vec<String> {
        self.channels
            .iter()
            .map(|channel| channel.trim().to_lowercase())
            .filter(|channel| !channel.is_empty())
            .collect()
    }

    /// Whether a delivery channel shares this counter. `multi` means all.
    pub fn accepts_channel(&self, channel: &str) -> bool {
        let wanted = self.normalized_channels();
        if wanted.is_empty() || wanted.iter().any(|item| item == "multi") {
            return true;
        }
        let actual = channel.trim().to_lowercase();
        wanted.iter().any(|item| item == &actual)
    }

    fn normalized_delivery_types(&self) -> Vec<String> {
        let wanted: Vec<String> = self
            .delivery_types
            .iter()
            .map(|kind| kind.trim().to_lowercase())
            .filter(|kind| !kind.is_empty())
            .collect();
        if wanted.is_empty() {
            DEFAULT_DELIVERY_TYPES
                .iter()
                .map(|kind| (*kind).to_string())
                .collect()
        } else {
            wanted
        }
    }

    /// Whether a ledger status consumed a slot (failed and skipped never do).
    pub fn accepts_delivery(&self, delivery_type: &str) -> bool {
        let actual = delivery_type.trim().to_lowercase();
        self.normalized_delivery_types()
            .iter()
            .any(|kind| kind == &actual)
    }
}

/// One qualifying delivery from the simulated ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryEvent {
    /// Stable id of the delivery row; a retry that reuses the row counts once.
    pub delivery_id: Uuid,
    pub contact_id: Uuid,
    pub channel: String,
    pub delivery_type: String,
    pub delivered_at: DateTime<Utc>,
}

/// One non-suppressed segment match, with the label the preview shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedContact {
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
}

/// One contact held back by the frequency limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrequencyHeldContact {
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
    pub exposure: i64,
    pub limit: i64,
    pub reason: &'static str,
    pub next_eligible_at: Option<String>,
}

/// Counts and the next eligibility time for the audience preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrequencyPreview {
    pub policy_id: String,
    pub limit: i64,
    pub window_days: i64,
    pub scheduled_at: String,
    /// Matched, non-suppressed and still inside the limit.
    pub eligible_count: i64,
    /// Matched, non-suppressed but held by the limit.
    pub held_count: i64,
    /// Matched but excluded by consent/suppression.
    pub suppressed_count: i64,
    /// Earliest time any held contact becomes eligible again.
    pub next_eligible_at: Option<String>,
    /// Held contacts, earliest eligibility first. The preview response bounds
    /// this sample to ten entries; the count above stays the full total.
    pub held: Vec<FrequencyHeldContact>,
}

/// Qualifying delivery timestamps for one contact, sorted oldest first.
fn qualifying_stamps(
    events: &[DeliveryEvent],
    contact_id: Uuid,
    policy: &FrequencyPolicy,
    scheduled_at: DateTime<Utc>,
) -> Vec<DateTime<Utc>> {
    let start = policy.window_start(scheduled_at);
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut stamps: Vec<DateTime<Utc>> = events
        .iter()
        .filter(|event| event.contact_id == contact_id)
        .filter(|event| policy.accepts_channel(&event.channel))
        .filter(|event| policy.accepts_delivery(&event.delivery_type))
        // A retry that reuses the delivery row counts once; duplicate list
        // membership never duplicates the delivery either.
        .filter(|event| seen.insert(event.delivery_id))
        .map(|event| event.delivered_at)
        // Open on the left, closed on the right; a future row never counts.
        .filter(|delivered_at| *delivered_at > start && *delivered_at <= scheduled_at)
        .collect();
    stamps.sort_unstable();
    stamps
}

/// Number of qualifying deliveries inside the rolling window.
pub fn exposure_count(
    events: &[DeliveryEvent],
    contact_id: Uuid,
    policy: &FrequencyPolicy,
    scheduled_at: DateTime<Utc>,
) -> i64 {
    qualifying_stamps(events, contact_id, policy, scheduled_at).len() as i64
}

/// Earliest time the contact is below the limit again, or `None` when already
/// eligible. The delivery that has to leave the window is the one at index
/// `count - limit`, because the count has to drop to `limit - 1`.
pub fn next_eligible_at(
    events: &[DeliveryEvent],
    contact_id: Uuid,
    policy: &FrequencyPolicy,
    scheduled_at: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    let stamps = qualifying_stamps(events, contact_id, policy, scheduled_at);
    let count = stamps.len() as i64;
    if count < policy.limit {
        return None;
    }
    let overflow = (count - policy.limit) as usize;
    stamps
        .get(overflow)
        .map(|stamp| *stamp + Duration::days(policy.window_days))
}

/// Classifies every non-suppressed match and returns the mutually exclusive
/// counts plus the next eligibility time. The ledger is never mutated.
pub fn evaluate_frequency(
    matched: &[MatchedContact],
    events: &[DeliveryEvent],
    policy: &FrequencyPolicy,
    scheduled_at: DateTime<Utc>,
) -> FrequencyPreview {
    let mut eligible_count = 0i64;
    let mut held: Vec<FrequencyHeldContact> = Vec::new();
    for contact in matched {
        let exposure = exposure_count(events, contact.id, policy, scheduled_at);
        if exposure >= policy.limit {
            held.push(FrequencyHeldContact {
                id: contact.id,
                name: contact.name.clone(),
                email: contact.email.clone(),
                exposure,
                limit: policy.limit,
                reason: "frequency-limit",
                next_eligible_at: next_eligible_at(events, contact.id, policy, scheduled_at)
                    .map(|stamp| stamp.to_rfc3339()),
            });
        } else {
            eligible_count += 1;
        }
    }
    held.sort_by(|left, right| {
        left.next_eligible_at
            .cmp(&right.next_eligible_at)
            .then_with(|| left.name.cmp(&right.name))
    });
    let next_eligible_at = held.first().and_then(|item| item.next_eligible_at.clone());
    let held_count = held.len() as i64;
    FrequencyPreview {
        policy_id: policy.id(),
        limit: policy.limit,
        window_days: policy.window_days,
        scheduled_at: scheduled_at.to_rfc3339(),
        eligible_count,
        held_count,
        suppressed_count: 0,
        next_eligible_at,
        held,
    }
}
