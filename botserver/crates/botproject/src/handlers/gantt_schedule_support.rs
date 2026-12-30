//! Request/response DTOs, calendar/proposal helpers and pure response builders
//! for the server-side Gantt schedule preview/confirm handler.
use super::*;

use botooxml::gantt::{PreviewRefusal, WorkCalendar};
use chrono::NaiveDate;
use serde::Serialize;

use crate::gantt_adapter::{
    date_to_gantt_day, gantt_day_to_date, GanttAdapterError,
};
use crate::types::{ProjectSettings, TaskConstraintType, TaskType, Weekday};

#[derive(Debug, Default, Deserialize)]
pub struct GanttScheduleCalendarInput {
    /// Monday-first weekday flags (0 = Monday … 6 = Sunday), matching
    /// `botooxml::gantt::WorkCalendar::standard()`.
    #[serde(default, alias = "workweek", alias = "working_days")]
    pub working_weekdays: Option<[bool; 7]>,
    /// Holiday day numbers (`0` = Monday 1970-01-05).
    #[serde(default)]
    pub holidays: Option<Vec<i64>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct GanttScheduleChangeRequest {
    /// Optional expected Gantt UID guard; mismatches are refused before write.
    #[serde(default, alias = "uid")]
    pub task_uid: Option<u32>,
    /// Proposed span in Gantt day numbers (0 = Monday 1970-01-05).
    #[serde(default, alias = "start_day")]
    pub proposed_start_day: Option<i64>,
    #[serde(default, alias = "end_day")]
    pub proposed_end_day: Option<i64>,
    /// Civil-date alternative to the proposed Gantt day pair.
    #[serde(default, alias = "start_date")]
    pub proposed_start_date: Option<NaiveDate>,
    #[serde(default, alias = "end_date")]
    pub proposed_end_date: Option<NaiveDate>,
    /// Shift both existing task dates by this many days.
    #[serde(default, alias = "delta_days")]
    pub day_delta: Option<i64>,
    #[serde(default)]
    pub calendar: Option<GanttScheduleCalendarInput>,
    #[serde(default)]
    pub working_weekdays: Option<[bool; 7]>,
    #[serde(default)]
    pub holidays: Option<Vec<i64>>,
    /// `confirm = true` applies; default is a non-mutating preview.
    #[serde(default)]
    pub confirm: Option<bool>,
    /// Inverse alias for `confirm` (`dry_run = true` is a preview).
    #[serde(default)]
    pub dry_run: Option<bool>,
    /// Required optimistic concurrency guard.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GanttScheduleRange {
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub start_day: i64,
    pub end_day: i64,
    pub duration_days: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct GanttScheduleCalendar {
    pub working_weekdays: [bool; 7],
    pub holidays: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GanttScheduleRefusal {
    pub code: String,
    pub reason: String,
    pub task_uid: u32,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct GanttScheduleChangeResponse {
    pub project_id: Uuid,
    pub task_id: Uuid,
    pub task_uid: u32,
    pub mode: String,
    pub preview_only: bool,
    pub requires_explicit_commit: bool,
    pub accepted: bool,
    pub refused: bool,
    pub applied: bool,
    pub durable: bool,
    pub base_revision: u64,
    pub resulting_revision: Option<u64>,
    pub old: GanttScheduleRange,
    pub new: GanttScheduleRange,
    pub warnings: Vec<String>,
    pub refusal: Option<GanttScheduleRefusal>,
    pub code: Option<String>,
    pub reason: Option<String>,
    pub calendar: GanttScheduleCalendar,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<ProjectTask>,
}

pub(super) struct Proposal {
    pub(super) start_day: i64,
    pub(super) end_day: i64,
    pub(super) start_date: NaiveDate,
    pub(super) end_date: NaiveDate,
}

pub(super) fn schedule_error(
    status: StatusCode,
    code: &str,
    message: &str,
    task_uid: Option<u32>,
) -> ApiError {
    let mut body = serde_json::json!({
        "error": message,
        "code": code,
        "durable": false,
        "applied": false,
        "preview_only": true,
        "requires_explicit_commit": true,
    });
    if let (Some(uid), Some(object)) = (task_uid, body.as_object_mut()) {
        object.insert("task_uid".to_string(), serde_json::json!(uid));
    }
    (status, Json(body))
}

pub(super) fn response_json(
    response: &GanttScheduleChangeResponse,
    fallback: &str,
) -> serde_json::Value {
    match serde_json::to_value(response) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("gantt schedule response serialization failed: {error}");
            serde_json::json!({
                "error": fallback,
                "code": "response_serialization_failed",
                "durable": false,
                "applied": false,
            })
        }
    }
}

pub(super) fn refusal_from_preview(
    refusal: PreviewRefusal,
    task_uid: u32,
) -> GanttScheduleRefusal {
    let (code, reason) = match &refusal {
        PreviewRefusal::UnsupportedConstraint { reason, .. } => {
            ("unsupported_constraint", reason.clone())
        }
        PreviewRefusal::InvalidRange { .. } => (
            "invalid_range",
            "Proposed drag span is invalid".to_string(),
        ),
        PreviewRefusal::NonWorkingStart { .. } => (
            "non_working_start",
            "Proposed start is a non-working day".to_string(),
        ),
    };
    GanttScheduleRefusal {
        code: code.to_string(),
        reason,
        task_uid,
        message: refusal.to_string(),
    }
}

fn weekday_from_index(index: usize) -> Option<Weekday> {
    match index {
        0 => Some(Weekday::Monday),
        1 => Some(Weekday::Tuesday),
        2 => Some(Weekday::Wednesday),
        3 => Some(Weekday::Thursday),
        4 => Some(Weekday::Friday),
        5 => Some(Weekday::Saturday),
        6 => Some(Weekday::Sunday),
        _ => None,
    }
}

fn requested_weekdays(
    req: &GanttScheduleChangeRequest,
) -> Option<[bool; 7]> {
    req.working_weekdays
        .or_else(|| req.calendar.as_ref().and_then(|item| item.working_weekdays))
}

fn requested_holidays(req: &GanttScheduleChangeRequest) -> Vec<i64> {
    let mut holidays = Vec::new();
    if let Some(values) = req
        .calendar
        .as_ref()
        .and_then(|calendar| calendar.holidays.as_ref())
    {
        holidays.extend(values.iter().copied());
    }
    if let Some(values) = &req.holidays {
        holidays.extend(values.iter().copied());
    }
    holidays
}

pub(super) fn apply_calendar_overrides(
    calendar: &mut WorkCalendar,
    req: &GanttScheduleChangeRequest,
) {
    if let Some(weekdays) = requested_weekdays(req) {
        calendar.working_weekdays = weekdays;
    }
    for day in requested_holidays(req) {
        calendar.holidays.insert(day);
    }
}

pub(super) fn apply_settings_overrides(
    settings: &mut ProjectSettings,
    req: &GanttScheduleChangeRequest,
) -> Result<(), GanttAdapterError> {
    if let Some(flags) = requested_weekdays(req) {
        let mut days = Vec::new();
        for (index, working) in flags.iter().enumerate() {
            if *working {
                days.extend(weekday_from_index(index));
            }
        }
        settings.working_days = days;
    }
    for day in requested_holidays(req) {
        let date = gantt_day_to_date(day)?;
        if !settings.holidays.contains(&date) {
            settings.holidays.push(date);
        }
    }
    Ok(())
}

pub(super) fn resolve_proposal(
    req: &GanttScheduleChangeRequest,
    old_start_day: i64,
    old_end_day: i64,
) -> Result<Proposal, (&'static str, &'static str)> {
    let has_days = req.proposed_start_day.is_some() || req.proposed_end_day.is_some();
    let has_dates = req.proposed_start_date.is_some() || req.proposed_end_date.is_some();
    if has_days && has_dates {
        return Err((
            "invalid_request",
            "Provide either proposed days or proposed dates, not both",
        ));
    }
    if req.day_delta.is_some() && (has_days || has_dates) {
        return Err((
            "invalid_request",
            "day_delta cannot be combined with explicit proposed dates or days",
        ));
    }
    let (start_day, end_day) = if has_days {
        let start = req.proposed_start_day.ok_or((
            "invalid_request",
            "proposed_start_day and proposed_end_day must be provided together",
        ))?;
        let end = req.proposed_end_day.ok_or((
            "invalid_request",
            "proposed_start_day and proposed_end_day must be provided together",
        ))?;
        (start, end)
    } else if has_dates {
        let start = req.proposed_start_date.ok_or((
            "invalid_request",
            "proposed_start_date and proposed_end_date must be provided together",
        ))?;
        let end = req.proposed_end_date.ok_or((
            "invalid_request",
            "proposed_start_date and proposed_end_date must be provided together",
        ))?;
        let start_day = date_to_gantt_day(start)
            .map_err(|_| ("invalid_request", "proposed start date is out of range"))?;
        let end_day = date_to_gantt_day(end)
            .map_err(|_| ("invalid_request", "proposed end date is out of range"))?;
        (start_day, end_day)
    } else if let Some(delta) = req.day_delta {
        let start = old_start_day
            .checked_add(delta)
            .ok_or(("invalid_request", "day_delta overflows the start day"))?;
        let end = old_end_day
            .checked_add(delta)
            .ok_or(("invalid_request", "day_delta overflows the end day"))?;
        (start, end)
    } else {
        return Err((
            "invalid_request",
            "proposed dates, proposed days or day_delta is required",
        ));
    };
    let start_date = gantt_day_to_date(start_day)
        .map_err(|_| ("invalid_request", "proposed start day is out of range"))?;
    let end_date = gantt_day_to_date(end_day)
        .map_err(|_| ("invalid_request", "proposed end day is out of range"))?;
    Ok(Proposal {
        start_day,
        end_day,
        start_date,
        end_date,
    })
}

pub(super) fn effective_duration(
    task: &ProjectTask,
    settings: &ProjectSettings,
    proposal: &Proposal,
) -> u32 {
    if task.is_milestone
        || matches!(task.task_type, TaskType::Milestone)
        || task.duration_days == 0
    {
        return 0;
    }
    crate::work_time::working_duration_days(
        settings,
        proposal.start_date,
        proposal.end_date,
    )
    .max(1)
}

pub(super) fn warnings_for(
    task: &ProjectTask,
    proposal: &Proposal,
    calendar: &WorkCalendar,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if !calendar.is_working_day(proposal.end_day) {
        warnings.push("end_day_non_working".to_string());
    }
    let must_start_differs = matches!(
        task.meta.constraint_type,
        Some(TaskConstraintType::MustStartOn)
    ) && task
        .meta
        .constraint_date
        .is_some_and(|date| date != proposal.start_date);
    if must_start_differs {
        warnings.push("must_start_on_date_differs".to_string());
    }
    warnings
}

pub(super) fn build_response(
    project_id: Uuid,
    task_id: Uuid,
    task_uid: u32,
    confirm: bool,
    base_revision: u64,
    old: GanttScheduleRange,
    new: GanttScheduleRange,
    calendar: &WorkCalendar,
    warnings: Vec<String>,
    refusal: Option<GanttScheduleRefusal>,
    applied: bool,
    resulting_revision: Option<u64>,
    task: Option<ProjectTask>,
) -> GanttScheduleChangeResponse {
    let code = refusal.as_ref().map(|item| item.code.clone());
    let reason = refusal.as_ref().map(|item| item.reason.clone());
    let refused = refusal.is_some();
    let mut holidays: Vec<i64> = calendar.holidays.iter().copied().collect();
    holidays.sort_unstable();
    GanttScheduleChangeResponse {
        project_id,
        task_id,
        task_uid,
        mode: if confirm { "confirm" } else { "preview" }.to_string(),
        preview_only: !applied,
        requires_explicit_commit: !applied,
        accepted: !refused,
        refused,
        applied,
        durable: applied,
        base_revision,
        resulting_revision,
        old,
        new,
        warnings,
        refusal,
        code,
        reason,
        calendar: GanttScheduleCalendar {
            working_weekdays: calendar.working_weekdays,
            holidays,
        },
        task,
    }
}

pub(super) fn apply_task_change(
    task: &ProjectTask,
    proposal: &Proposal,
    duration_days: u32,
    settings: &ProjectSettings,
) -> ProjectTask {
    let mut updated = task.clone();
    updated.start_date = proposal.start_date;
    updated.end_date = proposal.end_date;
    updated.duration_days = duration_days;
    if updated.duration_working_minutes.is_some() {
        let day_minutes = (f64::from(settings.hours_per_day.max(0.1)) * 60.0)
            .round()
            .max(1.0) as u32;
        updated.duration_working_minutes =
            Some(duration_days.saturating_mul(day_minutes));
    }
    if updated.meta.start_datetime.is_some() {
        updated.meta.start_datetime =
            crate::work_time::working_day_start(settings, proposal.start_date);
    }
    if updated.meta.end_datetime.is_some() {
        updated.meta.end_datetime =
            crate::work_time::working_day_end(settings, proposal.end_date);
    }
    updated.updated_at = Utc::now();
    updated
}
