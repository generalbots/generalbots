//! Recoverable migration job state machine: planning, approvals and checkpoints.

use super::model::*;
use super::planning::{build_review, preflight_refusal};
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorkspaceMigrationJob {
    pub id: Uuid,
    pub source: SourceScope,
    pub destination: DestinationTarget,
    pub customer: CustomerAuthorization,
    pub options: ReviewOptions,
    pub manifest: InventoryManifest,
    pub review: MigrationReview,
    pub phase: MigrationPhase,
    pub paused: bool,
    pub window: Option<MigrationWindow>,
    pub approvals: Vec<Approval>,
    pub backup: Option<BackupRef>,
    pub checkpoints: BTreeMap<String, StepCheckpoint>,
    pub id_map: BTreeMap<String, String>,
    pub snapshots: Vec<SnapshotRecord>,
    pub destination_writes: Vec<DestinationWrite>,
    pub verification: Option<DestinationVerification>,
    pub active_writer: ActiveWriter,
    pub switched_at: Option<DateTime<Utc>>,
    pub cutover_revision: Option<String>,
    pub retention: RetentionPolicy,
    pub billing: BillingAlignment,
    pub acceptance: Option<Acceptance>,
    pub rollback: Option<RollbackRecord>,
    pub audit: Vec<AuditEvent>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl WorkspaceMigrationJob {
    /// Creates a dry-run plan from an already-built sealed manifest.
    pub fn plan(
        id: Uuid,
        source: SourceScope,
        destination: DestinationTarget,
        customer: CustomerAuthorization,
        options: ReviewOptions,
        window: Option<MigrationWindow>,
        manifest: InventoryManifest,
        now: DateTime<Utc>,
    ) -> Result<Self, MigrationRefusal> {
        if !(customer.authorized && customer.source_org_id == source.org_id) {
            return Err(MigrationRefusal::Unauthorized);
        }
        if manifest.source != source
            || manifest.destination_org_id != destination.org_id
            || manifest.destination_branch_id != destination.branch_id
            || manifest.destination_workspace_id != destination.workspace_id
        {
            return Err(MigrationRefusal::SnapshotDrift {
                expected: manifest.sha256.clone(),
                actual: format!("{}:{}", source.org_id, source.workspace_id),
            });
        }
        let review = build_review(
            id,
            &manifest,
            &source,
            &destination,
            &customer,
            &options,
            window.as_ref(),
        )?;
        let mut job = Self {
            id,
            source: source.clone(),
            destination,
            customer,
            retention: RetentionPolicy {
                days: options.retention_days,
                retain_until: None,
                protected: true,
                retained: true,
            },
            options,
            manifest,
            review,
            phase: MigrationPhase::Draft,
            paused: false,
            window,
            approvals: Vec::new(),
            backup: None,
            checkpoints: BTreeMap::new(),
            id_map: BTreeMap::new(),
            snapshots: Vec::new(),
            destination_writes: Vec::new(),
            verification: None,
            active_writer: ActiveWriter::Source,
            switched_at: None,
            cutover_revision: None,
            billing: BillingAlignment {
                historical_issuer_id: source.seller_id,
                source_active: true,
                destination_active: false,
                overlap_agreement: None,
                events: Vec::new(),
            },
            acceptance: None,
            rollback: None,
            audit: Vec::new(),
            created_at: now,
            updated_at: now,
        };
        let preflight_ready = job.review.preflight.ready;
        job.audit(
            Uuid::nil(),
            "plan.created",
            None,
            Some(MigrationPhase::Draft),
            format!(
                "schema={} items={} bytes={} preflight_ready={} seller_transfer={}",
                job.manifest.schema_version,
                job.manifest.items.len(),
                job.manifest.total_bytes,
                preflight_ready,
                job.review.seller_transfer_required
            ),
            now,
        );
        Ok(job)
    }

    #[must_use]
    pub fn plan_revision(&self) -> &str {
        &self.review.plan_revision
    }

    pub(super) fn audit(
        &mut self,
        actor_id: Uuid,
        action: &str,
        from: Option<MigrationPhase>,
        to: Option<MigrationPhase>,
        detail: String,
        now: DateTime<Utc>,
    ) {
        self.audit.push(AuditEvent {
            id: Uuid::new_v4(),
            job_id: self.id,
            actor_id,
            action: action.to_string(),
            from_phase: from,
            to_phase: to,
            plan_revision: self.review.plan_revision.clone(),
            detail,
            created_at: now,
        });
        self.updated_at = now;
    }

    fn rebuild_review(&mut self) -> Result<(), MigrationRefusal> {
        self.review = build_review(
            self.id,
            &self.manifest,
            &self.source,
            &self.destination,
            &self.customer,
            &self.options,
            self.window.as_ref(),
        )?;
        Ok(())
    }

    /// Detects drift of a fresh inventory against the job's plan without
    /// changing any persisted state.
    pub fn detect_manifest_drift(&self, current: &InventoryManifest) -> Result<(), MigrationRefusal> {
        super::inventory::detect_drift(&self.manifest, current)
    }

    /// Replaces the manifest with a fresh inventory. If anything moved, the
    /// plan revision changes, approvals become stale and the job returns to
    /// Draft with a typed `PlanChanged` refusal.
    pub fn revise_manifest(
        &mut self,
        current: InventoryManifest,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.switched_at.is_some() || self.phase == MigrationPhase::Decommissioned {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "revise_manifest".to_string(),
                reason: "manifest cannot change after cutover or decommission".to_string(),
            });
        }
        if let Err(refusal) = super::inventory::detect_drift(&self.manifest, &current) {
            let previous = self.review.plan_revision.clone();
            self.manifest = current;
            self.rebuild_review()?;
            let phase_before = self.phase;
            self.phase = MigrationPhase::Draft;
            self.audit(
                actor_id,
                "plan.drift_detected",
                Some(phase_before),
                Some(MigrationPhase::Draft),
                format!(
                    "previous_revision={previous} new_revision={} drift={}",
                    self.review.plan_revision,
                    refusal.code()
                ),
                now,
            );
            return Err(MigrationRefusal::PlanChanged {
                previous,
                current: self.review.plan_revision.clone(),
            });
        }
        Ok(())
    }

    /// Sets or changes the cutover window. Changing the window changes the plan
    /// revision and makes old approvals stale.
    pub fn set_window(
        &mut self,
        window: MigrationWindow,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<MigrationReview, MigrationRefusal> {
        if self.switched_at.is_some()
            || !matches!(self.phase, MigrationPhase::Draft | MigrationPhase::Approved)
        {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "set_window".to_string(),
                reason: "window can only change before rehearsal starts".to_string(),
            });
        }
        if window.starts_at >= window.ends_at {
            return Err(MigrationRefusal::WindowInvalid {
                reason: "window must end after it starts".to_string(),
            });
        }
        if window.timezone.trim().is_empty() || window.operational_owner.trim().is_empty() {
            return Err(MigrationRefusal::WindowInvalid {
                reason: "window timezone and operational owner are required".to_string(),
            });
        }
        let previous = self.review.plan_revision.clone();
        let from = self.phase;
        self.window = Some(window);
        self.rebuild_review()?;
        if self.phase == MigrationPhase::Approved && self.review.plan_revision != previous {
            self.phase = MigrationPhase::Draft;
        }
        self.audit(
            actor_id,
            "window.set",
            Some(from),
            Some(self.phase),
            format!("plan_revision {} -> {}", previous, self.review.plan_revision),
            now,
        );
        Ok(self.review.clone())
    }

    pub(super) fn valid_approval(&self, kind: ApprovalKind, revision: &str) -> bool {
        self.approvals.iter().any(|approval| {
            approval.kind == kind
                && approval.decision == ApprovalDecision::Approved
                && approval.target_revision == revision
        })
    }

    pub(super) fn require_approval(
        &self,
        kind: ApprovalKind,
        revision: &str,
    ) -> Result<(), MigrationRefusal> {
        if self.valid_approval(kind, revision) {
            return Ok(());
        }
        let stale = self.approvals.iter().find(|approval| {
            approval.kind == kind && approval.decision == ApprovalDecision::Approved
        });
        match stale {
            Some(approval) => Err(MigrationRefusal::StaleApproval {
                kind,
                expected: revision.to_string(),
                actual: approval.target_revision.clone(),
            }),
            None => Err(MigrationRefusal::ApprovalRequired { kind }),
        }
    }

    pub(super) fn require_plan_approvals(&self) -> Result<(), MigrationRefusal> {
        let revision = self.review.plan_revision.clone();
        self.require_approval(ApprovalKind::CustomerOwner, &revision)?;
        if self.review.seller_transfer_required {
            self.require_approval(ApprovalKind::SellerTransfer, &revision)?;
        }
        Ok(())
    }

    /// Records one approval decision. Approval is revision-bound; a stale
    /// revision is refused instead of silently accepted.
    pub fn approve(
        &mut self,
        kind: ApprovalKind,
        approver_id: Uuid,
        approver_role: &str,
        target_revision: &str,
        decision: ApprovalDecision,
        note: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        let expected = match kind {
            ApprovalKind::Rollback | ApprovalKind::Decommission => self
                .cutover_revision
                .clone()
                .unwrap_or_else(|| self.review.plan_revision.clone()),
            _ => self.review.plan_revision.clone(),
        };
        if target_revision != expected {
            return Err(MigrationRefusal::StaleApproval {
                kind,
                expected,
                actual: target_revision.to_string(),
            });
        }
        if kind == ApprovalKind::CustomerOwner && approver_id != self.customer.customer_owner_id {
            return Err(MigrationRefusal::Unauthorized);
        }
        if kind == ApprovalKind::SellerTransfer
            && !self.review.seller_transfer_required
            && decision == ApprovalDecision::Approved
        {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "approve".to_string(),
                reason: "seller transfer approval is not required for this plan".to_string(),
            });
        }
        if matches!(kind, ApprovalKind::CustomerOwner | ApprovalKind::SellerTransfer) {
            let other = if kind == ApprovalKind::CustomerOwner {
                ApprovalKind::SellerTransfer
            } else {
                ApprovalKind::CustomerOwner
            };
            let same_actor = self.approvals.iter().any(|approval| {
                approval.kind == other
                    && approval.decision == ApprovalDecision::Approved
                    && approval.target_revision == target_revision
                    && approval.approver_id == approver_id
            });
            if same_actor && decision == ApprovalDecision::Approved {
                return Err(MigrationRefusal::InvalidState {
                    phase: self.phase,
                    action: "approve".to_string(),
                    reason: "customer and seller transfer approvals require separate approvers"
                        .to_string(),
                });
            }
        }
        if decision == ApprovalDecision::Approved
            && matches!(kind, ApprovalKind::CustomerOwner | ApprovalKind::SellerTransfer)
        {
            if let Some(refusal) = preflight_refusal(
                &self.manifest,
                &self.customer,
                &self.destination,
                &self.options,
            ) {
                return Err(refusal);
            }
        }
        if let Some(existing) = self.approvals.iter_mut().find(|approval| {
            approval.kind == kind
                && approval.approver_id == approver_id
                && approval.target_revision == target_revision
        }) {
            existing.decision = decision;
            existing.approver_role = approver_role.to_string();
            existing.note = note.to_string();
            existing.created_at = now;
        } else {
            self.approvals.push(Approval {
                id: Uuid::new_v4(),
                kind,
                approver_id,
                approver_role: approver_role.to_string(),
                target_revision: target_revision.to_string(),
                decision,
                note: note.to_string(),
                created_at: now,
            });
        }
        let from = self.phase;
        self.audit(
            approver_id,
            "approval.recorded",
            Some(from),
            Some(from),
            format!(
                "kind={} decision={:?} revision={target_revision}",
                kind.as_str(),
                decision
            ),
            now,
        );
        if decision == ApprovalDecision::Approved
            && matches!(kind, ApprovalKind::CustomerOwner | ApprovalKind::SellerTransfer)
            && self.phase == MigrationPhase::Draft
        {
            if self.require_plan_approvals().is_ok() {
                self.phase = MigrationPhase::Approved;
                self.audit(
                    approver_id,
                    "plan.approved",
                    Some(MigrationPhase::Draft),
                    Some(MigrationPhase::Approved),
                    format!("revision={}", self.review.plan_revision),
                    now,
                );
            }
        }
        Ok(())
    }

}
