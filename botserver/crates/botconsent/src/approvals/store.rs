//! In-memory persistence for typed approval records.
//!
//! A workflow slice intentionally needs no migration: records live for the
//! process lifetime, which is enough to exercise routing, SLA, delegation,
//! signed decisions and publishing end-to-end. A future persistent backend
//! can replace this store without changing the workflow engine or API.

use std::collections::HashMap;
use std::sync::RwLock;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::engine;
use super::revision::RevisionRegistry;
use super::review::ReviewerState;
use super::signing::{verify_decision, version_hash};
use super::types::{
    ApprovalRecord, ApprovalStatus, ApprovalStep, DecisionKind, Delegation, PublishedArtifact,
    SlaEvent,
};

pub struct ApprovalStore {
    /// Tenant-scoped records. A bare id must never address another tenant's
    /// approval: every lookup carries the caller's server-derived tenant.
    records: RwLock<HashMap<(String, Uuid), ApprovalRecord>>,
    /// Private review state keyed by tenant, case and the server-derived actor.
    /// A note can never be read through another case or another actor's key.
    pub(super) reviews: RwLock<HashMap<(String, Uuid, String), ReviewerState>>,
    /// Exact document revision bound to each approval (issue #3476).
    pub(super) revisions: RevisionRegistry,
    secret: Vec<u8>,
}

fn key(tenant: &str, id: Uuid) -> (String, Uuid) {
    (tenant.to_string(), id)
}

/// Signing key comes from the environment when configured; otherwise a fresh
/// per-process random key is generated. No credential is hardcoded.
fn signing_secret() -> Vec<u8> {
    match std::env::var("GB_APPROVALS_SIGNING_KEY") {
        Ok(value) if !value.is_empty() => value.into_bytes(),
        _ => Uuid::new_v4().as_bytes().to_vec(),
    }
}

impl Default for ApprovalStore {
    fn default() -> Self {
        Self::new()
    }
}

impl ApprovalStore {
    #[must_use]
    pub fn new() -> Self {
        Self {
            records: RwLock::new(HashMap::new()),
            reviews: RwLock::new(HashMap::new()),
            revisions: RevisionRegistry::default(),
            secret: signing_secret(),
        }
    }

    fn read(
        &self,
    ) -> Result<std::sync::RwLockReadGuard<'_, HashMap<(String, Uuid), ApprovalRecord>>, String>
    {
        self.records
            .read()
            .map_err(|_| "approval store lock poisoned".to_string())
    }

    fn write(
        &self,
    ) -> Result<std::sync::RwLockWriteGuard<'_, HashMap<(String, Uuid), ApprovalRecord>>, String>
    {
        self.records
            .write()
            .map_err(|_| "approval store lock poisoned".to_string())
    }

    pub fn create(
        &self,
        tenant: &str,
        doc_id: &str,
        doc_class: &str,
        title: &str,
        owner: &str,
        content: &str,
    ) -> Result<ApprovalRecord, String> {
        let hash = version_hash(content.as_bytes());
        let mut record = engine::blank_record(tenant, doc_id, doc_class, owner, &hash);
        record.title = title.to_string();
        let mut records = self.write()?;
        records.insert(key(tenant, record.id), record.clone());
        Ok(record)
    }

    pub fn get(&self, tenant: &str, id: Uuid) -> Result<Option<ApprovalRecord>, String> {
        Ok(self.read()?.get(&key(tenant, id)).cloned())
    }

    fn review_read(
        &self,
    ) -> Result<std::sync::RwLockReadGuard<'_, HashMap<(String, Uuid, String), ReviewerState>>, String>
    {
        self.reviews
            .read()
            .map_err(|_| "approval review store lock poisoned".to_string())
    }

    fn review_write(
        &self,
    ) -> Result<std::sync::RwLockWriteGuard<'_, HashMap<(String, Uuid, String), ReviewerState>>, String>
    {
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

    /// Lists only the caller's tenant. A global dump would leak every
    /// organisation's documents and trails to any authenticated user.
    pub fn list(&self, tenant: &str) -> Result<Vec<ApprovalRecord>, String> {
        let mut rows: Vec<ApprovalRecord> = self
            .read()?
            .values()
            .filter(|record| record.tenant == tenant)
            .cloned()
            .collect();
        rows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(rows)
    }

    /// Pending approvals for a person/team within one tenant, after applying
    /// delegations. Used by the dashboard and by chat status queries.
    pub fn pending_for(&self, tenant: &str, actor: &str) -> Result<Vec<ApprovalRecord>, String> {
        let now = Utc::now();
        let mut rows: Vec<ApprovalRecord> = self
            .read()?
            .values()
            .filter(|record| {
                record.tenant == tenant
                    && matches!(
                        record.status,
                        ApprovalStatus::InReview | ApprovalStatus::AwaitingSignature
                    )
                    && record
                        .effective_assignees(now)
                        .iter()
                        .any(|name| name == actor)
            })
            .cloned()
            .collect();
        rows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(rows)
    }

    pub fn set_route(
        &self,
        tenant: &str,
        id: Uuid,
        route: Vec<ApprovalStep>,
        message: &str,
        due_at: Option<DateTime<Utc>>,
    ) -> Result<ApprovalRecord, String> {
        let now = Utc::now();
        let mut records = self.write()?;
        let record = records
            .get_mut(&key(tenant, id))
            .ok_or("approval not found".to_string())?;
        engine::start_route(record, route, message, due_at, now)?;
        Ok(record.clone())
    }

    /// Delegation always binds `from` to the authenticated caller at the API
    /// layer; the store only accepts a delegation whose `from` already belongs
    /// to this tenant record's route, so it cannot be used to impersonate a
    /// third party.
    pub fn delegate(
        &self,
        tenant: &str,
        id: Uuid,
        delegation: Delegation,
    ) -> Result<ApprovalRecord, String> {
        let mut records = self.write()?;
        let record = records
            .get_mut(&key(tenant, id))
            .ok_or("approval not found".to_string())?;
        if record.status.is_immutable() {
            return Err("published approval is immutable".to_string());
        }
        if !record
            .route
            .iter()
            .any(|step| step.approvers.iter().any(|name| name == &delegation.from))
        {
            return Err("delegator is not an assignee".to_string());
        }
        record.delegations.push(delegation);
        record.updated_at = Utc::now();
        Ok(record.clone())
    }

    pub fn decide(
        &self,
        tenant: &str,
        id: Uuid,
        actor: &str,
        kind: DecisionKind,
        reason: &str,
        comment: &str,
        expected_hash: Option<&str>,
    ) -> Result<ApprovalRecord, String> {
        let now = Utc::now();
        let mut records = self.write()?;
        let record = records
            .get_mut(&key(tenant, id))
            .ok_or("approval not found".to_string())?;
        engine::apply_decision(
            record,
            &self.secret,
            actor,
            kind,
            reason,
            comment,
            expected_hash,
            now,
        )?;
        Ok(record.clone())
    }

    /// Explicit e-signature step: only legal on a signature step, produces the
    /// same signed decision event and sets the signed status.
    pub fn sign(
        &self,
        tenant: &str,
        id: Uuid,
        actor: &str,
        comment: &str,
    ) -> Result<ApprovalRecord, String> {
        let mut records = self.write()?;
        let record = records
            .get_mut(&key(tenant, id))
            .ok_or("approval not found".to_string())?;
        if record
            .current_step()
            .map(|step| step.kind != super::types::StepKind::Signature)
            == Some(true)
        {
            return Err("no signature step is active".to_string());
        }
        let hash = record.version_hash.clone();
        engine::apply_decision(
            record,
            &self.secret,
            actor,
            DecisionKind::Approve,
            "",
            comment,
            Some(&hash),
            Utc::now(),
        )?;
        Ok(record.clone())
    }

    /// A substantive edit after routing invalidates the approval visibly.
    pub fn update_content(
        &self,
        tenant: &str,
        id: Uuid,
        content: &str,
    ) -> Result<ApprovalRecord, String> {
        let hash = version_hash(content.as_bytes());
        let mut records = self.write()?;
        let record = records
            .get_mut(&key(tenant, id))
            .ok_or("approval not found".to_string())?;
        if record.status.is_immutable() {
            return Err("published approval is immutable".to_string());
        }
        engine::invalidate_if_changed(record, &hash);
        record.updated_at = Utc::now();
        Ok(record.clone())
    }

    /// SLA sweep. `now` is injectable so a scheduler or UAT can simulate a
    /// breach without waiting. Reminder and escalation are marked once.
    pub fn check_sla_at(&self, tenant: &str, now: DateTime<Utc>) -> Result<Vec<SlaEvent>, String> {
        let mut records = self.write()?;
        let mut events = Vec::new();
        for record in records
            .values_mut()
            .filter(|record| record.tenant == tenant)
        {
            let found = engine::check_sla(record, now);
            if found
                .iter()
                .any(|event| event.kind == super::types::SlaEventKind::Reminder)
            {
                record.reminder_sent = true;
            }
            if found
                .iter()
                .any(|event| event.kind == super::types::SlaEventKind::Escalation)
            {
                record.escalation_sent = true;
            }
            if !found.is_empty() {
                record.updated_at = now;
            }
            events.extend(found);
        }
        Ok(events)
    }

    pub fn publish(&self, tenant: &str, id: Uuid) -> Result<PublishedArtifact, String> {
        let mut records = self.write()?;
        let record = records
            .get_mut(&key(tenant, id))
            .ok_or("approval not found".to_string())?;
        engine::publish(record, Utc::now())
    }

    /// Verifies every decision signature in the trail. A tampered decision
    /// (or a key change across restarts) makes this return `false`.
    pub fn verify_trail(&self, tenant: &str, id: Uuid) -> Result<bool, String> {
        let record = match self.get(tenant, id)? {
            Some(record) => record,
            None => return Ok(false),
        };
        for decision in record.decisions.iter() {
            let body = engine::decision_body(
                record.id,
                &decision.step_id,
                &decision.actor,
                decision.decision,
                &decision.reason,
                &decision.comment,
                &decision.version_hash,
                &decision.prev_hash,
                decision.decided_at.timestamp(),
            );
            if !verify_decision(&self.secret, &decision.signature, &body) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

