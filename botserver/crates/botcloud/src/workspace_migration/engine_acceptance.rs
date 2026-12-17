//! Customer acceptance, retention-gated decommission and billing overlap.

use super::engine::WorkspaceMigrationJob;
use super::model::*;
use super::roles::{is_elevated_role, is_owner_role};
use chrono::{DateTime, Utc};
use uuid::Uuid;

impl WorkspaceMigrationJob {
    /// Customer owner verifies access before the migration is accepted.
    pub fn accept_cutover(
        &mut self,
        actor_id: Uuid,
        approver_role: &str,
        access_verified: bool,
        now: DateTime<Utc>,
    ) -> Result<Acceptance, MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if self.phase != MigrationPhase::CutoverLive {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "accept_cutover".to_string(),
                reason: "acceptance requires a live cutover".to_string(),
            });
        }
        if actor_id != self.customer.customer_owner_id || !is_owner_role(approver_role) {
            return Err(MigrationRefusal::Unauthorized);
        }
        if !access_verified {
            let phase = self.phase;
            self.audit(
                actor_id,
                "acceptance.failed",
                Some(phase),
                Some(phase),
                "customer owner did not verify access".to_string(),
                now,
            );
            return Err(MigrationRefusal::VerificationFailed {
                reasons: vec!["customer owner did not verify access".to_string()],
            });
        }
        if let Some(existing) = &self.acceptance {
            if existing.customer_owner_id == actor_id && existing.access_verified {
                return Ok(existing.clone());
            }
        }
        let acceptance = Acceptance {
            customer_owner_id: actor_id,
            access_verified: true,
            verified_at: now,
        };
        self.acceptance = Some(acceptance.clone());
        let before = self.phase;
        self.phase = MigrationPhase::Accepted;
        self.audit(
            actor_id,
            "cutover.accepted",
            Some(before),
            Some(MigrationPhase::Accepted),
            "customer owner verified access".to_string(),
            now,
        );
        Ok(acceptance)
    }

    /// Separate authorized action that removes the retained source copy only
    /// after acceptance, explicit approval and the agreed retention period.
    pub fn decommission_source(
        &mut self,
        actor_id: Uuid,
        approver_role: &str,
        authorized: bool,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.phase == MigrationPhase::Decommissioned {
            return Ok(());
        }
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if self.phase != MigrationPhase::Accepted {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "decommission_source".to_string(),
                reason: "decommission requires customer owner acceptance".to_string(),
            });
        }
        if !authorized || !is_elevated_role(approver_role) {
            return Err(MigrationRefusal::DecommissionNotAuthorized);
        }
        let revision = self.cutover_revision.clone().unwrap_or_default();
        self.require_approval(ApprovalKind::Decommission, &revision)?;
        if let Some(until) = self.retention.retain_until {
            if now < until {
                return Err(MigrationRefusal::RetentionActive {
                    until: until.to_rfc3339(),
                });
            }
        } else {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "decommission_source".to_string(),
                reason: "retention period has not started".to_string(),
            });
        }
        self.start_step(MigrationStep::Decommission, &revision, now)?;
        let result_digest = self.manifest.sha256.clone();
        self.complete_step(
            MigrationStep::Decommission,
            &revision,
            &result_digest,
            0,
            Some("retained source copy removed under retention policy".to_string()),
            now,
        )?;
        self.retention.retained = false;
        self.retention.protected = false;
        let before = self.phase;
        self.phase = MigrationPhase::Decommissioned;
        self.audit(
            actor_id,
            "source.decommissioned",
            Some(before),
            Some(MigrationPhase::Decommissioned),
            "separate authorized removal after retention".to_string(),
            now,
        );
        Ok(())
    }

    /// Explicit overlap agreement when both services must bill during cutover.
    pub fn approve_billing_overlap(&mut self, agreement_id: Uuid) -> Result<(), MigrationRefusal> {
        if agreement_id.is_nil() {
            return Err(MigrationRefusal::Malformed {
                field: "overlap agreement id".to_string(),
            });
        }
        self.billing.overlap_agreement = Some(agreement_id);
        Ok(())
    }
}
