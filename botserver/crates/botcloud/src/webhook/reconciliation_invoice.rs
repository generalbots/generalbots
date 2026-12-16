//! Invoice-level provider event reconciliation (#4234).

use super::reconciliation::{same_currency, ProcessorIdentity};
use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceLifecycleStatus {
    Draft,
    Open,
    Paid,
    PastDue,
    PartiallyRefunded,
    Refunded,
    Void,
}

impl InvoiceLifecycleStatus {
    pub fn is_settled(self) -> bool {
        matches!(
            self,
            Self::Paid | Self::PartiallyRefunded | Self::Refunded
        )
    }

    pub fn is_refunded(self) -> bool {
        matches!(self, Self::PartiallyRefunded | Self::Refunded)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalInvoiceState {
    pub local_invoice_id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub subscription_id: Uuid,
    pub status: InvoiceLifecycleStatus,
    pub currency: String,
    pub total_minor: i64,
    pub amount_paid_minor: i64,
    pub amount_refunded_minor: i64,
    pub external_invoice_id: Option<String>,
    pub last_provider_event_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderInvoiceEventKind {
    InvoiceIssued {
        external_invoice_id: String,
        amount_due_minor: i64,
        currency: String,
    },
    InvoicePaid {
        external_invoice_id: String,
        external_payment_id: Option<String>,
        amount_paid_minor: i64,
        currency: String,
    },
    PaymentFailed {
        external_invoice_id: String,
        amount_due_minor: i64,
        currency: String,
        attempt_id: Option<String>,
    },
    Refund {
        external_invoice_id: String,
        external_refund_id: String,
        amount_minor: i64,
        currency: String,
    },
    Void {
        external_invoice_id: String,
    },
}

impl ProviderInvoiceEventKind {
    pub fn external_invoice_id(&self) -> &str {
        match self {
            Self::InvoiceIssued {
                external_invoice_id,
                ..
            }
            | Self::InvoicePaid {
                external_invoice_id,
                ..
            }
            | Self::PaymentFailed {
                external_invoice_id,
                ..
            }
            | Self::Refund {
                external_invoice_id,
                ..
            }
            | Self::Void { external_invoice_id } => external_invoice_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInvoiceEvent {
    pub processor: ProcessorIdentity,
    pub event_id: String,
    pub occurred_at: DateTime<Utc>,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub subscription_id: Uuid,
    pub kind: ProviderInvoiceEventKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenewalInvoiceRequest {
    pub local_subscription_id: Uuid,
    pub external_invoice_id: String,
    pub amount_minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentPosting {
    pub amount_minor: i64,
    pub external_reference: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefundPosting {
    pub amount_minor: i64,
    pub external_reference: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReconciliationPlan {
    pub create_renewal_invoice: Option<RenewalInvoiceRequest>,
    pub record_payment: Option<PaymentPosting>,
    pub record_failed_attempt: Option<PaymentPosting>,
    pub record_refund: Option<RefundPosting>,
    pub mark_paid: bool,
    pub mark_past_due: bool,
    pub mark_refunded: Option<bool>,
    pub mark_void: bool,
    pub mark_subscription_past_due: bool,
}

impl ReconciliationPlan {
    pub fn is_empty(&self) -> bool {
        self.create_renewal_invoice.is_none()
            && self.record_payment.is_none()
            && self.record_failed_attempt.is_none()
            && self.record_refund.is_none()
            && !self.mark_paid
            && !self.mark_past_due
            && self.mark_refunded.is_none()
            && !self.mark_void
            && !self.mark_subscription_past_due
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconciliationDecision {
    Apply(ReconciliationPlan),
    AlreadyApplied,
    IgnoreStale,
    NeedsReview,
}

/// Reconciles one authoritative provider event against the local invoice that
/// the verified mapping selected. Pure: the caller applies the returned plan
/// inside one transaction and only marks the inbox applied after commit.
pub fn reconcile_invoice_event(
    current: Option<&LocalInvoiceState>,
    event: &ProviderInvoiceEvent,
) -> ReconciliationDecision {
    if !event.processor.is_complete()
        || event.event_id.trim().is_empty()
        || event.org_id.is_nil()
        || event.branch_id.is_nil()
        || event.subscription_id.is_nil()
    {
        return ReconciliationDecision::NeedsReview;
    }

    let external_invoice_id = event.kind.external_invoice_id().trim();
    if external_invoice_id.is_empty() {
        return ReconciliationDecision::NeedsReview;
    }

    if let Some(invoice) = current {
        if invoice.org_id != event.org_id
            || invoice.branch_id != event.branch_id
            || invoice.subscription_id != event.subscription_id
        {
            return ReconciliationDecision::NeedsReview;
        }
        if let Some(bound) = invoice.external_invoice_id.as_deref() {
            if bound.trim() != external_invoice_id {
                return ReconciliationDecision::NeedsReview;
            }
        }
    }

    let stale = current
        .and_then(|invoice| invoice.last_provider_event_at)
        .map(|last| event.occurred_at < last)
        .unwrap_or(false);

    match &event.kind {
        ProviderInvoiceEventKind::InvoiceIssued {
            amount_due_minor,
            currency,
            ..
        } => {
            if *amount_due_minor <= 0 {
                return ReconciliationDecision::NeedsReview;
            }
            match current {
                None => ReconciliationDecision::Apply(ReconciliationPlan {
                    create_renewal_invoice: Some(RenewalInvoiceRequest {
                        local_subscription_id: event.subscription_id,
                        external_invoice_id: external_invoice_id.to_string(),
                        amount_minor: *amount_due_minor,
                        currency: currency.trim().to_ascii_uppercase(),
                    }),
                    ..ReconciliationPlan::default()
                }),
                Some(invoice) => {
                    if !same_currency(&invoice.currency, currency) {
                        return ReconciliationDecision::NeedsReview;
                    }
                    if invoice.status == InvoiceLifecycleStatus::Void || stale {
                        return ReconciliationDecision::IgnoreStale;
                    }
                    if invoice.status.is_settled() {
                        return ReconciliationDecision::AlreadyApplied;
                    }
                    if invoice.total_minor != *amount_due_minor {
                        return ReconciliationDecision::NeedsReview;
                    }
                    ReconciliationDecision::AlreadyApplied
                }
            }
        }
        ProviderInvoiceEventKind::InvoicePaid {
            external_payment_id,
            amount_paid_minor,
            currency,
            ..
        } => {
            if *amount_paid_minor <= 0 {
                return ReconciliationDecision::NeedsReview;
            }
            let reference = external_payment_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or(external_invoice_id)
                .to_string();
            match current {
                None => ReconciliationDecision::Apply(ReconciliationPlan {
                    create_renewal_invoice: Some(RenewalInvoiceRequest {
                        local_subscription_id: event.subscription_id,
                        external_invoice_id: external_invoice_id.to_string(),
                        amount_minor: *amount_paid_minor,
                        currency: currency.trim().to_ascii_uppercase(),
                    }),
                    record_payment: Some(PaymentPosting {
                        amount_minor: *amount_paid_minor,
                        external_reference: reference,
                    }),
                    mark_paid: true,
                    ..ReconciliationPlan::default()
                }),
                Some(invoice) => {
                    if !same_currency(&invoice.currency, currency) {
                        return ReconciliationDecision::NeedsReview;
                    }
                    if invoice.status == InvoiceLifecycleStatus::Void {
                        return ReconciliationDecision::IgnoreStale;
                    }
                    if invoice.status.is_refunded() {
                        return if invoice.amount_paid_minor >= *amount_paid_minor {
                            ReconciliationDecision::AlreadyApplied
                        } else {
                            ReconciliationDecision::NeedsReview
                        };
                    }
                    if invoice.amount_paid_minor >= *amount_paid_minor {
                        return if invoice.status == InvoiceLifecycleStatus::Paid {
                            ReconciliationDecision::AlreadyApplied
                        } else {
                            ReconciliationDecision::Apply(ReconciliationPlan {
                                mark_paid: true,
                                ..ReconciliationPlan::default()
                            })
                        };
                    }
                    if stale && invoice.status.is_settled() {
                        return ReconciliationDecision::IgnoreStale;
                    }
                    let delta = *amount_paid_minor - invoice.amount_paid_minor;
                    ReconciliationDecision::Apply(ReconciliationPlan {
                        record_payment: Some(PaymentPosting {
                            amount_minor: delta,
                            external_reference: reference,
                        }),
                        mark_paid: true,
                        ..ReconciliationPlan::default()
                    })
                }
            }
        }
        ProviderInvoiceEventKind::PaymentFailed {
            amount_due_minor,
            currency,
            attempt_id,
            ..
        } => {
            if *amount_due_minor <= 0 {
                return ReconciliationDecision::NeedsReview;
            }
            let reference = attempt_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or(external_invoice_id)
                .to_string();
            match current {
                None => ReconciliationDecision::Apply(ReconciliationPlan {
                    create_renewal_invoice: Some(RenewalInvoiceRequest {
                        local_subscription_id: event.subscription_id,
                        external_invoice_id: external_invoice_id.to_string(),
                        amount_minor: *amount_due_minor,
                        currency: currency.trim().to_ascii_uppercase(),
                    }),
                    record_failed_attempt: Some(PaymentPosting {
                        amount_minor: *amount_due_minor,
                        external_reference: reference,
                    }),
                    mark_past_due: true,
                    mark_subscription_past_due: true,
                    ..ReconciliationPlan::default()
                }),
                Some(invoice) => {
                    if !same_currency(&invoice.currency, currency) {
                        return ReconciliationDecision::NeedsReview;
                    }
                    // A late or replayed failure never regresses a settled or
                    // already refunded invoice.
                    if invoice.status.is_settled()
                        || invoice.status == InvoiceLifecycleStatus::Void
                        || stale
                    {
                        return ReconciliationDecision::IgnoreStale;
                    }
                    ReconciliationDecision::Apply(ReconciliationPlan {
                        record_failed_attempt: Some(PaymentPosting {
                            amount_minor: *amount_due_minor,
                            external_reference: reference,
                        }),
                        mark_past_due: invoice.status != InvoiceLifecycleStatus::PastDue,
                        mark_subscription_past_due: true,
                        ..ReconciliationPlan::default()
                    })
                }
            }
        }
        ProviderInvoiceEventKind::Refund {
            external_refund_id,
            amount_minor,
            currency,
            ..
        } => {
            let external_refund_id = external_refund_id.trim();
            if *amount_minor <= 0 || external_refund_id.is_empty() {
                return ReconciliationDecision::NeedsReview;
            }
            let Some(invoice) = current else {
                return ReconciliationDecision::NeedsReview;
            };
            if !same_currency(&invoice.currency, currency) {
                return ReconciliationDecision::NeedsReview;
            }
            if invoice.status == InvoiceLifecycleStatus::Void || invoice.amount_paid_minor <= 0 {
                return ReconciliationDecision::NeedsReview;
            }
            // A fully refunded invoice never refunds twice; a replay of any
            // refund on it is already reflected in its settled state.
            if invoice.status == InvoiceLifecycleStatus::Refunded
                && invoice.amount_refunded_minor >= invoice.amount_paid_minor
            {
                return ReconciliationDecision::AlreadyApplied;
            }
            let cumulative = invoice
                .amount_refunded_minor
                .checked_add(*amount_minor)
                .unwrap_or(i64::MAX);
            if cumulative > invoice.amount_paid_minor {
                return ReconciliationDecision::NeedsReview;
            }
            if invoice.status == InvoiceLifecycleStatus::Refunded
                && cumulative == invoice.amount_paid_minor
            {
                return ReconciliationDecision::AlreadyApplied;
            }
            ReconciliationDecision::Apply(ReconciliationPlan {
                record_refund: Some(RefundPosting {
                    amount_minor: *amount_minor,
                    external_reference: external_refund_id.to_string(),
                }),
                mark_refunded: Some(cumulative == invoice.amount_paid_minor),
                ..ReconciliationPlan::default()
            })
        }
        ProviderInvoiceEventKind::Void { .. } => match current {
            None => ReconciliationDecision::NeedsReview,
            Some(invoice) if invoice.status.is_settled() => {
                ReconciliationDecision::IgnoreStale
            }
            Some(invoice) if invoice.status == InvoiceLifecycleStatus::Void => {
                ReconciliationDecision::AlreadyApplied
            }
            Some(_) => ReconciliationDecision::Apply(ReconciliationPlan {
                mark_void: true,
                ..ReconciliationPlan::default()
            }),
        },
    }
}
