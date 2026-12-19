//! Trial decision, snapshot application and idempotency for the Standard
//! upgrade flow (#4235).

use super::upgrade::*;
use chrono::{DateTime, Duration, Utc};
use std::collections::HashMap;
use uuid::Uuid;

pub fn decide_trial_eligibility(
    trial_days: Option<u32>,
    snapshot: &SubscriptionSnapshot,
    now: DateTime<Utc>,
) -> TrialDecision {
    if let Some(ends_at) = snapshot
        .trial_end
        .as_ref()
        .filter(|end| **end > now)
        .cloned()
    {
        return TrialDecision::NotEligible {
            reason: TrialIneligibility::AlreadyInTrial { ends_at },
        };
    }
    if snapshot.status.eq_ignore_ascii_case("trialing")
        && snapshot.trial_end.is_none()
    {
        return TrialDecision::NotEligible {
            reason: TrialIneligibility::PreviouslyUsed {
                previous_trial_end: snapshot.previous_trial_end.clone().unwrap_or(now),
            },
        };
    }
    let Some(days) = trial_days.filter(|days| *days > 0) else {
        return TrialDecision::NotEligible {
            reason: TrialIneligibility::NotOffered,
        };
    };
    if let Some(previous_trial_end) = snapshot.previous_trial_end.clone().or_else(|| {
        snapshot
            .trial_end
            .as_ref()
            .filter(|end| **end <= now)
            .cloned()
    }) {
        return TrialDecision::NotEligible {
            reason: TrialIneligibility::PreviouslyUsed { previous_trial_end },
        };
    }
    TrialDecision::Eligible {
        trial_days: days,
        ends_at: now + Duration::days(days as i64),
    }
}

/// Applies only the target subscription's mutation and returns the new
/// snapshot; unrelated subscriptions in the same branch are never touched.
pub fn apply_upgrade_mutation(
    snapshot: &SubscriptionSnapshot,
    decision: &StandardUpgradeDecision,
) -> Option<SubscriptionSnapshot> {
    let StandardUpgradeDecision::Apply(mutation) = decision else {
        return None;
    };
    if mutation.subscription_id != snapshot.subscription_id
        || mutation.branch_id != snapshot.branch_id
        || mutation.org_id != snapshot.org_id
        || mutation.from_plan_id != snapshot.plan_id
    {
        return None;
    }
    Some(SubscriptionSnapshot {
        subscription_id: snapshot.subscription_id,
        org_id: snapshot.org_id,
        branch_id: snapshot.branch_id,
        plan_id: mutation.to_plan_id.clone(),
        status: mutation.status.clone(),
        revision: mutation.new_revision.clone(),
        amount_minor: mutation.amount_minor,
        currency: mutation.currency.clone(),
        term: mutation.term,
        trial_end: mutation.trial_end.clone(),
        previous_trial_end: snapshot
            .previous_trial_end
            .clone()
            .or_else(|| snapshot.trial_end.clone()),
    })
}

/// Idempotency ledger around the pure decision: the same key and subscription
/// returns the first decision without producing a second mutation; reusing a
/// key for another subscription is rejected.
#[derive(Debug, Default)]
pub struct StandardUpgradeLedger {
    receipts: HashMap<(Uuid, String), (Uuid, StandardUpgradeDecision)>,
}

impl StandardUpgradeLedger {
    fn key(request: &StandardUpgradeRequest) -> (Uuid, String) {
        (
            request.account_branch_id,
            request.idempotency_key.trim().to_string(),
        )
    }

    pub fn execute(
        &mut self,
        request: &StandardUpgradeRequest,
        decision: StandardUpgradeDecision,
    ) -> StandardUpgradeDecision {
        if request.idempotency_key.trim().is_empty() {
            return StandardUpgradeDecision::Rejected(UpgradeRejection::EmptyIdempotencyKey);
        }
        let key = Self::key(request);
        if let Some((subscription_id, stored)) = self.receipts.get(&key) {
            if *subscription_id != request.subscription_id {
                return StandardUpgradeDecision::Rejected(
                    UpgradeRejection::IdempotencyKeyReused {
                        existing_subscription_id: *subscription_id,
                    },
                );
            }
            return stored.clone();
        }
        if matches!(decision, StandardUpgradeDecision::Rejected(_)) {
            return decision;
        }
        self.receipts
            .insert(key, (request.subscription_id, decision.clone()));
        decision
    }

    pub fn receipt(&self, idempotency_key: &str) -> Option<&StandardUpgradeDecision> {
        let key = idempotency_key.trim();
        self.receipts
            .iter()
            .find(|((_, stored_key), _)| stored_key.as_str() == key)
            .map(|(_, (_, decision))| decision)
    }
}
