//! Pure entitlement/collection state machine (#4234).
//!
//! Collection policy (payment retries, grace, cancellation scheduling) is kept
//! separate from provisioning access so a failed card never deletes a bot or
//! rewrites a settled financial document. Lifecycle events are applied once per
//! event id, after the business transaction commits.

use super::*;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessState {
    Trial,
    Active,
    PastDue,
    Grace,
    CancelledAtPeriodEnd,
    Cancelled,
    Paused,
    Unpaid,
    Incomplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionState {
    Current,
    Retrying,
    Grace,
    CancelPending,
    Cancelled,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitlementSnapshot {
    pub subscription_id: Uuid,
    pub access: AccessState,
    pub collection: CollectionState,
    pub period_end: Option<DateTime<Utc>>,
    pub grace_until: Option<DateTime<Utc>>,
    pub cancel_at: Option<DateTime<Utc>>,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntitlementInput {
    pub subscription_id: Uuid,
    pub status: SubscriptionStatus,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub trial_end: Option<DateTime<Utc>>,
    pub grace_until: Option<DateTime<Utc>>,
    pub cancel_at_period_end: bool,
    pub canceled_at: Option<DateTime<Utc>>,
    pub now: DateTime<Utc>,
}

pub fn entitlement_snapshot(input: &EntitlementInput) -> EntitlementSnapshot {
    let cancel_at = if input.cancel_at_period_end {
        Some(input.period_end)
    } else {
        input.canceled_at
    };
    let in_grace = input
        .grace_until
        .as_ref()
        .map(|until| until > &input.now)
        .unwrap_or(false);

    let (access, collection) = match input.status {
        SubscriptionStatus::Trialing => {
            let trial_end = input.trial_end.as_ref().unwrap_or(&input.period_end);
            if trial_end > &input.now {
                (AccessState::Trial, CollectionState::Current)
            } else {
                (AccessState::PastDue, CollectionState::Retrying)
            }
        }
        SubscriptionStatus::Active => {
            if let Some(cancel_at) = cancel_at.as_ref() {
                if cancel_at <= &input.now {
                    (AccessState::Cancelled, CollectionState::Cancelled)
                } else if input.cancel_at_period_end {
                    (AccessState::CancelledAtPeriodEnd, CollectionState::CancelPending)
                } else {
                    (AccessState::Active, CollectionState::Current)
                }
            } else {
                (AccessState::Active, CollectionState::Current)
            }
        }
        SubscriptionStatus::PastDue => {
            if in_grace {
                (AccessState::Grace, CollectionState::Grace)
            } else {
                (AccessState::PastDue, CollectionState::Retrying)
            }
        }
        SubscriptionStatus::Canceled => {
            if cancel_at.as_ref().map(|at| at > &input.now).unwrap_or(false) {
                (AccessState::CancelledAtPeriodEnd, CollectionState::CancelPending)
            } else {
                (AccessState::Cancelled, CollectionState::Cancelled)
            }
        }
        SubscriptionStatus::Paused => (AccessState::Paused, CollectionState::Paused),
        SubscriptionStatus::Unpaid => (AccessState::Unpaid, CollectionState::Retrying),
        SubscriptionStatus::Incomplete | SubscriptionStatus::IncompleteExpired => {
            (AccessState::Incomplete, CollectionState::Retrying)
        }
    };

    EntitlementSnapshot {
        subscription_id: input.subscription_id,
        access,
        collection,
        period_end: Some(input.period_end.clone()),
        grace_until: input.grace_until.clone(),
        cancel_at,
        revision: 0,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleEventRecord {
    pub event_id: String,
    pub subscription_id: Uuid,
    pub event_type: LifecycleEventType,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifecycleApplyError {
    EmptyEventId,
    SubscriptionMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifecycleApplyOutcome {
    Applied(EntitlementSnapshot),
    Duplicate(EntitlementSnapshot),
}

/// Idempotent lifecycle event log. A duplicate event id returns the previously
/// published snapshot unchanged, and an event only advances the revision once.
#[derive(Debug, Default)]
pub struct EntitlementEventLog {
    applied: HashMap<String, Uuid>,
    snapshots: HashMap<Uuid, EntitlementSnapshot>,
}

impl EntitlementEventLog {
    pub fn apply_event(
        &mut self,
        event: &LifecycleEventRecord,
        next: EntitlementSnapshot,
    ) -> Result<LifecycleApplyOutcome, LifecycleApplyError> {
        if event.event_id.trim().is_empty() {
            return Err(LifecycleApplyError::EmptyEventId);
        }
        if event.subscription_id != next.subscription_id {
            return Err(LifecycleApplyError::SubscriptionMismatch);
        }
        if let Some(owner) = self.applied.get(&event.event_id) {
            if *owner != event.subscription_id {
                return Err(LifecycleApplyError::SubscriptionMismatch);
            }
            let current = self
                .snapshots
                .get(&event.subscription_id)
                .cloned()
                .unwrap_or(next);
            return Ok(LifecycleApplyOutcome::Duplicate(current));
        }
        let revision = self
            .snapshots
            .get(&event.subscription_id)
            .map(|snapshot| snapshot.revision + 1)
            .unwrap_or(1);
        let mut snapshot = next;
        snapshot.revision = revision;
        self.applied
            .insert(event.event_id.clone(), event.subscription_id);
        self.snapshots
            .insert(event.subscription_id, snapshot.clone());
        Ok(LifecycleApplyOutcome::Applied(snapshot))
    }

    pub fn snapshot(&self, subscription_id: Uuid) -> Option<&EntitlementSnapshot> {
        self.snapshots.get(&subscription_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(status: SubscriptionStatus, now: DateTime<Utc>) -> EntitlementInput {
        EntitlementInput {
            subscription_id: Uuid::from_bytes([1; 16]),
            status,
            period_start: now - Duration::days(10),
            period_end: now + Duration::days(20),
            trial_end: None,
            grace_until: None,
            cancel_at_period_end: false,
            canceled_at: None,
            now,
        }
    }

    #[test]
    fn trial_active_past_due_grace_and_cancellation_have_distinct_states() {
        let now = Utc::now();
        let mut trial = input(SubscriptionStatus::Trialing, now);
        trial.trial_end = Some(now + Duration::days(3));
        let snap = entitlement_snapshot(&trial);
        assert_eq!(snap.access, AccessState::Trial);
        assert_eq!(snap.collection, CollectionState::Current);

        let active = entitlement_snapshot(&input(SubscriptionStatus::Active, now));
        assert_eq!(active.access, AccessState::Active);
        assert_eq!(active.collection, CollectionState::Current);

        let past_due = entitlement_snapshot(&input(SubscriptionStatus::PastDue, now));
        assert_eq!(past_due.access, AccessState::PastDue);
        assert_eq!(past_due.collection, CollectionState::Retrying);

        let mut grace = input(SubscriptionStatus::PastDue, now);
        grace.grace_until = Some(now + Duration::days(3));
        let grace_snap = entitlement_snapshot(&grace);
        assert_eq!(grace_snap.access, AccessState::Grace);
        assert_eq!(grace_snap.collection, CollectionState::Grace);

        let mut scheduled = input(SubscriptionStatus::Active, now);
        scheduled.cancel_at_period_end = true;
        let scheduled_snap = entitlement_snapshot(&scheduled);
        assert_eq!(scheduled_snap.access, AccessState::CancelledAtPeriodEnd);
        assert_eq!(scheduled_snap.collection, CollectionState::CancelPending);
        assert_eq!(scheduled_snap.cancel_at, Some(scheduled.period_end));

        let mut effective = input(SubscriptionStatus::Active, now);
        effective.cancel_at_period_end = true;
        effective.canceled_at = Some(now - Duration::seconds(1));
        effective.period_end = now - Duration::seconds(1);
        let effective_snap = entitlement_snapshot(&effective);
        assert_eq!(effective_snap.access, AccessState::Cancelled);
        assert_eq!(effective_snap.collection, CollectionState::Cancelled);
    }

    #[test]
    fn lifecycle_events_are_idempotent_and_reactivation_advances_once() {
        let now = Utc::now();
        let mut log = EntitlementEventLog::default();
        let next = entitlement_snapshot(&input(SubscriptionStatus::Active, now));
        let event = LifecycleEventRecord {
            event_id: "evt_lifecycle_1".to_string(),
            subscription_id: next.subscription_id,
            event_type: LifecycleEventType::Activated,
            occurred_at: now,
        };
        let first = log.apply_event(&event, next.clone()).expect("applies");
        let LifecycleApplyOutcome::Applied(applied) = first else {
            panic!("first event applies");
        };
        assert_eq!(applied.revision, 1);

        let duplicate = log.apply_event(&event, next.clone()).expect("dedup");
        assert_eq!(duplicate, LifecycleApplyOutcome::Duplicate(applied.clone()));

        let reactivated = LifecycleEventRecord {
            event_id: "evt_lifecycle_2".to_string(),
            event_type: LifecycleEventType::Resumed,
            ..event.clone()
        };
        let LifecycleApplyOutcome::Applied(second) =
            log.apply_event(&reactivated, next).expect("applies")
        else {
            panic!("reactivation applies");
        };
        assert_eq!(second.revision, 2);

        let empty = LifecycleEventRecord {
            event_id: " ".to_string(),
            ..event
        };
        assert_eq!(
            log.apply_event(&empty, applied),
            Err(LifecycleApplyError::EmptyEventId)
        );
    }

    #[test]
    fn cancel_at_period_end_ignores_the_request_timestamp() {
        let now = Utc::now();
        let mut scheduled = input(SubscriptionStatus::Active, now);
        scheduled.cancel_at_period_end = true;
        scheduled.canceled_at = Some(now - Duration::days(5));
        let snap = entitlement_snapshot(&scheduled);
        assert_eq!(snap.cancel_at, Some(scheduled.period_end));
        assert_eq!(snap.access, AccessState::CancelledAtPeriodEnd);
        assert_eq!(snap.collection, CollectionState::CancelPending);

        let mut immediate = input(SubscriptionStatus::Active, now);
        immediate.canceled_at = Some(now - Duration::seconds(1));
        let immediate_snap = entitlement_snapshot(&immediate);
        assert_eq!(immediate_snap.access, AccessState::Cancelled);
        assert_eq!(immediate_snap.collection, CollectionState::Cancelled);
    }

    #[test]
    fn an_event_id_cannot_be_replayed_onto_another_subscription() {
        let now = Utc::now();
        let mut log = EntitlementEventLog::default();
        let first = entitlement_snapshot(&input(SubscriptionStatus::Active, now));
        let event = LifecycleEventRecord {
            event_id: "evt_shared_1".to_string(),
            subscription_id: first.subscription_id,
            event_type: LifecycleEventType::Activated,
            occurred_at: now,
        };
        assert!(log.apply_event(&event, first.clone()).is_ok());

        let mut other_input = input(SubscriptionStatus::Active, now);
        other_input.subscription_id = Uuid::from_bytes([2; 16]);
        let other_snapshot = entitlement_snapshot(&other_input);
        let mismatched = LifecycleEventRecord {
            subscription_id: other_snapshot.subscription_id,
            ..event
        };
        assert_eq!(
            log.apply_event(&mismatched, other_snapshot),
            Err(LifecycleApplyError::SubscriptionMismatch)
        );
    }
}
