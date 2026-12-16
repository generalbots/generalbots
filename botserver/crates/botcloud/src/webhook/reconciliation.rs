//! Pure seller-account / subscription-scoped reconciliation rules (#4234).
//!
//! Provider notifications are never resolved by buyer email: the same email
//! can belong to two settlement accounts or to two subscriptions at one
//! merchant. A verified processor mapping is the only bridge between an
//! external customer/subscription and a local subscription. Every financial
//! effect is then deduplicated by its external invoice/payment/refund identity
//! and applied against the exact invoice and subscription that mapping names.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

/// `(processor, environment, settlement account)` triple that owns an
/// external identifier. Identical Stripe ids in test/live or in two seller
/// accounts can never collide because this triple is part of every key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProcessorIdentity {
    pub processor: String,
    pub environment: String,
    pub settlement_account: String,
}

impl ProcessorIdentity {
    pub fn new(
        processor: impl Into<String>,
        environment: impl Into<String>,
        settlement_account: impl Into<String>,
    ) -> Self {
        Self {
            processor: processor.into(),
            environment: environment.into(),
            settlement_account: settlement_account.into(),
        }
    }

    pub fn is_complete(&self) -> bool {
        !self.processor.trim().is_empty()
            && !self.environment.trim().is_empty()
            && !self.settlement_account.trim().is_empty()
    }
}

/// Persisted, verified relationship between a processor subscription and one
/// local seller scoped subscription. `customer_email` is informational only and
/// is never used for matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionMapping {
    pub processor: ProcessorIdentity,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub local_subscription_id: Uuid,
    pub external_customer_id: String,
    pub external_subscription_id: Option<String>,
    pub customer_email: Option<String>,
}

impl SubscriptionMapping {
    fn is_well_formed(&self) -> bool {
        self.processor.is_complete()
            && !self.org_id.is_nil()
            && !self.branch_id.is_nil()
            && !self.local_subscription_id.is_nil()
            && !self.external_customer_id.trim().is_empty()
    }
}

/// The verified identifiers supplied by one provider event. Email is absent on
/// purpose: matching by email would let account A's failure affect account B.
pub struct SubscriptionLookup<'a> {
    pub processor: &'a ProcessorIdentity,
    pub external_customer_id: Option<&'a str>,
    pub external_subscription_id: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MappingResolution {
    Mapped {
        org_id: Uuid,
        branch_id: Uuid,
        local_subscription_id: Uuid,
    },
    Unmatched,
    Ambiguous,
}

/// Resolves one exact local subscription. A supplied external subscription id
/// is authoritative; the customer id is only used when no subscription id is
/// present, and even then more than one local subscription is ambiguous.
pub fn resolve_subscription_mapping(
    lookup: &SubscriptionLookup<'_>,
    mappings: &[SubscriptionMapping],
) -> MappingResolution {
    if !lookup.processor.is_complete() {
        return MappingResolution::Unmatched;
    }

    let customer_id = lookup
        .external_customer_id
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let matches: Vec<&SubscriptionMapping> = if let Some(external_subscription_id) =
        lookup
            .external_subscription_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
    {
        mappings
            .iter()
            .filter(|mapping| {
                mapping.is_well_formed()
                    && mapping.processor == *lookup.processor
                    && mapping.external_subscription_id.as_deref().map(str::trim)
                        == Some(external_subscription_id)
                    && customer_id
                        .map(|customer| mapping.external_customer_id.trim() == customer)
                        .unwrap_or(true)
            })
            .collect()
    } else {
        let Some(external_customer_id) = customer_id else {
            return MappingResolution::Unmatched;
        };
        mappings
            .iter()
            .filter(|mapping| {
                mapping.is_well_formed()
                    && mapping.processor == *lookup.processor
                    && mapping.external_customer_id.trim() == external_customer_id
            })
            .collect()
    };

    match matches.as_slice() {
        [] => MappingResolution::Unmatched,
        [mapping] => MappingResolution::Mapped {
            org_id: mapping.org_id,
            branch_id: mapping.branch_id,
            local_subscription_id: mapping.local_subscription_id,
        },
        _ => MappingResolution::Ambiguous,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InboxKey {
    pub processor: ProcessorIdentity,
    pub event_id: String,
}

impl InboxKey {
    pub fn new(processor: ProcessorIdentity, event_id: impl Into<String>) -> Self {
        Self {
            processor,
            event_id: event_id.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxState {
    Received,
    Applied,
    Retryable,
    NeedsReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxReceipt {
    New,
    AlreadyApplied,
    Retryable,
    NeedsReview,
    InProgress,
}

/// Durable inbox semantics: an event is unique by
/// `(processor, environment, settlement account, event id)`, and it is only
/// marked `Applied` after the business transaction commits.
#[derive(Debug, Default)]
pub struct WebhookInbox {
    states: HashMap<InboxKey, InboxState>,
}

impl WebhookInbox {
    pub fn receive(&mut self, key: InboxKey) -> InboxReceipt {
        if key.event_id.trim().is_empty() || !key.processor.is_complete() {
            return InboxReceipt::NeedsReview;
        }
        match self.states.get(&key).copied() {
            Some(InboxState::Applied) => InboxReceipt::AlreadyApplied,
            Some(InboxState::Retryable) => InboxReceipt::Retryable,
            Some(InboxState::NeedsReview) => InboxReceipt::NeedsReview,
            Some(InboxState::Received) => InboxReceipt::InProgress,
            None => {
                self.states.insert(key, InboxState::Received);
                InboxReceipt::New
            }
        }
    }

    pub fn mark_retryable(&mut self, key: &InboxKey) -> bool {
        self.transition(key, InboxState::Retryable)
    }

    pub fn mark_needs_review(&mut self, key: &InboxKey) -> bool {
        self.transition(key, InboxState::NeedsReview)
    }

    /// Only transitions an event that has not already been applied. Call this
    /// after the financial transaction has committed.
    pub fn mark_applied_after_commit(&mut self, key: &InboxKey) -> bool {
        matches!(
            self.states.get(key).copied(),
            Some(InboxState::Received) | Some(InboxState::Retryable)
        ) && self.transition(key, InboxState::Applied)
    }

    pub fn state(&self, key: &InboxKey) -> Option<InboxState> {
        self.states.get(key).copied()
    }

    fn transition(&mut self, key: &InboxKey, next: InboxState) -> bool {
        match self.states.get_mut(key) {
            Some(current) if *current != InboxState::Applied => {
                *current = next;
                true
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EffectKind {
    RenewalInvoice,
    Payment,
    Refund,
    Credit,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EffectKey {
    pub processor: ProcessorIdentity,
    pub kind: EffectKind,
    pub external_id: String,
}

impl EffectKey {
    pub fn new(
        processor: ProcessorIdentity,
        kind: EffectKind,
        external_id: impl Into<String>,
    ) -> Option<Self> {
        let external_id = external_id.into();
        if !processor.is_complete() || external_id.trim().is_empty() {
            return None;
        }
        Some(Self {
            processor,
            kind,
            external_id,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectTarget {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub local_subscription_id: Uuid,
    pub local_invoice_id: Option<Uuid>,
}

impl EffectTarget {
    pub fn for_subscription(
        org_id: Uuid,
        branch_id: Uuid,
        local_subscription_id: Uuid,
    ) -> Self {
        Self {
            org_id,
            branch_id,
            local_subscription_id,
            local_invoice_id: None,
        }
    }

    pub fn for_invoice(
        org_id: Uuid,
        branch_id: Uuid,
        local_subscription_id: Uuid,
        local_invoice_id: Uuid,
    ) -> Self {
        Self {
            org_id,
            branch_id,
            local_subscription_id,
            local_invoice_id: Some(local_invoice_id),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectDecision {
    Post,
    AlreadyApplied,
    Conflict,
}

/// Deduplicates the underlying financial effect across different event ids,
/// notification kinds and the browser return for the same payment.
#[derive(Debug, Default)]
pub struct EffectLedger {
    posted: HashMap<EffectKey, EffectTarget>,
}

impl EffectLedger {
    pub fn reserve(&mut self, key: Option<EffectKey>, target: &EffectTarget) -> EffectDecision {
        let Some(key) = key else {
            return EffectDecision::Conflict;
        };
        match self.posted.get(&key) {
            Some(existing) if existing == target => EffectDecision::AlreadyApplied,
            Some(_) => EffectDecision::Conflict,
            None => {
                self.posted.insert(key, target.clone());
                EffectDecision::Post
            }
        }
    }

    pub fn is_posted(&self, key: &EffectKey) -> bool {
        self.posted.contains_key(key)
    }

    /// Releases a reservation whose business transaction rolled back, so a
    /// later retry can post it exactly once.
    pub fn release_uncommitted(&mut self, key: &EffectKey) -> bool {
        self.posted.remove(key).is_some()
    }
}

pub(super) fn same_currency(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

pub use super::reconciliation_invoice::{
    reconcile_invoice_event, InvoiceLifecycleStatus, LocalInvoiceState, PaymentPosting,
    ProviderInvoiceEvent, ProviderInvoiceEventKind, ReconciliationDecision, ReconciliationPlan,
    RefundPosting, RenewalInvoiceRequest,
};
pub use super::reconciliation_summary::{
    summarize_seller_currency, SellerCurrencySummary, SellerLedgerEntry, SellerLedgerKind,
};

