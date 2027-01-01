//! Standard (the public name of the existing `shared` tier) in-place upgrade
//! policy (#4235). Pure: no database, no browser arithmetic.
//!
//! The only price, term, currency, trial and expiry inputs are server-loaded
//! durable quote fields. Client-supplied expiry hints and default plan prices
//! are deliberately not part of the decision. Paid activation requires a
//! recorded settlement; trial activation requires a recorded trial voucher.

use super::upgrade_flow::decide_trial_eligibility;
use crate::BillingPeriod;
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

/// Canonical technical plan id. `standard` is only a public alias of the
/// persisted `shared` tier; legacy links and offers resolve to one tier.
pub fn canonical_plan_id(plan_id: &str) -> Option<&'static str> {
    match plan_id.trim().to_ascii_lowercase().as_str() {
        "free" => Some("free"),
        "shared" | "standard" => Some("shared"),
        "private-cloud" | "private_cloud" | "privatecloud" | "private cloud" => {
            Some("private-cloud")
        }
        _ => None,
    }
}

pub fn display_label_for_plan(plan_id: &str) -> Option<&'static str> {
    match canonical_plan_id(plan_id)? {
        "free" => Some("Free"),
        "shared" => Some("Standard"),
        "private-cloud" => Some("Private Cloud"),
        _ => None,
    }
}

/// Persisted subscription state relevant to an in-place upgrade decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionSnapshot {
    pub subscription_id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub plan_id: String,
    pub status: String,
    pub revision: DateTime<Utc>,
    pub amount_minor: u64,
    pub currency: String,
    pub term: BillingPeriod,
    pub trial_end: Option<DateTime<Utc>>,
    pub previous_trial_end: Option<DateTime<Utc>>,
}

impl SubscriptionSnapshot {
    pub fn canonical_plan_id(&self) -> Option<&'static str> {
        canonical_plan_id(&self.plan_id)
    }

    pub fn is_on_standard(&self) -> bool {
        self.canonical_plan_id() == Some("shared")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardUpgradeRequest {
    pub account_branch_id: Uuid,
    pub subscription_id: Uuid,
    pub expected_revision: DateTime<Utc>,
    pub requested_plan_id: String,
    pub term: BillingPeriod,
    pub currency: String,
    pub quote_id: Option<Uuid>,
    pub idempotency_key: String,
    pub now: DateTime<Utc>,
}

/// Server-loaded quote fields used by the upgrade decision. Nothing here is
/// accepted from the browser: the fields come from the durable
/// `billing_subscription_quotes` row after its offer revision is verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerPriceQuote {
    pub quote_id: Uuid,
    pub quote_revision: u32,
    pub customer_account_branch_id: Uuid,
    pub seller_branch_id: Uuid,
    pub offer_id: Uuid,
    pub offer_revision: u64,
    pub offer_code: String,
    pub technical_plan_id: String,
    pub sku: String,
    pub display_name: String,
    pub term: BillingPeriod,
    pub currency: String,
    pub unit_amount_minor: u64,
    pub recurring_amount_minor: u64,
    pub amount_due_today_minor: u64,
    pub total_minor: u64,
    pub trial_days: Option<u32>,
    pub expires_at: DateTime<Utc>,
    pub issued_at: DateTime<Utc>,
    pub terms_version: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementEvidence {
    Confirmed {
        reference: String,
        amount_minor: u64,
        currency: String,
        recorded_at: DateTime<Utc>,
    },
    Declined {
        reference: String,
        reason: Option<String>,
        recorded_at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialVoucherEvidence {
    pub reference: String,
    pub voucher_id: Option<Uuid>,
    pub trial_days: u32,
    pub redeemed_at: DateTime<Utc>,
}

/// Durable activation evidence loaded from PostgreSQL for one quote. A quote
/// with no matching evidence can never become `active` or `trialing`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpgradeEvidence {
    pub settlement: Option<SettlementEvidence>,
    pub trial_voucher: Option<TrialVoucherEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrialIneligibility {
    NotOffered,
    PreviouslyUsed { previous_trial_end: DateTime<Utc> },
    AlreadyInTrial { ends_at: DateTime<Utc> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrialDecision {
    Eligible {
        trial_days: u32,
        ends_at: DateTime<Utc>,
    },
    NotEligible {
        reason: TrialIneligibility,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradeRejection {
    UnknownPlan,
    NotAnUpgrade { from: String, to: String },
    SubscriptionOutsideAccount {
        account_branch_id: Uuid,
        subscription_branch_id: Uuid,
    },
    SubscriptionIdMismatch,
    RevisionConflict {
        expected: DateTime<Utc>,
        actual: DateTime<Utc>,
    },
    QuoteExpired {
        expired_at: DateTime<Utc>,
    },
    PriceNotPublished {
        plan_id: String,
        term: BillingPeriod,
        currency: String,
    },
    PlanHasNoFixedPrice,
    EmptyIdempotencyKey,
    IdempotencyKeyReused {
        existing_subscription_id: Uuid,
    },
    PaymentDeclined,
    TrialDecisionRequired,
    TrialVoucherRequired,
    SettlementRequired,
    SettlementMismatch,
    QuoteMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivationBasis {
    EligibleTrial {
        trial_days: u32,
        trial_ends_at: DateTime<Utc>,
        voucher_reference: String,
    },
    SettlementConfirmed {
        amount_due_today_minor: u64,
        quote_id: Uuid,
        settlement_reference: String,
    },
    ExistingStandardContinuity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradeEligibility {
    AlreadyStandard {
        continuity: SubscriptionSnapshot,
    },
    TrialEligible {
        quote: ServerPriceQuote,
        trial_decision: TrialDecision,
        trial_end: DateTime<Utc>,
        voucher_reference: String,
    },
    PaidEligible {
        quote: ServerPriceQuote,
        trial_decision: TrialDecision,
    },
    Rejected(UpgradeRejection),
}

/// Exact fields an in-place upgrade may change. Ids, branch, org, Drive/bots,
/// quotas, templates, membership and billing history are deliberately absent
/// from this mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardUpgradeMutation {
    pub subscription_id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub from_plan_id: String,
    pub to_plan_id: String,
    pub amount_minor: u64,
    pub currency: String,
    pub term: BillingPeriod,
    pub status: String,
    pub next_invoice_at: DateTime<Utc>,
    pub trial_end: Option<DateTime<Utc>>,
    pub activation: ActivationBasis,
    pub new_revision: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StandardUpgradeDecision {
    Apply(StandardUpgradeMutation),
    AlreadyStandard(SubscriptionSnapshot),
    Rejected(UpgradeRejection),
}

fn term_days(term: BillingPeriod) -> i64 {
    match term {
        BillingPeriod::Monthly => 30,
        BillingPeriod::Yearly => 365,
    }
}

fn next_revision(snapshot: &SubscriptionSnapshot, now: &DateTime<Utc>) -> DateTime<Utc> {
    if now > &snapshot.revision {
        now.clone()
    } else {
        snapshot.revision + Duration::microseconds(1)
    }
}

fn quote_eligible_status(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "draft" | "review" | "accepted"
    )
}

fn missing_evidence_rejection(trial_decision: &TrialDecision) -> UpgradeRejection {
    match trial_decision {
        TrialDecision::Eligible { .. } => UpgradeRejection::TrialVoucherRequired,
        TrialDecision::NotEligible { .. } => UpgradeRejection::SettlementRequired,
    }
}

/// Evaluates whether this exact subscription can move to Standard using only
/// the durable server quote and recorded activation evidence.
pub fn evaluate_standard_upgrade(
    snapshot: &SubscriptionSnapshot,
    request: &StandardUpgradeRequest,
    quote: &ServerPriceQuote,
    evidence: &UpgradeEvidence,
) -> UpgradeEligibility {
    if request.account_branch_id.is_nil()
        || request.account_branch_id != snapshot.branch_id
    {
        return UpgradeEligibility::Rejected(UpgradeRejection::SubscriptionOutsideAccount {
            account_branch_id: request.account_branch_id,
            subscription_branch_id: snapshot.branch_id,
        });
    }
    if request.subscription_id != snapshot.subscription_id {
        return UpgradeEligibility::Rejected(UpgradeRejection::SubscriptionIdMismatch);
    }

    let Some(target_plan) = canonical_plan_id(&request.requested_plan_id) else {
        return UpgradeEligibility::Rejected(UpgradeRejection::UnknownPlan);
    };
    if target_plan != "shared" {
        return UpgradeEligibility::Rejected(UpgradeRejection::NotAnUpgrade {
            from: snapshot.plan_id.clone(),
            to: target_plan.to_string(),
        });
    }

    if snapshot.is_on_standard() {
        return UpgradeEligibility::AlreadyStandard {
            continuity: snapshot.clone(),
        };
    }

    // Every new transition must carry the exact server-priced quote that was
    // shown to the customer. A nil/missing quote is rejected instead of
    // minting one.
    let Some(quote_id) = request.quote_id.filter(|id| !id.is_nil()) else {
        return UpgradeEligibility::Rejected(UpgradeRejection::QuoteMismatch);
    };
    if quote.quote_id != quote_id
        || quote.customer_account_branch_id != request.account_branch_id
        || quote.seller_branch_id.is_nil()
        || canonical_plan_id(&quote.technical_plan_id) != Some("shared")
        || canonical_plan_id(&quote.sku) != Some("shared")
    {
        return UpgradeEligibility::Rejected(UpgradeRejection::QuoteMismatch);
    }

    match snapshot.canonical_plan_id() {
        Some("free") => {}
        Some(other) => {
            return UpgradeEligibility::Rejected(UpgradeRejection::NotAnUpgrade {
                from: other.to_string(),
                to: "shared".to_string(),
            })
        }
        None => return UpgradeEligibility::Rejected(UpgradeRejection::UnknownPlan),
    }

    if request.expected_revision != snapshot.revision {
        return UpgradeEligibility::Rejected(UpgradeRejection::RevisionConflict {
            expected: request.expected_revision,
            actual: snapshot.revision,
        });
    }
    if request.now >= quote.expires_at {
        return UpgradeEligibility::Rejected(UpgradeRejection::QuoteExpired {
            expired_at: quote.expires_at,
        });
    }
    if !quote_eligible_status(&quote.status) || quote.issued_at >= quote.expires_at {
        return UpgradeEligibility::Rejected(UpgradeRejection::QuoteMismatch);
    }
    if quote.total_minor == 0
        && quote.recurring_amount_minor == 0
        && quote.unit_amount_minor == 0
    {
        return UpgradeEligibility::Rejected(UpgradeRejection::PlanHasNoFixedPrice);
    }
    if quote.amount_due_today_minor > quote.total_minor
        || quote.recurring_amount_minor == 0
    {
        return UpgradeEligibility::Rejected(UpgradeRejection::QuoteMismatch);
    }
    if quote.term != request.term
        || !quote
            .currency
            .trim()
            .eq_ignore_ascii_case(request.currency.trim())
    {
        return UpgradeEligibility::Rejected(UpgradeRejection::PriceNotPublished {
            plan_id: "shared".to_string(),
            term: request.term,
            currency: request.currency.clone(),
        });
    }

    let trial_decision =
        decide_trial_eligibility(quote.trial_days, snapshot, request.now.clone());

    match &evidence.settlement {
        Some(SettlementEvidence::Declined { .. }) => {
            return UpgradeEligibility::Rejected(UpgradeRejection::PaymentDeclined)
        }
        Some(SettlementEvidence::Confirmed {
            amount_minor,
            currency,
            recorded_at,
            ..
        }) => {
            if *recorded_at > request.now
                || *amount_minor != quote.amount_due_today_minor
                || !currency
                    .trim()
                    .eq_ignore_ascii_case(quote.currency.trim())
            {
                return UpgradeEligibility::Rejected(UpgradeRejection::SettlementMismatch);
            }
            return UpgradeEligibility::PaidEligible {
                quote: quote.clone(),
                trial_decision,
            };
        }
        None => {}
    }

    if quote.trial_days.unwrap_or(0) > 0
        && quote.amount_due_today_minor == 0
        && matches!(&trial_decision, TrialDecision::Eligible { .. })
    {
        match &evidence.trial_voucher {
            Some(voucher)
                if voucher.trial_days > 0
                    && voucher.redeemed_at <= request.now
                    && voucher.trial_days <= 180 =>
            {
                let trial_days = voucher.trial_days;
                let trial_end = request.now + Duration::days(i64::from(trial_days));
                let quote = ServerPriceQuote {
                    trial_days: Some(trial_days),
                    ..quote.clone()
                };
                return UpgradeEligibility::TrialEligible {
                    quote,
                    trial_decision: TrialDecision::Eligible {
                        trial_days,
                        ends_at: trial_end.clone(),
                    },
                    trial_end,
                    voucher_reference: voucher.reference.clone(),
                };
            }
            Some(_) => {
                return UpgradeEligibility::Rejected(UpgradeRejection::SettlementMismatch)
            }
            None => {
                return UpgradeEligibility::Rejected(
                    missing_evidence_rejection(&trial_decision),
                )
            }
        }
    }

    match &trial_decision {
        TrialDecision::Eligible { .. } if quote.amount_due_today_minor > 0 => {
            UpgradeEligibility::Rejected(UpgradeRejection::SettlementRequired)
        }
        TrialDecision::Eligible { .. } => UpgradeEligibility::Rejected(
            UpgradeRejection::TrialVoucherRequired,
        ),
        TrialDecision::NotEligible { .. } => {
            UpgradeEligibility::Rejected(UpgradeRejection::SettlementRequired)
        }
    }
}

/// Produces the exact in-place mutation, or a no-op/rejection. Pricing, term,
/// expiry and activation evidence are always server records.
pub fn plan_standard_upgrade(
    snapshot: &SubscriptionSnapshot,
    request: &StandardUpgradeRequest,
    quote: &ServerPriceQuote,
    evidence: &UpgradeEvidence,
) -> StandardUpgradeDecision {
    match evaluate_standard_upgrade(snapshot, request, quote, evidence) {
        UpgradeEligibility::AlreadyStandard { continuity } => {
            StandardUpgradeDecision::AlreadyStandard(continuity)
        }
        UpgradeEligibility::Rejected(reason) => StandardUpgradeDecision::Rejected(reason),
        UpgradeEligibility::TrialEligible {
            quote,
            trial_decision,
            trial_end,
            voucher_reference,
        } => {
            let TrialDecision::Eligible { trial_days, .. } = trial_decision else {
                return StandardUpgradeDecision::Rejected(
                    UpgradeRejection::TrialDecisionRequired,
                );
            };
            let new_revision = next_revision(snapshot, &request.now);
            StandardUpgradeDecision::Apply(StandardUpgradeMutation {
                subscription_id: snapshot.subscription_id,
                org_id: snapshot.org_id,
                branch_id: snapshot.branch_id,
                from_plan_id: snapshot.plan_id.clone(),
                to_plan_id: "shared".to_string(),
                amount_minor: quote.recurring_amount_minor,
                currency: quote.currency.trim().to_ascii_uppercase(),
                term: quote.term,
                status: "trialing".to_string(),
                next_invoice_at: trial_end.clone(),
                trial_end: Some(trial_end.clone()),
                activation: ActivationBasis::EligibleTrial {
                    trial_days,
                    trial_ends_at: trial_end,
                    voucher_reference,
                },
                new_revision,
            })
        }
        UpgradeEligibility::PaidEligible { quote, .. } => {
            let reference = match evidence.settlement.as_ref() {
                Some(SettlementEvidence::Confirmed { reference, .. }) => reference.clone(),
                _ => {
                    return StandardUpgradeDecision::Rejected(
                        UpgradeRejection::SettlementRequired,
                    )
                }
            };
            let new_revision = next_revision(snapshot, &request.now);
            StandardUpgradeDecision::Apply(StandardUpgradeMutation {
                subscription_id: snapshot.subscription_id,
                org_id: snapshot.org_id,
                branch_id: snapshot.branch_id,
                from_plan_id: snapshot.plan_id.clone(),
                to_plan_id: "shared".to_string(),
                amount_minor: quote.recurring_amount_minor,
                currency: quote.currency.trim().to_ascii_uppercase(),
                term: quote.term,
                status: "active".to_string(),
                next_invoice_at: request.now.clone() + Duration::days(term_days(quote.term)),
                trial_end: None,
                activation: ActivationBasis::SettlementConfirmed {
                    amount_due_today_minor: quote.amount_due_today_minor,
                    quote_id: quote.quote_id,
                    settlement_reference: reference,
                },
                new_revision,
            })
        }
    }
}
