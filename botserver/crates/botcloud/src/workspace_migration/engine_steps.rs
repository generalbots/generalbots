//! Backup references, idempotent step checkpoints, pause/resume and exports.

use super::engine::WorkspaceMigrationJob;
use super::inventory::build_manifest;
use super::model::*;
use super::planning::compute_plan_revision;
use chrono::{DateTime, Utc};
use uuid::Uuid;

impl WorkspaceMigrationJob {
    /// Convenience constructor that seals a raw inventory snapshot first.
    pub fn plan_from_inventory(
        id: Uuid,
        source: SourceScope,
        destination: DestinationTarget,
        customer: CustomerAuthorization,
        options: ReviewOptions,
        window: Option<MigrationWindow>,
        items: Vec<InventoryItem>,
        exclusions: Vec<Exclusion>,
        unsupported: Vec<UnsupportedData>,
        now: DateTime<Utc>,
    ) -> Result<Self, MigrationRefusal> {
        let manifest = build_manifest(
            source.clone(),
            destination.org_id,
            destination.branch_id,
            destination.workspace_id,
            items,
            exclusions,
            unsupported,
            now,
        )?;
        Self::plan(id, source, destination, customer, options, window, manifest, now)
    }

    /// Stores an encrypted backup reference. No secret material is accepted.
    pub fn set_backup(
        &mut self,
        backup: BackupRef,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if !backup.encrypted
            || backup.key_ref.trim().is_empty()
            || backup.uri_ref.trim().is_empty()
        {
            return Err(MigrationRefusal::Malformed {
                field: "encrypted backup reference".to_string(),
            });
        }
        if backup.sha256.trim().is_empty() {
            return Err(MigrationRefusal::Malformed {
                field: "backup sha256".to_string(),
            });
        }
        if !matches!(
            self.phase,
            MigrationPhase::Draft
                | MigrationPhase::Approved
                | MigrationPhase::Rehearsing
                | MigrationPhase::RehearsalFailed
                | MigrationPhase::Rehearsed
        ) {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "set_backup".to_string(),
                reason: "backup reference cannot change after cutover".to_string(),
            });
        }
        if let Some(existing) = &self.backup {
            if existing.sha256 == backup.sha256 {
                return Ok(());
            }
            return Err(MigrationRefusal::SnapshotDrift {
                expected: existing.sha256.clone(),
                actual: backup.sha256,
            });
        }
        self.backup = Some(backup.clone());
        let checkpoint = StepCheckpoint {
            step: MigrationStep::Backup,
            input_digest: self.manifest.sha256.clone(),
            status: StepStatus::Completed,
            result_digest: Some(backup.sha256.clone()),
            items_completed: self.manifest.items.len() as u64,
            attempts: 1,
            updated_at: now,
            note: Some("encrypted backup reference recorded".to_string()),
        };
        self.checkpoints
            .insert(MigrationStep::Backup.as_str().to_string(), checkpoint);
        self.audit(
            actor_id,
            "backup.recorded",
            Some(self.phase),
            Some(self.phase),
            format!("backup_id={} encrypted=true", backup.id),
            now,
        );
        Ok(())
    }

    /// Starts an idempotent step. Same step + same input digest after success is
    /// a no-op; a different input digest for a started/completed step is a
    /// typed refusal.
    pub fn start_step(
        &mut self,
        step: MigrationStep,
        input_digest: &str,
        now: DateTime<Utc>,
    ) -> Result<StepCheckpoint, MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if input_digest.trim().is_empty() {
            return Err(MigrationRefusal::Malformed {
                field: "step input digest".to_string(),
            });
        }
        let key = step.as_str().to_string();
        match self.checkpoints.get_mut(&key) {
            Some(existing) => {
                if existing.input_digest != input_digest {
                    return Err(MigrationRefusal::StepInputChanged { step });
                }
                if existing.status == StepStatus::Completed {
                    return Ok(existing.clone());
                }
                existing.attempts = existing.attempts.saturating_add(1);
                existing.status = StepStatus::InProgress;
                existing.updated_at = now;
                Ok(existing.clone())
            }
            None => {
                let checkpoint = StepCheckpoint {
                    step,
                    input_digest: input_digest.to_string(),
                    status: StepStatus::InProgress,
                    result_digest: None,
                    items_completed: 0,
                    attempts: 1,
                    updated_at: now,
                    note: None,
                };
                self.checkpoints.insert(key, checkpoint.clone());
                self.updated_at = now;
                Ok(checkpoint)
            }
        }
    }

    pub fn complete_step(
        &mut self,
        step: MigrationStep,
        input_digest: &str,
        result_digest: &str,
        items_completed: u64,
        note: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<StepCheckpoint, MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if result_digest.trim().is_empty() {
            return Err(MigrationRefusal::Malformed {
                field: "step result digest".to_string(),
            });
        }
        let key = step.as_str().to_string();
        let Some(existing) = self.checkpoints.get(&key).cloned() else {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "complete_step".to_string(),
                reason: format!("step {} was never started", step.as_str()),
            });
        };
        if existing.input_digest != input_digest {
            return Err(MigrationRefusal::StepInputChanged { step });
        }
        if existing.status == StepStatus::Completed {
            return Ok(existing);
        }
        if let Some(checkpoint) = self.checkpoints.get_mut(&key) {
            checkpoint.status = StepStatus::Completed;
            checkpoint.result_digest = Some(result_digest.to_string());
            checkpoint.items_completed = items_completed;
            checkpoint.updated_at = now;
            checkpoint.note = note;
            self.updated_at = now;
            return Ok(checkpoint.clone());
        }
        Err(MigrationRefusal::InvalidState {
            phase: self.phase,
            action: "complete_step".to_string(),
            reason: format!("step {} disappeared", step.as_str()),
        })
    }

    pub fn fail_step(
        &mut self,
        step: MigrationStep,
        input_digest: &str,
        note: &str,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        let key = step.as_str().to_string();
        let Some(checkpoint) = self.checkpoints.get_mut(&key) else {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "fail_step".to_string(),
                reason: format!("step {} was never started", step.as_str()),
            });
        };
        if checkpoint.input_digest != input_digest {
            return Err(MigrationRefusal::StepInputChanged { step });
        }
        if checkpoint.status == StepStatus::Completed {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "fail_step".to_string(),
                reason: format!("completed step {} cannot be marked failed", step.as_str()),
            });
        }
        checkpoint.status = StepStatus::Failed;
        checkpoint.updated_at = now;
        checkpoint.note = Some(note.to_string());
        self.updated_at = now;
        Ok(())
    }

    pub fn record_snapshot(&mut self, snapshot: SnapshotRecord) -> Result<(), MigrationRefusal> {
        if !snapshot.immutable || snapshot.sha256.trim().is_empty() {
            return Err(MigrationRefusal::Malformed {
                field: "immutable snapshot".to_string(),
            });
        }
        if let Some(existing) = self.snapshots.iter().find(|entry| entry.id == snapshot.id) {
            if existing.sha256 != snapshot.sha256 {
                return Err(MigrationRefusal::SnapshotDrift {
                    expected: existing.sha256.clone(),
                    actual: snapshot.sha256,
                });
            }
            return Ok(());
        }
        self.snapshots.push(snapshot);
        Ok(())
    }

    pub fn pause(&mut self, actor_id: Uuid, now: DateTime<Utc>) -> Result<(), MigrationRefusal> {
        if self.paused {
            return Ok(());
        }
        self.paused = true;
        let phase = self.phase;
        self.audit(actor_id, "job.paused", Some(phase), Some(phase), String::new(), now);
        Ok(())
    }

    pub fn resume(&mut self, actor_id: Uuid, now: DateTime<Utc>) -> Result<(), MigrationRefusal> {
        if !self.paused {
            return Ok(());
        }
        self.paused = false;
        let phase = self.phase;
        self.audit(actor_id, "job.resumed", Some(phase), Some(phase), String::new(), now);
        Ok(())
    }

    /// Ensures billing never charges two active services without an explicit
    /// overlap agreement.
    pub fn assert_billing_aligned(&self) -> Result<(), MigrationRefusal> {
        if self.billing.source_active
            && self.billing.destination_active
            && self.billing.overlap_agreement.is_none()
        {
            return Err(MigrationRefusal::DoubleBillingWithoutAgreement);
        }
        Ok(())
    }

    pub fn audit_export(&self, now: DateTime<Utc>) -> AuditExport {
        AuditExport {
            job_id: self.id,
            generated_at: now,
            plan_revision: self.review.plan_revision.clone(),
            manifest_sha256: self.manifest.sha256.clone(),
            events: self.audit.clone(),
        }
    }

    /// Progress for the status fragment; unknown totals stay `None`.
    #[must_use]
    pub fn progress(&self) -> MigrationProgress {
        let stage = if self.paused {
            "paused".to_string()
        } else {
            match self.phase {
                MigrationPhase::Draft => "review",
                MigrationPhase::Approved => "approved",
                MigrationPhase::Rehearsing | MigrationPhase::RehearsalFailed => "rehearsal",
                MigrationPhase::Rehearsed => "copy",
                MigrationPhase::ReadyForCutover => "final_sync",
                MigrationPhase::CutoverLive => "cutover",
                MigrationPhase::Accepted => "accepted",
                MigrationPhase::RolledBack => "rolled_back",
                MigrationPhase::Decommissioned => "decommissioned",
            }
            .to_string()
        };
        let verified_items = self
            .verification
            .as_ref()
            .map(|verification| verification.verified_items)
            .unwrap_or_else(|| {
                self.checkpoints
                    .get(MigrationStep::CopySnapshot.as_str())
                    .map(|checkpoint| checkpoint.items_completed)
                    .unwrap_or(0)
            });
        MigrationProgress {
            job_id: self.id,
            phase: self.phase,
            stage,
            paused: self.paused,
            active_writer: self.active_writer,
            total_items: if self.manifest.items.is_empty() {
                None
            } else {
                Some(self.manifest.items.len() as u64)
            },
            verified_items,
            operational_owner: self.options.operational_owner.clone(),
        }
    }

    /// Current plan revision recomputed from stored inputs; useful after a
    /// restore from persistence.
    #[must_use]
    pub fn recomputed_plan_revision(&self) -> String {
        compute_plan_revision(
            &self.manifest,
            &self.source,
            &self.destination,
            &self.options,
            self.window.as_ref(),
        )
    }
}
