//! Enforcement state machine for retention, legal holds, disposal and restore.

use chrono::{DateTime, Duration, Utc};
use std::collections::{BTreeMap, BTreeSet};

use super::inventory::{asset_for, inventory};
use super::types::*;

/// Retention and disposal state for one tenant or review scope.
#[derive(Debug, Default)]
pub struct RetentionEnforcer {
    holds: Vec<LegalHold>,
    disposed: BTreeMap<(InformationClass, String), DateTime<Utc>>,
    disposed_surfaces: BTreeMap<(InformationClass, String), BTreeSet<Surface>>,
    logs: Vec<DisposalLogEntry>,
    exceptions: Vec<DisposalException>,
}

impl RetentionEnforcer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn inventory(&self) -> &'static [InformationAsset] {
        inventory()
    }

    /// When retention for `record` ends. `None` means the trigger has not
    /// happened yet (for example an open HR case with a `RecordClosed` clock).
    pub fn retention_until(&self, record: &TrackedRecord) -> Option<DateTime<Utc>> {
        let asset = asset_for(record.class)?;
        let trigger_at = match record.family {
            RecordFamily::ExportedCopy => record.exported_at.unwrap_or(record.created_at),
            RecordFamily::Derived => record.created_at,
            RecordFamily::Primary => match asset.retention_trigger {
                RetentionTrigger::CreatedAt => record.created_at,
                RetentionTrigger::LastActivity => {
                    record.last_activity_at.unwrap_or(record.created_at)
                }
                RetentionTrigger::RecordClosed | RetentionTrigger::ContractEnd => {
                    record.closed_at?
                }
            },
        };
        let days = match record.family {
            RecordFamily::Primary => asset.retention_days,
            RecordFamily::Derived => asset.derived.retain_days,
            RecordFamily::ExportedCopy if asset.copies.export_allowed => asset.copies.retain_days,
            RecordFamily::ExportedCopy => 0,
        };
        Some(trigger_at + Duration::days(i64::from(days)))
    }

    pub fn active_hold_for(&self, class: InformationClass, record_id: &str) -> Option<&LegalHold> {
        self.holds.iter().find(|hold| hold.covers(class, record_id))
    }

    pub fn place_hold(
        &mut self,
        class: InformationClass,
        record_id: Option<String>,
        owner_ref: &str,
        reason_ref: &str,
        placed_at: DateTime<Utc>,
    ) -> Result<String, RetentionError> {
        if asset_for(class).is_none() {
            return Err(RetentionError::Validation(
                "information class is not in the inventory".to_string(),
            ));
        }
        if owner_ref.trim().is_empty() {
            return Err(RetentionError::Validation(
                "legal hold needs an owning role reference".to_string(),
            ));
        }
        if reason_ref.trim().is_empty() {
            return Err(RetentionError::Validation(
                "legal hold needs a restricted reason reference".to_string(),
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.holds.push(LegalHold {
            id: id.clone(),
            class,
            record_id,
            owner_ref: owner_ref.trim().to_string(),
            reason_ref: reason_ref.trim().to_string(),
            placed_at,
            released_at: None,
        });
        Ok(id)
    }

    /// Release a hold and restart disposal. Retention is not reset: a record
    /// that was already past its window becomes eligible in the next run.
    pub fn release_hold(
        &mut self,
        hold_id: &str,
        released_at: DateTime<Utc>,
    ) -> Result<HoldRelease, RetentionError> {
        let hold = self
            .holds
            .iter_mut()
            .find(|hold| hold.id == hold_id)
            .ok_or_else(|| RetentionError::UnknownHold(hold_id.to_string()))?;
        if hold.released_at.is_some() {
            return Err(RetentionError::HoldAlreadyReleased(hold_id.to_string()));
        }
        hold.released_at = Some(released_at);
        Ok(HoldRelease {
            hold_id: hold_id.to_string(),
            released_at,
            workflow: HoldWorkflow::Restarted,
        })
    }

    pub fn is_disposed(&self, class: InformationClass, record_id: &str) -> bool {
        self.disposed.contains_key(&(class, record_id.to_string()))
    }

    /// Build the disposal plan. Every visible surface is included exactly once;
    /// the encrypted backup is excluded and handled by its own expiry plus
    /// [`Self::filter_restored`].
    pub fn plan_disposal(
        &self,
        record: &TrackedRecord,
        now: DateTime<Utc>,
    ) -> Result<DisposalPlan, RetentionError> {
        if self.is_disposed(record.class, &record.id) {
            return Err(RetentionError::AlreadyDisposed {
                record_id: record.id.clone(),
            });
        }
        if let Some(hold) = self.active_hold_for(record.class, &record.id) {
            return Err(RetentionError::LegalHold {
                record_id: record.id.clone(),
                hold_id: hold.id.clone(),
            });
        }
        let asset = asset_for(record.class).ok_or_else(|| {
            RetentionError::Validation("information class is not in the inventory".to_string())
        })?;
        let retention_until =
            self.retention_until(record)
                .ok_or_else(|| RetentionError::TriggerMissing {
                    record_id: record.id.clone(),
                    trigger: asset.retention_trigger,
                })?;
        if retention_until > now {
            return Err(RetentionError::WithinRetention {
                record_id: record.id.clone(),
                until: retention_until,
            });
        }

        let mut surfaces = BTreeSet::new();
        for surface in asset
            .surfaces
            .iter()
            .copied()
            .filter(|surface| surface.is_live())
        {
            surfaces.insert(surface);
        }
        match record.family {
            RecordFamily::Primary => {}
            RecordFamily::ExportedCopy | RecordFamily::Derived => {
                surfaces.insert(Surface::Primary);
            }
        }
        Ok(DisposalPlan {
            class: record.class,
            record_id: record.id.clone(),
            surfaces: surfaces.into_iter().collect(),
            retention_until,
        })
    }

    /// Execute a disposal. A failed surface leaves the successfully purged
    /// surfaces recorded, raises a [`DisposalException`] and returns an error so
    /// the caller cannot report success. A retry skips surfaces already purged.
    pub fn execute(
        &mut self,
        record: &TrackedRecord,
        now: DateTime<Utc>,
        sink: &mut dyn DisposalSink,
        reason: DisposalReason,
    ) -> Result<DisposalReceipt, RetentionError> {
        let plan = self.plan_disposal(record, now)?;
        let key = (record.class, record.id.clone());
        let already: BTreeSet<Surface> = self
            .disposed_surfaces
            .get(&key)
            .cloned()
            .unwrap_or_default();

        let mut purged = already.clone();
        for surface in plan.surfaces {
            if purged.contains(&surface) {
                continue;
            }
            match sink.purge(surface, record) {
                Ok(()) => {
                    purged.insert(surface);
                    self.disposed_surfaces
                        .entry(key.clone())
                        .or_default()
                        .insert(surface);
                }
                Err(message) => {
                    let exception_id = uuid::Uuid::new_v4().to_string();
                    self.disposed_surfaces.insert(key, purged);
                    self.exceptions.push(DisposalException {
                        id: exception_id.clone(),
                        class: record.class,
                        failed_surface: surface,
                        message: message.clone(),
                        raised_at: now,
                        review: None,
                    });
                    return Err(RetentionError::SurfaceFailed {
                        surface,
                        message,
                        exception_id,
                    });
                }
            }
        }

        self.disposed.insert(key.clone(), now);
        let surfaces_disposed = purged.len();
        self.logs.push(DisposalLogEntry {
            class: record.class,
            surface_count: surfaces_disposed,
            disposed_at: now,
            reason,
        });
        Ok(DisposalReceipt {
            class: record.class,
            surfaces_disposed,
            disposed_at: now,
        })
    }

    pub fn exceptions(&self) -> &[DisposalException] {
        &self.exceptions
    }

    pub fn review_exception(
        &mut self,
        exception_id: &str,
        reviewer_ref: &str,
        decision: ReviewDecision,
        reviewed_at: DateTime<Utc>,
    ) -> Result<(), RetentionError> {
        if reviewer_ref.trim().is_empty() {
            return Err(RetentionError::Validation(
                "an exception review needs a reviewer reference".to_string(),
            ));
        }
        let exception = self
            .exceptions
            .iter_mut()
            .find(|exception| exception.id == exception_id)
            .ok_or_else(|| RetentionError::UnknownException(exception_id.to_string()))?;
        if exception.review.is_some() {
            return Err(RetentionError::ExceptionAlreadyReviewed(
                exception_id.to_string(),
            ));
        }
        exception.review = Some(ExceptionReview {
            reviewer_ref: reviewer_ref.trim().to_string(),
            decision,
            reviewed_at,
        });
        Ok(())
    }

    /// Deletion evidence, safe to keep: no record id or content is present.
    pub fn disposal_log(&self) -> &[DisposalLogEntry] {
        &self.logs
    }

    /// Apply the disposal tombstones to a restored backup. A record (or a
    /// copy/derived row whose parent was disposed) is suppressed, so a restore
    /// cannot silently reintroduce it into search, notifications or retrieval.
    pub fn filter_restored<I>(&self, restored: I) -> RestoreOutcome
    where
        I: IntoIterator<Item = TrackedRecord>,
    {
        let mut kept = Vec::new();
        let mut suppressed_disposed = 0usize;
        for record in restored {
            let direct = self.is_disposed(record.class, &record.id);
            let parent = record
                .parent_id
                .as_deref()
                .is_some_and(|parent_id| self.is_disposed(record.class, parent_id));
            if direct || parent {
                suppressed_disposed += 1;
            } else {
                kept.push(record);
            }
        }
        RestoreOutcome {
            restored: kept,
            suppressed_disposed,
        }
    }
}
