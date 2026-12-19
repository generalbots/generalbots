//! OKR activity log writer (#3221) — one audited row per goals mutation.
//!
//! `okr_activity_log` existed since migration `6.0.14-01-goals` with no
//! consumer. This module is its only writer: every mutation calls
//! [`insert_activity`] inside the same transaction that changes the row, so a
//! failed audit insert rolls the mutation back instead of leaving an unaudited
//! change behind. Reads live in `activity_read.rs`.
//!
//! Rows do not carry prose: `activity_type` is a machine label and the payload
//! lives in `old_value`/`new_value`/`metadata`, so a client can localize the
//! feed without the server shipping translated strings.

use super::*;
use crate::schema::okr_activity_log;

/// Every mutation kind that writes an audit row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OkrActivityType {
    ObjectiveCreated,
    ObjectiveUpdated,
    ObjectiveDeleted,
    KeyResultCreated,
    KeyResultUpdated,
    KeyResultDeleted,
    CheckInRecorded,
    AlignmentChanged,
    CommentAdded,
    CommentDeleted,
    /// A key result gained, replaced or dropped its live metric source
    /// (#3216). The descriptor lives in `metadata.source`, because the goals
    /// schema has no `source_config` column.
    KeyResultSourceConfigured,
    /// One metric source resolution attempt (#3216): `metadata.source_success`
    /// tells a success from a failure, `old_value`/`new_value` carry the value.
    KeyResultSourceSynced,
    /// One checkpoint a goal run executed (#3226). Actor is the system: the
    /// row carries the slot, attempt outcome, reason, duration and an output
    /// excerpt so the activity feed shows what the run actually did.
    GoalRunAutoRun,
    /// One committed import batch (#3214). Its row id is the undo token, so
    /// the row deliberately carries no `objective_id` and survives the undo.
    GoalsImported,
    GoalsImportUndone,
    /// A human graded an objective (#3248): a manual score/status override.
    /// The "why" lives in `metadata.reason`, the actor in `user_id` and the
    /// time in `created_at`.
    ObjectiveGraded,
    /// The objective score/progress and/or its derived badge moved because a
    /// key result changed (#3248). Written by the recompute, never by hand.
    ProgressChanged,
    /// The objective entered the archive (#3249). Nothing was deleted: the row,
    /// its key results, check-ins and grade stay in place.
    ObjectiveArchived,
    /// The objective left the archive (#3249), with everything it kept.
    ObjectiveRestored,
    /// A weekly briefing delivery was recorded (#4221). `metadata.week_key`
    /// makes a retried job idempotent.
    WeeklyBriefing,
    /// A weekly exception was turned into an assigned recovery task (#4222).
    FollowUpAssigned,
    /// An open recovery commitment was reassigned (#4222).
    FollowUpReassigned,
    /// A key result's definition was frozen or revised by an approved
    /// commitment (#4280). `old_value`/`new_value` carry the standard fields,
    /// so a target change is a separate event in history and weekly review.
    CommitmentApproved,
    /// A proposed change to an approved commitment is waiting for a decision.
    CommitmentProposed,
    /// A proposed commitment revision was rejected; the approved target did
    /// not move.
    CommitmentRejected,
    /// #4270 — a key result linked (or unlinked) an engineering milestone.
    MilestoneLinked,
    MilestoneUnlinked,
    MilestoneGateSubmitted,
    MilestoneGateAccepted,
    MilestoneGateRejected,
    MilestoneGateReopened,
}

impl OkrActivityType {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ObjectiveCreated => "objective_created",
            Self::ObjectiveUpdated => "objective_updated",
            Self::ObjectiveDeleted => "objective_deleted",
            Self::KeyResultCreated => "key_result_created",
            Self::KeyResultUpdated => "key_result_updated",
            Self::KeyResultDeleted => "key_result_deleted",
            Self::CheckInRecorded => "check_in_recorded",
            Self::AlignmentChanged => "alignment_changed",
            Self::CommentAdded => "comment_added",
            Self::CommentDeleted => "comment_deleted",
            Self::KeyResultSourceConfigured => "key_result_source_configured",
            Self::KeyResultSourceSynced => "key_result_source_synced",
            Self::GoalRunAutoRun => "goal_run_auto_run",
            Self::GoalsImported => "goals_imported",
            Self::GoalsImportUndone => "goals_import_undone",
            Self::ObjectiveGraded => "objective_graded",
            Self::ProgressChanged => "progress_changed",
            Self::ObjectiveArchived => "objective_archived",
            Self::ObjectiveRestored => "objective_restored",
            Self::WeeklyBriefing => "weekly_briefing",
            Self::FollowUpAssigned => "goals_followup_assigned",
            Self::FollowUpReassigned => "goals_followup_reassigned",
            Self::CommitmentApproved => "commitment_approved",
            Self::CommitmentProposed => "commitment_proposed",
            Self::CommitmentRejected => "commitment_rejected",
            Self::MilestoneLinked => "milestone_linked",
            Self::MilestoneUnlinked => "milestone_unlinked",
            Self::MilestoneGateSubmitted => "milestone_gate_submitted",
            Self::MilestoneGateAccepted => "milestone_gate_accepted",
            Self::MilestoneGateRejected => "milestone_gate_rejected",
            Self::MilestoneGateReopened => "milestone_gate_reopened",
        }
    }
}

/// The four scope values every handler already resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActivityContext {
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub user_id: Uuid,
}

impl ActivityContext {
    pub(crate) fn new(org_id: Uuid, bot_id: Uuid, branch_id: Uuid, user_id: Uuid) -> Self {
        Self {
            org_id,
            bot_id,
            branch_id,
            user_id,
        }
    }
}

/// A mutation description before it is turned into a row. Keeping the draft
/// separate from [`ActivityRecord`] lets callers (and tests) build the payload
/// without a database or a timestamp.
#[derive(Debug, Clone)]
pub(crate) struct ActivityDraft {
    pub context: ActivityContext,
    pub activity_type: OkrActivityType,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub old_value: Option<serde_json::Value>,
    pub new_value: Option<serde_json::Value>,
    pub metadata: serde_json::Value,
}

impl ActivityDraft {
    pub(crate) fn new(context: ActivityContext, activity_type: OkrActivityType) -> Self {
        Self {
            context,
            activity_type,
            objective_id: None,
            key_result_id: None,
            old_value: None,
            new_value: None,
            metadata: serde_json::Value::Object(serde_json::Map::new()),
        }
    }

    pub(crate) fn objective(mut self, objective_id: Uuid) -> Self {
        self.objective_id = Some(objective_id);
        self
    }

    pub(crate) fn key_result(mut self, key_result_id: Uuid) -> Self {
        self.key_result_id = Some(key_result_id);
        self
    }

    pub(crate) fn old_value(mut self, value: serde_json::Value) -> Self {
        self.old_value = Some(value);
        self
    }

    pub(crate) fn new_value(mut self, value: serde_json::Value) -> Self {
        self.new_value = Some(value);
        self
    }

    pub(crate) fn metadata(mut self, metadata: serde_json::Value) -> Self {
        self.metadata = metadata;
        self
    }
}

#[derive(Debug, Clone, Queryable, Selectable, Insertable)]
#[diesel(table_name = okr_activity_log)]
pub struct ActivityRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub user_id: Uuid,
    pub activity_type: String,
    pub description: Option<String>,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

/// Turn a draft into the row that is inserted. Pure: no connection, no clock
/// beyond `Utc::now()`, so the mapping is testable offline.
pub(crate) fn build_activity_record(draft: ActivityDraft) -> ActivityRecord {
    ActivityRecord {
        id: Uuid::new_v4(),
        org_id: draft.context.org_id,
        bot_id: draft.context.bot_id,
        objective_id: draft.objective_id,
        key_result_id: draft.key_result_id,
        user_id: draft.context.user_id,
        activity_type: draft.activity_type.as_str().to_string(),
        description: None,
        old_value: draft.old_value.map(|value| value.to_string()),
        new_value: draft.new_value.map(|value| value.to_string()),
        metadata: draft.metadata,
        created_at: Utc::now(),
        branch_id: draft.context.branch_id,
    }
}

/// Write one audit row. Callers invoke this inside the mutation's transaction
/// so a failed audit insert rolls the mutation back instead of leaving an
/// unaudited change behind.
pub(crate) fn insert_activity(
    conn: &mut PgConnection,
    draft: ActivityDraft,
) -> Result<(), GoalsError> {
    let record = build_activity_record(draft);
    diesel::insert_into(okr_activity_log::table)
        .values(&record)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// JSON snapshot of an objective, used as `old_value`/`new_value`.
pub(crate) fn objective_activity_value(record: &ObjectiveRecord) -> serde_json::Value {
    serde_json::json!({
        "id": record.id,
        "parent_id": record.parent_id,
        "title": record.title,
        "description": record.description,
        "period": record.period,
        "period_start": record.period_start,
        "period_end": record.period_end,
        "status": record.status,
        "progress": record.progress,
        "visibility": record.visibility,
        "weight": record.weight,
        "tags": record.tags,
        "archived_at": record.archived_at,
    })
}

/// JSON snapshot of a key result, used as `old_value`/`new_value`.
pub(crate) fn key_result_activity_value(record: &KeyResultRecord) -> serde_json::Value {
    serde_json::json!({
        "id": record.id,
        "objective_id": record.objective_id,
        "title": record.title,
        "description": record.description,
        "metric_type": record.metric_type,
        "start_value": record.start_value,
        "target_value": record.target_value,
        "current_value": record.current_value,
        "unit": record.unit,
        "weight": record.weight,
        "status": record.status,
        "due_date": record.due_date,
    })
}
