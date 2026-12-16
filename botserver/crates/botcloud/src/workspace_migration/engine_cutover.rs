//! Controlled write fence, cutover switch, destination write detection,
//! routing/data rollback, acceptance and retention-gated decommission.

use super::engine::WorkspaceMigrationJob;
use super::model::*;
use chrono::{DateTime, Utc};
use uuid::Uuid;

impl WorkspaceMigrationJob {
    /// Controlled write fence: only the source is active and it is now frozen.
    pub fn freeze_source(
        &mut self,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if self.active_writer == ActiveWriter::SourceFrozen
            && self.phase == MigrationPhase::ReadyForCutover
        {
            return Ok(());
        }
        if self.active_writer != ActiveWriter::Source {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "freeze_source".to_string(),
                reason: "source is not the active writer".to_string(),
            });
        }
        if self.phase != MigrationPhase::ReadyForCutover {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "freeze_source".to_string(),
                reason: "source freeze requires verified final sync".to_string(),
            });
        }
        if self.verification.is_none() {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "freeze_source".to_string(),
                reason: "verification evidence is missing".to_string(),
            });
        }
        let input_digest = self.manifest.sha256.clone();
        self.start_step(MigrationStep::FreezeSource, &input_digest, now)?;
        self.complete_step(
            MigrationStep::FreezeSource,
            &input_digest,
            &self.manifest.sha256,
            0,
            Some("write fence engaged; source frozen".to_string()),
            now,
        )?;
        self.active_writer = ActiveWriter::SourceFrozen;
        let phase = self.phase;
        self.audit(
            actor_id,
            "source.frozen",
            Some(phase),
            Some(phase),
            "single active writer fenced at source".to_string(),
            now,
        );
        Ok(())
    }

    /// Performs the single routing switch inside the approved window.
    pub fn switch_cutover(
        &mut self,
        actor_id: Uuid,
        target_revision: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if self.switched_at.is_some() {
            return Err(MigrationRefusal::AlreadySwitched);
        }
        if self.phase != MigrationPhase::ReadyForCutover
            || self.active_writer != ActiveWriter::SourceFrozen
        {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "switch_cutover".to_string(),
                reason: "cutover requires verified sync and frozen source".to_string(),
            });
        }
        let Some(verification) = self.verification.as_ref() else {
            return Err(MigrationRefusal::VerificationFailed {
                reasons: vec!["final verification evidence is missing".to_string()],
            });
        };
        if verification.manifest_sha256 != self.manifest.sha256
            || verification.verified_items != self.manifest.items.len() as u64
            || verification.checks.critical_counts != self.manifest.counts
        {
            return Err(MigrationRefusal::VerificationFailed {
                reasons: vec!["final verification does not match the current manifest".to_string()],
            });
        }
        if let Some(refusal) = super::planning::preflight_refusal(
            &self.manifest,
            &self.customer,
            &self.destination,
            &self.options,
        ) {
            return Err(refusal);
        }
        let revision = self.review.plan_revision.clone();
        if let Some(target) = target_revision {
            if target != revision {
                return Err(MigrationRefusal::StaleApproval {
                    kind: ApprovalKind::Cutover,
                    expected: revision,
                    actual: target.to_string(),
                });
            }
        }
        self.require_plan_approvals()?;
        let Some(window) = self.window.as_ref() else {
            return Err(MigrationRefusal::WindowNotOpen {
                now: now.to_rfc3339(),
            });
        };
        if window.timezone.trim().is_empty() || window.operational_owner.trim().is_empty() {
            return Err(MigrationRefusal::WindowInvalid {
                reason: "window timezone and operational owner are required".to_string(),
            });
        }
        if now < window.starts_at || now > window.ends_at {
            return Err(MigrationRefusal::WindowNotOpen {
                now: now.to_rfc3339(),
            });
        }
        let input_digest = self.manifest.sha256.clone();
        self.start_step(MigrationStep::SwitchRouting, &input_digest, now)?;
        self.complete_step(
            MigrationStep::SwitchRouting,
            &input_digest,
            &self.manifest.sha256,
            0,
            Some("single active writer switched to destination".to_string()),
            now,
        )?;
        let cutover_revision = format!(
            "cutover:{}:{}",
            self.manifest.sha256,
            now.timestamp_millis()
        );
        self.cutover_revision = Some(cutover_revision.clone());
        self.switched_at = Some(now);
        self.active_writer = ActiveWriter::Destination;
        self.billing.source_active = false;
        self.billing.destination_active = true;
        self.billing.events.push(BillingEvent {
            at: now,
            source_active: false,
            destination_active: true,
            note: "cutover switched service activation to destination".to_string(),
        });
        self.retention.retain_until =
            Some(now + chrono::Duration::days(i64::from(self.retention.days)));
        self.retention.retained = true;
        self.retention.protected = true;
        let before = self.phase;
        self.phase = MigrationPhase::CutoverLive;
        self.audit(
            actor_id,
            "cutover.switched",
            Some(before),
            Some(MigrationPhase::CutoverLive),
            format!(
                "cutover_revision={cutover_revision} retain_until={}",
                self.retention
                    .retain_until
                    .map(|value| value.to_rfc3339())
                    .unwrap_or_default()
            ),
            now,
        );
        Ok(())
    }

    /// Records a destination write observed after cutover. Detection changes
    /// the rollback path from routing-only to two-sided comparison.
    pub fn record_destination_write(
        &mut self,
        write: DestinationWrite,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if self.switched_at.is_none()
            || self.active_writer != ActiveWriter::Destination
            || !matches!(
                self.phase,
                MigrationPhase::CutoverLive | MigrationPhase::Accepted
            )
        {
            return Err(MigrationRefusal::NotSwitched);
        }
        if write.object_key.trim().is_empty() || write.digest.trim().is_empty() {
            return Err(MigrationRefusal::Malformed {
                field: "destination write".to_string(),
            });
        }
        if self.destination_writes.iter().any(|existing| {
            existing.object_key == write.object_key
                && existing.digest == write.digest
                && existing.wrote_at == write.wrote_at
        }) {
            return Ok(());
        }
        let key = write.object_key.clone();
        let digest = write.digest.clone();
        self.destination_writes.push(write);
        let phase = self.phase;
        self.audit(
            actor_id,
            "destination.write_detected",
            Some(phase),
            Some(phase),
            format!("key={key} digest={digest}"),
            now,
        );
        Ok(())
    }

}
