//! Private review state for the approvals queue (issue #3612).
//!
//! The review point keeps three materially different things apart:
//!
//! * a **private working note** — unfinished reasoning, visible only to the
//!   reviewer who wrote it, never part of the signed trail;
//! * a **decision reason** — required for reject/request-changes, signed with
//!   the decision and visible in the trail; and
//! * an **outward message** — the decision comment, visible to the requester
//!   and anyone allowed to read the trail.
//!
//! The note and the acknowledgement are scoped by tenant, case and the
//! server-derived actor. Switching cases cannot carry text across, and a
//! session refresh only restores the note for the same case because the key
//! includes the approval id.

use std::collections::HashMap;
use std::sync::{RwLockReadGuard, RwLockWriteGuard};

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::store::ApprovalStore;
use super::types::{
    ApprovalRecord, ApprovalStatus, PrivateNote, ReviewAcknowledgement, ReviewComparison,
    ReviewView, SignedDecision, StepKind,
};

/// One reviewer's private state for one approval. The default state is an
/// empty review point: no note has been written and nothing has been
/// acknowledged yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReviewerState {
    pub note: Option<PrivateNote>,
    pub acknowledgement: Option<ReviewAcknowledgement>,
}

impl ReviewerState {
    /// Saves the caller's working text against the version and decision count
    /// the client had on screen. A stale revision is preserved verbatim; only
    /// the comparison flags it, so no unfinished reasoning is lost.
    pub fn save_note(
        &mut self,
        record: &ApprovalRecord,
        text: &str,
        revision: &str,
        decision_count: usize,
        now: DateTime<Utc>,
    ) {
        let observed_revision = if revision.is_empty() {
            record.version_hash.clone()
        } else {
            revision.to_string()
        };
        let observed_count = decision_count.min(record.decisions.len());
        self.note = Some(PrivateNote {
            text: text.to_string(),
            revision: observed_revision,
            decision_count: observed_count,
            saved_at: now,
        });
    }

    pub fn clear_note(&mut self) {
        self.note = None;
    }

    /// Acknowledges the current revision and decision count. Both are checked
    /// against the record by the store; an acknowledgement for an older view
    /// is refused instead of being silently upgraded.
    pub fn acknowledge(
        &mut self,
        revision: &str,
        decision_count: usize,
        now: DateTime<Utc>,
    ) {
        self.acknowledgement = Some(ReviewAcknowledgement {
            revision: revision.to_string(),
            decision_count,
            acknowledged_at: now,
        });
    }

    #[must_use]
    pub fn requires_review(&self, record: &ApprovalRecord) -> bool {
        match &self.acknowledgement {
            Some(ack) => {
                ack.revision != record.version_hash
                    || ack.decision_count != record.decisions.len()
            }
            None => true,
        }
    }

    /// True when the reviewer already has private state that must be renewed
    /// before a consequential decision. A caller with no review state yet is
    /// not forced through an extra step (legacy API clients keep working).
    #[must_use]
    pub fn must_renew(&self, record: &ApprovalRecord) -> bool {
        if self.note.is_none() && self.acknowledgement.is_none() {
            return false;
        }
        self.requires_review(record)
    }

    /// Builds the review point for `actor`. Only this actor's note is cloned
    /// into the response; peer decisions come from the signed trail.
    #[must_use]
    pub fn view(
        &self,
        record: &ApprovalRecord,
        actor: &str,
        now: DateTime<Utc>,
    ) -> ReviewView {
        let requires_review = self.requires_review(record);
        let note_revision = self.note.as_ref().map(|note| note.revision.clone());
        let note_decision_count = self.note.as_ref().map(|note| note.decision_count);
        let revision_changed = note_revision
            .as_ref()
            .is_some_and(|revision| revision != &record.version_hash);
        let note_stale = self.note.as_ref().is_some_and(|note| {
            note.revision != record.version_hash
                || note.decision_count != record.decisions.len()
        });

        // A peer decision is only compared against what this reviewer had
        // already acknowledged (or saved). Older decisions are not repeated.
        let baseline = self
            .note
            .as_ref()
            .map(|note| note.decision_count)
            .into_iter()
            .chain(
                self.acknowledgement
                    .as_ref()
                    .map(|ack| ack.decision_count),
            )
            .max()
            .unwrap_or(0);
        let new_decisions: Vec<SignedDecision> = record
            .decisions
            .iter()
            .skip(baseline)
            .filter(|decision| decision.actor != actor)
            .cloned()
            .collect();
        let other_reviewer_acted = !new_decisions.is_empty();

        let your_decision = record
            .decisions
            .iter()
            .rev()
            .find(|decision| decision.actor == actor)
            .cloned();

        ReviewView {
            approval_id: record.id,
            viewer: actor.to_string(),
            status: record.status,
            current_revision: record.version_hash.clone(),
            current_decision_count: record.decisions.len(),
            private_note: self.note.clone(),
            acknowledged: self.acknowledgement.is_some(),
            acknowledged_at: self
                .acknowledgement
                .as_ref()
                .map(|ack| ack.acknowledged_at),
            requires_review,
            permitted_actions: permitted_actions(record, actor, requires_review, now),
            your_decision,
            comparison: ReviewComparison {
                note_revision,
                current_revision: record.version_hash.clone(),
                note_decision_count,
                current_decision_count: record.decisions.len(),
                revision_changed,
                note_stale,
                other_reviewer_acted,
                new_decisions,
            },
        }
    }
}

fn review_key(tenant: &str, id: Uuid, actor: &str) -> (String, Uuid, String) {
    (tenant.to_string(), id, actor.to_string())
}

/// Review state lives with the reviewer model, not with the workflow engine.
/// Every method is tenant- and actor-scoped; the record lookup uses the same
/// tenant-scoped store access as the rest of the approval API.
impl ApprovalStore {
    fn review_read(
        &self,
    ) -> Result<RwLockReadGuard<'_, HashMap<(String, Uuid, String), ReviewerState>>, String> {
        self.reviews
            .read()
            .map_err(|_| "approval review store lock poisoned".to_string())
    }

    fn review_write(
        &self,
    ) -> Result<RwLockWriteGuard<'_, HashMap<(String, Uuid, String), ReviewerState>>, String> {
        self.reviews
            .write()
            .map_err(|_| "approval review store lock poisoned".to_string())
    }

    /// Read the caller's private review point. The record lookup is tenant
    /// scoped; the returned note comes only from the `(tenant, case, actor)`
    /// key, so a session refresh can restore it but another case cannot.
    pub fn review(&self, tenant: &str, id: Uuid, actor: &str) -> Result<ReviewView, String> {
        let record = self
            .get(tenant, id)?
            .ok_or_else(|| "approval not found".to_string())?;
        let reviews = self.review_read()?;
        let state = reviews
            .get(&review_key(tenant, id, actor))
            .cloned()
            .unwrap_or_default();
        Ok(state.view(&record, actor, Utc::now()))
    }

    /// Saves only the caller's private working note. `revision` and
    /// `decision_count` are the values the UI had on screen; storing them
    /// unchanged lets the next read show a real comparison instead of
    /// pretending the note was written against the current case.
    pub fn save_private_note(
        &self,
        tenant: &str,
        id: Uuid,
        actor: &str,
        text: &str,
        revision: &str,
        decision_count: usize,
    ) -> Result<ReviewView, String> {
        if text.len() > 10_000 {
            return Err("note_too_long".to_string());
        }
        let record = self
            .get(tenant, id)?
            .ok_or_else(|| "approval not found".to_string())?;
        if record.status.is_immutable() {
            return Err("published approval is immutable".to_string());
        }
        let now = Utc::now();
        let mut reviews = self.review_write()?;
        let state = reviews
            .entry(review_key(tenant, id, actor))
            .or_default();
        state.save_note(&record, text, revision, decision_count, now);
        Ok(state.view(&record, actor, now))
    }

    pub fn clear_private_note(
        &self,
        tenant: &str,
        id: Uuid,
        actor: &str,
    ) -> Result<ReviewView, String> {
        let record = self
            .get(tenant, id)?
            .ok_or_else(|| "approval not found".to_string())?;
        let now = Utc::now();
        let mut reviews = self.review_write()?;
        let state = reviews
            .entry(review_key(tenant, id, actor))
            .or_default();
        state.clear_note();
        Ok(state.view(&record, actor, now))
    }

    /// Acknowledges exactly the revision and decision count the caller has
    /// just seen. A stale body is refused so a peer decision cannot be missed.
    pub fn acknowledge_review(
        &self,
        tenant: &str,
        id: Uuid,
        actor: &str,
        revision: &str,
        decision_count: usize,
    ) -> Result<ReviewView, String> {
        let record = self
            .get(tenant, id)?
            .ok_or_else(|| "approval not found".to_string())?;
        if revision != record.version_hash || decision_count != record.decisions.len() {
            return Err("stale_review".to_string());
        }
        let now = Utc::now();
        let mut reviews = self.review_write()?;
        let state = reviews
            .entry(review_key(tenant, id, actor))
            .or_default();
        state.acknowledge(revision, decision_count, now);
        Ok(state.view(&record, actor, now))
    }

    /// Refuses a consequential decision when this reviewer has private state
    /// that is older than the current case. No state means a legacy caller and
    /// is left to the engine's own version and assignment checks.
    pub fn ensure_renewed_review(
        &self,
        tenant: &str,
        id: Uuid,
        actor: &str,
    ) -> Result<(), String> {
        let record = self
            .get(tenant, id)?
            .ok_or_else(|| "approval not found".to_string())?;
        let reviews = self.review_read()?;
        let state = reviews
            .get(&review_key(tenant, id, actor))
            .cloned()
            .unwrap_or_default();
        if state.must_renew(&record) {
            return Err("review_required".to_string());
        }
        Ok(())
    }
}

/// Actions the UI may offer at the review point. This mirrors the checks in
/// `engine::apply_decision`; the API enforces them again, so the list cannot
/// grant authority on its own.
fn permitted_actions(
    record: &ApprovalRecord,
    actor: &str,
    requires_review: bool,
    now: DateTime<Utc>,
) -> Vec<String> {
    let mut actions = vec!["save_note".to_string()];
    if record.status.is_immutable() {
        return actions;
    }
    actions.push("acknowledge".to_string());
    actions.push("verify".to_string());
    let live = matches!(
        record.status,
        ApprovalStatus::InReview | ApprovalStatus::AwaitingSignature
    );
    let assigned = record
        .effective_assignees(now)
        .iter()
        .any(|assignee| assignee == actor);
    if live && assigned && actor != record.owner && !requires_review {
        actions.push("approve".to_string());
        actions.push("reject".to_string());
        actions.push("request_changes".to_string());
        if record.current_step().map(|step| step.kind) == Some(StepKind::Signature) {
            actions.push("sign".to_string());
        }
    }
    if record.status == ApprovalStatus::Signed {
        actions.push("publish".to_string());
    }
    actions
}
