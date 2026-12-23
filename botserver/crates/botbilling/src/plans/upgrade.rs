//! Standard (the public name of the existing `shared` tier) in-place upgrade
//! policy (#4235). Pure: no database, no browser arithmetic.

use super::upgrade_flow::decide_trial_eligibility;
use crate::{BillingPeriod, PlanConfig, PlanPrice};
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

/// Recovers the technical plan id from the persisted `billing_recurring`
/// description (the table has no plan column) and its amount fallback.
pub fn infer_plan_id_from_recurring(description: Option<&str>, amount_minor: u64) -> String {
    let lowered = description.unwrap_or("").to_ascii_lowercase();
    if lowered.contains("private") {
        return "private-cloud".to_string();
    }
    if lowered.contains("standard") || lowered.contains("shared") {
        return "shared".to_string();
    }
    if lowered.contains("free") {
        return "free".to_string();
    }
    if amount_minor > 0 {
        "shared".to_string()
    } else {
        "free".to_string()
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
    pub quote_expires_at: Option<DateTime<Utc>>,
    pub idempotency_key: String,
    pub now: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerPriceQuote {
    pub quote_id: Uuid,
    pub technical_plan_id: String,
    pub display_name: String,
    pub term: BillingPeriod,
    pub currency: String,
    pub recurring_amount_minor: u64,
    pub amount_due_today_minor: u64,
    pub trial_days: Option<u32>,
    pub expires_at: Option<DateTime<Utc>>,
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
    QuoteMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivationBasis {
    EligibleTrial {
        trial_days: u32,
        trial_ends_at: DateTime<Utc>,
    },
    SettlementConfirmed {
        amount_due_today_minor: u64,
        quote_id: Uuid,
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

/// Evaluates whether this exact subscription can move to Standard and what
/// the server-computed price/trial would be. Existing Standard/Shared
/// subscriptions return their unchanged continuity snapshot.
pub fn evaluate_standard_upgrade(
    plan: &PlanConfig,
    snapshot: &SubscriptionSnapshot,
    request: &StandardUpgradeRequest,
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

    // Every new transition must carry the server-priced quote that was shown
    // to the customer. A nil/missing quote is rejected instead of minting one.
    if !matches!(request.quote_id, Some(id) if !id.is_nil()) {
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
        None => {
            return UpgradeEligibility::Rejected(UpgradeRejection::UnknownPlan)
        }
    }

    if request.expected_revision != snapshot.revision {
        return UpgradeEligibility::Rejected(UpgradeRejection::RevisionConflict {
            expected: request.expected_revision,
            actual: snapshot.revision,
        });
    }
    if let Some(expired_at) = request
        .quote_expires_at
        .as_ref()
        .filter(|at| request.now >= **at)
        .cloned()
    {
        return UpgradeEligibility::Rejected(UpgradeRejection::QuoteExpired { expired_at });
    }

    let PlanPrice::Fixed {
        amount,
        currency,
        period,
    } = &plan.price
    else {
        return UpgradeEligibility::Rejected(UpgradeRejection::PlanHasNoFixedPrice);
    };
    if *period != request.term
        || !currency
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
        decide_trial_eligibility(plan.trial_days, snapshot, request.now.clone());
    let trial_ends_at = match &trial_decision {
        TrialDecision::Eligible { ends_at, .. } => Some(ends_at.clone()),
        TrialDecision::NotEligible { .. } => None,
    };
    let trial_days = match &trial_decision {
        TrialDecision::Eligible { trial_days, .. } => Some(*trial_days),
        TrialDecision::NotEligible { .. } => None,
    };
    let quote = ServerPriceQuote {
        quote_id: request
            .quote_id
            .expect("quote_id validated before pricing"),
        technical_plan_id: "shared".to_string(),
        display_name: if plan.name.trim().is_empty() {
            "Standard".to_string()
        } else {
            plan.name.clone()
        },
        term: *period,
        currency: currency.trim().to_ascii_uppercase(),
        recurring_amount_minor: *amount,
        amount_due_today_minor: if trial_ends_at.is_some() { 0 } else { *amount },
        trial_days,
        expires_at: request.quote_expires_at.clone(),
    };

    match trial_ends_at {
        Some(trial_end) => UpgradeEligibility::TrialEligible {
            quote,
            trial_decision,
            trial_end,
        },
        None => UpgradeEligibility::PaidEligible {
            quote,
            trial_decision,
        },
    }
}

/// Produces the exact in-place mutation, or a no-op/rejection. Pricing and
/// trial eligibility are always taken from the server-plan and request; the
/// client only supplies selection, revision, quote and idempotency keys.
pub fn plan_standard_upgrade(
    plan: &PlanConfig,
    snapshot: &SubscriptionSnapshot,
    request: &StandardUpgradeRequest,
) -> StandardUpgradeDecision {
    match evaluate_standard_upgrade(plan, snapshot, request) {
        UpgradeEligibility::AlreadyStandard { continuity } => {
            StandardUpgradeDecision::AlreadyStandard(continuity)
        }
        UpgradeEligibility::Rejected(reason) => StandardUpgradeDecision::Rejected(reason),
        UpgradeEligibility::TrialEligible {
            quote,
            trial_decision,
            trial_end,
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
                currency: quote.currency,
                term: quote.term,
                status: "trialing".to_string(),
                next_invoice_at: trial_end.clone(),
                trial_end: Some(trial_end.clone()),
                activation: ActivationBasis::EligibleTrial {
                    trial_days,
                    trial_ends_at: trial_end,
                },
                new_revision,
            })
        }
        UpgradeEligibility::PaidEligible { quote, .. } => {
            let new_revision = next_revision(snapshot, &request.now);
            StandardUpgradeDecision::Apply(StandardUpgradeMutation {
                subscription_id: snapshot.subscription_id,
                org_id: snapshot.org_id,
                branch_id: snapshot.branch_id,
                from_plan_id: snapshot.plan_id.clone(),
                to_plan_id: "shared".to_string(),
                amount_minor: quote.recurring_amount_minor,
                currency: quote.currency,
                term: quote.term,
                status: "active".to_string(),
                next_invoice_at: request.now.clone() + Duration::days(term_days(quote.term)),
                trial_end: None,
                activation: ActivationBasis::SettlementConfirmed {
                    amount_due_today_minor: quote.amount_due_today_minor,
                    quote_id: quote.quote_id,
                },
                new_revision,
            })
        }
    }
}


