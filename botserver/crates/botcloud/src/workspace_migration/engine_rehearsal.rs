//! Rehearsal, idempotent copy and final verification phases.

use super::engine::WorkspaceMigrationJob;
use super::inventory::{copy_delta, sha256_hex, snapshot_for};
use super::model::*;
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;
use uuid::Uuid;

impl WorkspaceMigrationJob {
    /// Starts or retries the restore rehearsal. A failed rehearsal leaves the
    /// current site live (`ActiveWriter::Source`).
    pub fn rehearse_restore(
        &mut self,
        restored_manifest_sha: &str,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        self.require_plan_approvals()?;
        let from = self.phase;
        if !matches!(
            self.phase,
            MigrationPhase::Approved
                | MigrationPhase::Rehearsing
                | MigrationPhase::RehearsalFailed
                | MigrationPhase::Rehearsed
        ) {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "rehearse_restore".to_string(),
                reason: "rehearsal requires an approved plan".to_string(),
            });
        }
        let Some(backup) = self.backup.clone() else {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "rehearse_restore".to_string(),
                reason: "an encrypted backup reference is required before rehearsal".to_string(),
            });
        };
        let input_digest = backup.sha256.clone();
        let existing_done = self
            .checkpoints
            .get(MigrationStep::RestoreRehearsal.as_str())
            .is_some_and(|checkpoint| {
                checkpoint.status == StepStatus::Completed && checkpoint.input_digest == input_digest
            });
        if existing_done {
            if restored_manifest_sha != self.manifest.sha256 {
                return Err(MigrationRefusal::SnapshotDrift {
                    expected: self.manifest.sha256.clone(),
                    actual: restored_manifest_sha.to_string(),
                });
            }
            if self.phase == MigrationPhase::Approved {
                let before = self.phase;
                self.phase = MigrationPhase::Rehearsed;
                self.audit(
                    actor_id,
                    "rehearsal.passed",
                    Some(before),
                    Some(MigrationPhase::Rehearsed),
                    format!("items={}", self.manifest.items.len()),
                    now,
                );
            }
            return Ok(());
        }
        if self.phase == MigrationPhase::Approved {
            self.phase = MigrationPhase::Rehearsing;
            self.audit(
                actor_id,
                "rehearsal.started",
                Some(from),
                Some(self.phase),
                format!("backup_sha256={input_digest}"),
                now,
            );
        }
        self.start_step(MigrationStep::RestoreRehearsal, &input_digest, now)?;
        if restored_manifest_sha == self.manifest.sha256 {
            self.complete_step(
                MigrationStep::RestoreRehearsal,
                &input_digest,
                &self.manifest.sha256,
                self.manifest.items.len() as u64,
                Some("restored backup matches sealed manifest".to_string()),
                now,
            )?;
            let before = self.phase;
            self.phase = MigrationPhase::Rehearsed;
            self.audit(
                actor_id,
                "rehearsal.passed",
                Some(before),
                Some(MigrationPhase::Rehearsed),
                format!("items={}", self.manifest.items.len()),
                now,
            );
            Ok(())
        } else {
            self.fail_step(
                MigrationStep::RestoreRehearsal,
                &input_digest,
                "restored backup digest does not match sealed manifest",
                now,
            )?;
            let before = self.phase;
            self.phase = MigrationPhase::RehearsalFailed;
            self.active_writer = ActiveWriter::Source;
            self.audit(
                actor_id,
                "rehearsal.failed",
                Some(before),
                Some(MigrationPhase::RehearsalFailed),
                format!(
                    "expected={} actual={restored_manifest_sha} source remains live",
                    self.manifest.sha256
                ),
                now,
            );
            Err(MigrationRefusal::SnapshotDrift {
                expected: self.manifest.sha256.clone(),
                actual: restored_manifest_sha.to_string(),
            })
        }
    }

    /// Executes an idempotent copy step against an immutable snapshot delta.
    pub fn apply_copy_step(
        &mut self,
        step: MigrationStep,
        destination_before: &BTreeMap<String, String>,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<super::inventory::CopyPlan, MigrationRefusal> {
        if !matches!(step, MigrationStep::CopySnapshot | MigrationStep::CopyDelta) {
            return Err(MigrationRefusal::Malformed {
                field: "copy step".to_string(),
            });
        }
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if !matches!(
            self.phase,
            MigrationPhase::Rehearsed | MigrationPhase::ReadyForCutover
        ) {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "copy".to_string(),
                reason: "copy requires a successful restore rehearsal".to_string(),
            });
        }
        self.require_plan_approvals()?;
        let input_digest = self.manifest.sha256.clone();
        let already_done = self
            .checkpoints
            .get(step.as_str())
            .is_some_and(|checkpoint| {
                checkpoint.status == StepStatus::Completed && checkpoint.input_digest == input_digest
            });
        let plan = copy_delta(&self.manifest, destination_before);
        if already_done {
            return Ok(super::inventory::CopyPlan {
                items_to_copy: Vec::new(),
                already_present: self.manifest.items.len() as u64,
                total_items: self.manifest.items.len() as u64,
                copy_bytes: 0,
            });
        }
        self.start_step(step, &input_digest, now)?;
        let bytes = match serde_json::to_vec(destination_before) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::error!("workspace migration copy digest failed: {error}");
                Vec::new()
            }
        };
        let result_digest = sha256_hex(&bytes);
        self.complete_step(
            step,
            &input_digest,
            &result_digest,
            self.manifest.items.len() as u64,
            Some(format!(
                "copied={} already_present={}",
                plan.items_to_copy.len(),
                plan.already_present
            )),
            now,
        )?;
        let snapshot = snapshot_for(&self.manifest, step.as_str(), now);
        self.record_snapshot(snapshot)?;
        let phase = self.phase;
        self.audit(
            actor_id,
            step.as_str(),
            Some(phase),
            Some(phase),
            format!(
                "to_copy={} already_present={} input_sha256={input_digest}",
                plan.items_to_copy.len(),
                plan.already_present
            ),
            now,
        );
        Ok(plan)
    }

    /// Verifies the final destination copy, routes, permissions and synthetic
    /// interaction. Any mismatch blocks cutover and keeps the source writable.
    pub fn verify_final(
        &mut self,
        checks: CutoverChecks,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<DestinationVerification, MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if self.phase != MigrationPhase::Rehearsed && self.phase != MigrationPhase::ReadyForCutover {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "verify_final".to_string(),
                reason: "final verification requires a completed rehearsal".to_string(),
            });
        }
        self.require_plan_approvals()?;
        let mut reasons = Vec::new();
        if checks.critical_counts != self.manifest.counts {
            reasons.push("critical counts do not match the manifest".to_string());
        }
        for item in &self.manifest.items {
            match checks.content_hashes.get(&item.key) {
                Some(digest) if digest == &item.digest => {}
                Some(_) => reasons.push(format!("{}: content hash mismatch", item.key)),
                None => reasons.push(format!("{}: missing content hash", item.key)),
            }
        }
        if checks.content_hashes.len() != self.manifest.items.len() {
            reasons.push("content hash count differs from manifest".to_string());
        }
        if !checks.access_checks_passed {
            reasons.push("access checks failed".to_string());
        }
        if !checks.permissions_verified {
            reasons.push("permission check failed".to_string());
        }
        if !checks.routes_checked {
            reasons.push("route check failed".to_string());
        }
        if !checks.dns_ready {
            reasons.push("DNS readiness check failed".to_string());
        }
        if !checks.links_rewritten {
            reasons.push("links were not rewritten".to_string());
        }
        if !checks.integrations_rebound {
            reasons.push("integrations were not rebound".to_string());
        }
        if !checks.worker_ownership_moved {
            reasons.push("worker ownership was not moved".to_string());
        }
        if !checks.synthetic_bot_ok {
            reasons.push("synthetic bot interaction failed".to_string());
        }
        if !checks.duplicate_jobs_disabled {
            reasons.push("duplicate jobs are still enabled".to_string());
        }
        if !reasons.is_empty() {
            let before = self.phase;
            if self.phase == MigrationPhase::ReadyForCutover {
                self.phase = MigrationPhase::Rehearsed;
                self.verification = None;
            }
            self.audit(
                actor_id,
                "verification.failed",
                Some(before),
                Some(self.phase),
                reasons.join("; "),
                now,
            );
            return Err(MigrationRefusal::VerificationFailed { reasons });
        }
        let input_digest = self.manifest.sha256.clone();
        self.start_step(MigrationStep::FinalSync, &input_digest, now)?;
        self.complete_step(
            MigrationStep::FinalSync,
            &input_digest,
            &self.manifest.sha256,
            self.manifest.items.len() as u64,
            Some("final sync verified".to_string()),
            now,
        )?;
        self.start_step(MigrationStep::VerifyDestination, &input_digest, now)?;
        self.complete_step(
            MigrationStep::VerifyDestination,
            &input_digest,
            &self.manifest.sha256,
            self.manifest.items.len() as u64,
            Some("counts, hashes, access, routes and synthetic bot verified".to_string()),
            now,
        )?;
        let snapshot = snapshot_for(&self.manifest, "final-verified", now);
        self.record_snapshot(snapshot)?;
        let verification = DestinationVerification {
            verified_at: now,
            manifest_sha256: self.manifest.sha256.clone(),
            verified_items: self.manifest.items.len() as u64,
            total_items: self.manifest.items.len() as u64,
            checks,
        };
        self.verification = Some(verification.clone());
        let before = self.phase;
        self.phase = MigrationPhase::ReadyForCutover;
        self.audit(
            actor_id,
            "verification.passed",
            Some(before),
            Some(MigrationPhase::ReadyForCutover),
            format!("verified_items={}", verification.verified_items),
            now,
        );
        Ok(verification)
    }
}
