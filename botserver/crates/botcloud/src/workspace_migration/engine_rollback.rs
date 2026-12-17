//! Two-sided rollback, customer acceptance and retention-gated decommission.

use super::engine::WorkspaceMigrationJob;
use super::inventory::snapshot_for;
use super::model::*;
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;
use uuid::Uuid;

impl WorkspaceMigrationJob {
    fn validate_comparison(
        &self,
        comparison: &RollbackComparison,
        now: DateTime<Utc>,
    ) -> Result<(), MigrationRefusal> {
        if !comparison.source.complete
            || comparison.source.side != "source"
            || comparison.source.expected_records != comparison.source.records.len() as u64
        {
            return Err(MigrationRefusal::LedgerIncomplete {
                side: "source".to_string(),
                owner: comparison.source.owner.clone(),
            });
        }
        if !comparison.destination.complete
            || comparison.destination.side != "destination"
            || comparison.destination.expected_records
                != comparison.destination.records.len() as u64
        {
            return Err(MigrationRefusal::LedgerIncomplete {
                side: "destination".to_string(),
                owner: comparison.destination.owner.clone(),
            });
        }
        let age_secs = (now - comparison.observed_at).num_seconds();
        if !(0..=MAX_LEDGER_AGE_SECS).contains(&age_secs) {
            return Err(MigrationRefusal::ComparisonStale { age_secs });
        }
        let expected = self.cutover_revision.clone().unwrap_or_default();
        if comparison.cutover_revision != expected {
            return Err(MigrationRefusal::ComparisonRevisionMismatch {
                expected,
                actual: comparison.cutover_revision.clone(),
            });
        }
        let mut actual_conflicts: BTreeMap<String, ConflictKind> = BTreeMap::new();
        for (key, source_digest) in &comparison.source.records {
            match comparison.destination.records.get(key) {
                Some(destination_digest) if destination_digest != source_digest => {
                    actual_conflicts.insert(key.clone(), ConflictKind::Modified);
                }
                Some(_) => {}
                None => {
                    actual_conflicts.insert(key.clone(), ConflictKind::SourceOnly);
                }
            }
        }
        for key in comparison.destination.records.keys() {
            if !comparison.source.records.contains_key(key) {
                actual_conflicts.insert(key.clone(), ConflictKind::DestinationOnly);
            }
        }
        let mut undisposed: Vec<String> = comparison
            .conflicts
            .iter()
            .filter(|conflict| conflict.disposition.is_none())
            .map(|conflict| conflict.key.clone())
            .collect();
        for (key, kind) in &actual_conflicts {
            let covered = comparison
                .conflicts
                .iter()
                .any(|conflict| &conflict.key == key && conflict.kind == *kind);
            if !covered && !undisposed.contains(key) {
                undisposed.push(key.clone());
            }
        }
        if !undisposed.is_empty() {
            undisposed.sort();
            undisposed.dedup();
            return Err(MigrationRefusal::ConflictUndisposed { keys: undisposed });
        }
        Ok(())
    }

    /// Read-only routing rollback probe before destination writes.
    pub fn verify_routing_rollback(
        &self,
        routing_probe_ok: bool,
        now: DateTime<Utc>,
    ) -> Result<RollbackAssessment, MigrationRefusal> {
        if self.switched_at.is_none()
            || !matches!(
                self.phase,
                MigrationPhase::CutoverLive | MigrationPhase::Accepted
            )
        {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "verify_routing_rollback".to_string(),
                reason: "routing rollback requires a live cutover".to_string(),
            });
        }
        if !self.destination_writes.is_empty() {
            return Err(MigrationRefusal::DestinationWritesDetected {
                count: self.destination_writes.len(),
            });
        }
        if !routing_probe_ok {
            return Err(MigrationRefusal::VerificationFailed {
                reasons: vec!["routing rollback probe failed".to_string()],
            });
        }
        Ok(RollbackAssessment {
            observation_id: Uuid::nil(),
            checked_at: now,
            routing_only: true,
            conflicts: Vec::new(),
            preserved_destination_objects: Vec::new(),
        })
    }

    /// Verified routing rollback allowed only before any destination write.
    pub fn rollback_before_writes(
        &mut self,
        actor_id: Uuid,
        routing_probe_ok: bool,
        now: DateTime<Utc>,
    ) -> Result<RollbackAssessment, MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if self.switched_at.is_none() {
            return Err(MigrationRefusal::NotSwitched);
        }
        if !self.destination_writes.is_empty() {
            return Err(MigrationRefusal::DestinationWritesDetected {
                count: self.destination_writes.len(),
            });
        }
        if self.phase == MigrationPhase::RolledBack {
            return Ok(RollbackAssessment {
                observation_id: Uuid::nil(),
                checked_at: now,
                routing_only: true,
                conflicts: Vec::new(),
                preserved_destination_objects: Vec::new(),
            });
        }
        if !matches!(self.phase, MigrationPhase::CutoverLive | MigrationPhase::Accepted) {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "rollback_before_writes".to_string(),
                reason: "job is not live at the cutover destination".to_string(),
            });
        }
        if !routing_probe_ok {
            return Err(MigrationRefusal::VerificationFailed {
                reasons: vec!["routing rollback probe failed".to_string()],
            });
        }
        let cutover_revision = self.cutover_revision.clone().unwrap_or_default();
        self.start_step(MigrationStep::RoutingRollback, &cutover_revision, now)?;
        let result_digest = self.manifest.sha256.clone();
        self.complete_step(
            MigrationStep::RoutingRollback,
            &cutover_revision,
            &result_digest,
            0,
            Some("verified routing rollback before destination writes".to_string()),
            now,
        )?;
        self.active_writer = ActiveWriter::Source;
        self.billing.source_active = true;
        self.billing.destination_active = false;
        self.billing.events.push(BillingEvent {
            at: now,
            source_active: true,
            destination_active: false,
            note: "routing rollback reactivated retained source".to_string(),
        });
        let before = self.phase;
        self.phase = MigrationPhase::RolledBack;
        self.rollback = Some(RollbackRecord {
            kind: "routing_only".to_string(),
            at: now,
            actor_id,
            routing_only: true,
            observation_id: None,
            preserved_destination_objects: Vec::new(),
        });
        self.audit(
            actor_id,
            "rollback.routing",
            Some(before),
            Some(MigrationPhase::RolledBack),
            format!("cutover_revision={cutover_revision} source retained"),
            now,
        );
        Ok(RollbackAssessment {
            observation_id: Uuid::nil(),
            checked_at: now,
            routing_only: true,
            conflicts: Vec::new(),
            preserved_destination_objects: Vec::new(),
        })
    }

    /// Validates a two-sided comparison for a data rollback after destination
    /// writes without mutating the job.
    pub fn assess_data_rollback(
        &self,
        comparison: &RollbackComparison,
        now: DateTime<Utc>,
    ) -> Result<RollbackAssessment, MigrationRefusal> {
        if self.switched_at.is_none() {
            return Err(MigrationRefusal::NotSwitched);
        }
        if !matches!(
            self.phase,
            MigrationPhase::CutoverLive | MigrationPhase::Accepted
        ) {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "assess_data_rollback".to_string(),
                reason: "two-sided rollback requires a live deployment".to_string(),
            });
        }
        if !self.destination_writes.is_empty() {
            self.validate_comparison(comparison, now)?;
        } else {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "rollback_after_writes".to_string(),
                reason: "no destination writes detected; use routing rollback".to_string(),
            });
        }
        let revision = self.cutover_revision.clone().unwrap_or_default();
        if let Err(refusal) = self.require_approval(ApprovalKind::Rollback, &revision) {
            return Err(refusal);
        }
        let preserved_destination_objects: Vec<String> = comparison
            .conflicts
            .iter()
            .filter(|conflict| conflict.kind != ConflictKind::SourceOnly)
            .map(|conflict| conflict.key.clone())
            .collect();
        Ok(RollbackAssessment {
            observation_id: comparison.observation_id,
            checked_at: now,
            routing_only: false,
            conflicts: comparison.conflicts.clone(),
            preserved_destination_objects,
        })
    }

    /// Data rollback after destination writes: fresh two-sided comparison,
    /// explicit dispositions, rollback approval, no silent deletion.
    pub fn rollback_after_writes(
        &mut self,
        comparison: RollbackComparison,
        actor_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<RollbackAssessment, MigrationRefusal> {
        if self.paused {
            return Err(MigrationRefusal::Paused);
        }
        if self.switched_at.is_none() {
            return Err(MigrationRefusal::NotSwitched);
        }
        if !matches!(self.phase, MigrationPhase::CutoverLive | MigrationPhase::Accepted) {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "rollback_after_writes".to_string(),
                reason: "two-sided rollback requires a live deployment".to_string(),
            });
        }
        if self.destination_writes.is_empty() {
            return Err(MigrationRefusal::InvalidState {
                phase: self.phase,
                action: "rollback_after_writes".to_string(),
                reason: "no destination writes detected; use routing rollback".to_string(),
            });
        }
        self.validate_comparison(&comparison, now)?;
        let revision = self.cutover_revision.clone().unwrap_or_default();
        self.require_approval(ApprovalKind::Rollback, &revision)?;
        let preserved_destination_objects: Vec<String> = comparison
            .conflicts
            .iter()
            .filter(|conflict| conflict.kind != ConflictKind::SourceOnly)
            .map(|conflict| conflict.key.clone())
            .collect();
        self.start_step(MigrationStep::DataRollback, &revision, now)?;
        let result_digest = self.manifest.sha256.clone();
        self.complete_step(
            MigrationStep::DataRollback,
            &revision,
            &result_digest,
            self.manifest.items.len() as u64,
            Some(format!(
                "observation={} conflicts={} preserved={}",
                comparison.observation_id,
                comparison.conflicts.len(),
                preserved_destination_objects.len()
            )),
            now,
        )?;
        self.record_snapshot(snapshot_for(&self.manifest, "rollback-verified", now))?;
        self.active_writer = ActiveWriter::Source;
        self.billing.source_active = true;
        self.billing.destination_active = false;
        self.billing.events.push(BillingEvent {
            at: now,
            source_active: true,
            destination_active: false,
            note: "two-sided rollback reactivated retained source".to_string(),
        });
        let before = self.phase;
        self.phase = MigrationPhase::RolledBack;
        let assessment = RollbackAssessment {
            observation_id: comparison.observation_id,
            checked_at: now,
            routing_only: false,
            conflicts: comparison.conflicts.clone(),
            preserved_destination_objects,
        };
        self.rollback = Some(RollbackRecord {
            kind: "two_sided_comparison".to_string(),
            at: now,
            actor_id,
            routing_only: false,
            observation_id: Some(comparison.observation_id),
            preserved_destination_objects: assessment.preserved_destination_objects.clone(),
        });
        self.audit(
            actor_id,
            "rollback.data",
            Some(before),
            Some(MigrationPhase::RolledBack),
            format!(
                "observation={} conflicts={} preserved={} source retained",
                comparison.observation_id,
                assessment.conflicts.len(),
                assessment.preserved_destination_objects.len()
            ),
            now,
        );
        Ok(assessment)
    }

}
