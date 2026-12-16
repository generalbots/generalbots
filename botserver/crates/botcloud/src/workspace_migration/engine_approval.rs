//! Revision-bound approvals and plan approval gates.

use super::engine::WorkspaceMigrationJob;
use super::model::*;
use super::planning::preflight_refusal;
use chrono::{DateTime, Utc};
use uuid::Uuid;

impl WorkspaceMigrationJob {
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
        use super::roles::{is_elevated_role, is_owner_role, is_seller_role};
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if self.phase == MigrationPhase::Decommissioned {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "approve".to_string(),
                reason: "decommissioned jobs are immutable".to_string(),
            });
        }
        let phase_allowed = match kind {
            ApprovalKind::CustomerOwner | ApprovalKind::SellerTransfer => {
                matches!(self.phase, MigrationPhase::Draft | MigrationPhase::Approved)
            }
            ApprovalKind::Cutover => matches!(
                self.phase,
                MigrationPhase::Draft
                    | MigrationPhase::Approved
                    | MigrationPhase::ReadyForCutover
            ),
            ApprovalKind::Rollback => {
                matches!(
                    self.phase,
                    MigrationPhase::CutoverLive | MigrationPhase::Accepted
                )
            }
            ApprovalKind::Decommission => self.phase == MigrationPhase::Accepted,
        };
        if !phase_allowed {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "approve".to_string(),
                reason: format!("{} approval is not allowed in this phase", kind.as_str()),
            });
        }
        let role_ok = match kind {
            ApprovalKind::CustomerOwner => is_owner_role(approver_role),
            ApprovalKind::SellerTransfer => is_seller_role(approver_role),
            ApprovalKind::Cutover | ApprovalKind::Rollback | ApprovalKind::Decommission => {
                is_elevated_role(approver_role)
            }
        };
        if !role_ok {
            return Err(MigrationRefusal::Unauthorized);
        }
        let expected = match kind {
            ApprovalKind::Rollback | ApprovalKind::Decommission => self
                .cutover_revision
                .clone()
                .ok_or_else(|| MigrationRefusal::InvalidState {
                    phase: self.phase,
                    action: "approve".to_string(),
                    reason: "cutover revision is required".to_string(),
                })?,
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
