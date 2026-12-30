//! Pure Rust Project Gantt geometry derived from a schedule result.
//!
//! Rows, working/non-working bands, baseline bars, dependency endpoints,
//! milestones, critical-path styles and accessible labels are computed from
//! an immutable schedule snapshot. Rendering never updates actuals, dates or
//! baselines; drag previews are explicit non-applying previews and refuse
//! unsupported constraints.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::display_list::Color;
use crate::text::FontRegistry;

#[path = "gantt_render.rs"]
mod render;
#[path = "bridge_gantt.rs"]
mod bridge_gantt;

pub use bridge_gantt::{
    decode_preview_request, encode_preview_request, run_preview_request,
    DecodedPreviewRequest, GanttPreviewCodecError, MAX_GANTT_DAY, MAX_GANTT_HOLIDAYS,
    MAX_GANTT_MESSAGE_BYTES, MAX_GANTT_REASON_BYTES,
};

pub const MAX_GANTT_ROWS: usize = 200;
pub const MAX_GANTT_DAYS: i64 = 400;
pub const MAX_DATE_MARGIN_DAYS: i64 = 14;
pub const MAX_ROW_MARGIN: usize = 4;
pub const MILESTONE_MARKER_SIZE_CSS_PX: f64 = 10.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GanttError {
    InvalidRequest(&'static str),
    NonFinite(&'static str),
    DuplicateUid(u32),
    UnknownDependency(u32),
    NonWorkingProposal,
}

impl fmt::Display for GanttError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GanttError::InvalidRequest(label) => write!(f, "Gantt request is invalid: {label}"),
            GanttError::NonFinite(label) => write!(f, "{label} must be finite"),
            GanttError::DuplicateUid(uid) => write!(f, "duplicate task uid {uid}"),
            GanttError::UnknownDependency(uid) => write!(f, "dependency references unknown task {uid}"),
            GanttError::NonWorkingProposal => write!(f, "proposed drag span is invalid"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GanttZoom {
    Day,
    Week,
    Month,
    Quarter,
}

impl GanttZoom {
    pub const fn px_per_day(self) -> f64 {
        match self {
            GanttZoom::Day => 40.0,
            GanttZoom::Week => 18.0,
            GanttZoom::Month => 6.0,
            GanttZoom::Quarter => 2.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkCalendar {
    /// Monday-first weekday flags: index 0 = Monday, 6 = Sunday.
    pub working_weekdays: [bool; 7],
    /// Day numbers with integer day 0 = Monday in the fixture calendar.
    pub holidays: BTreeSet<i64>,
}

impl WorkCalendar {
    pub fn standard() -> Self {
        Self {
            working_weekdays: [true, true, true, true, true, false, false],
            holidays: BTreeSet::new(),
        }
    }

    pub fn is_working_day(&self, day: i64) -> bool {
        let weekday = day.rem_euclid(7) as usize;
        self.working_weekdays.get(weekday).copied().unwrap_or(false) && !self.holidays.contains(&day)
    }

    pub fn is_holiday(&self, day: i64) -> bool {
        self.holidays.contains(&day)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaselineBar {
    pub start_day: i64,
    pub end_day: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskConstraint {
    AsSoonAsPossible,
    MustStartOn(i64),
    Unsupported(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GanttTask {
    pub uid: u32,
    pub name: String,
    pub start_day: i64,
    pub end_day: i64,
    pub is_milestone: bool,
    pub is_critical: bool,
    pub baseline: Option<BaselineBar>,
    pub actual_start_day: Option<i64>,
    pub actual_end_day: Option<i64>,
    pub parent_uid: Option<u32>,
    pub depth: u32,
    pub constraint: Option<TaskConstraint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyKind {
    FinishToStart,
    StartToStart,
    FinishToFinish,
    StartToFinish,
}

impl DependencyKind {
    pub const fn code(self) -> &'static str {
        match self {
            DependencyKind::FinishToStart => "FS",
            DependencyKind::StartToStart => "SS",
            DependencyKind::FinishToFinish => "FF",
            DependencyKind::StartToFinish => "SF",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub predecessor_uid: u32,
    pub successor_uid: u32,
    pub kind: DependencyKind,
    pub lag_days: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleResult {
    pub tasks: Vec<GanttTask>,
    pub dependencies: Vec<Dependency>,
    pub calendar: WorkCalendar,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GanttRenderRequest {
    pub visible_start_day: i64,
    pub visible_end_day: i64,
    pub zoom: GanttZoom,
    pub row_height_css_px: f64,
    pub first_visible_row: usize,
    pub visible_rows: usize,
    pub collapsed_uids: BTreeSet<u32>,
    pub date_margin_days: i64,
    pub row_margin: usize,
    pub max_days: usize,
    pub max_rows: usize,
}

impl GanttRenderRequest {
    pub fn new(visible_start_day: i64, visible_end_day: i64, zoom: GanttZoom) -> Self {
        Self {
            visible_start_day,
            visible_end_day,
            zoom,
            row_height_css_px: 36.0,
            first_visible_row: 0,
            visible_rows: 40,
            collapsed_uids: BTreeSet::new(),
            date_margin_days: 1,
            row_margin: 1,
            max_days: 120,
            max_rows: 80,
        }
    }

    pub fn validate(&self) -> Result<(), GanttError> {
        if self.visible_end_day < self.visible_start_day {
            return Err(GanttError::InvalidRequest("visible date range"));
        }
        if !self.row_height_css_px.is_finite() || self.row_height_css_px <= 0.0 || self.row_height_css_px > 1000.0 {
            return Err(GanttError::NonFinite("row height"));
        }
        if self.zoom.px_per_day() <= 0.0 {
            return Err(GanttError::InvalidRequest("zoom"));
        }
        if self.date_margin_days < 0 || self.date_margin_days > MAX_DATE_MARGIN_DAYS {
            return Err(GanttError::InvalidRequest("date margin"));
        }
        if self.row_margin > MAX_ROW_MARGIN {
            return Err(GanttError::InvalidRequest("row margin"));
        }
        if self.visible_rows == 0 || self.visible_rows > MAX_GANTT_ROWS {
            return Err(GanttError::InvalidRequest("visible rows"));
        }
        if self.max_rows == 0 || self.max_rows > MAX_GANTT_ROWS {
            return Err(GanttError::InvalidRequest("max rows"));
        }
        if self.max_days == 0 || self.max_days as i64 > MAX_GANTT_DAYS {
            return Err(GanttError::InvalidRequest("max days"));
        }
        let span = self
            .visible_end_day
            .checked_sub(self.visible_start_day)
            .and_then(|v| v.checked_add(1))
            .ok_or(GanttError::InvalidRequest("day span"))?;
        let padded = span
            .checked_add(self.date_margin_days.saturating_mul(2))
            .ok_or(GanttError::InvalidRequest("day span"))?;
        if padded > self.max_days as i64 {
            return Err(GanttError::InvalidRequest("day span exceeds max days"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GanttBar {
    pub start_day: i64,
    pub end_day: i64,
    pub x_css_px: f64,
    pub width_css_px: f64,
    pub critical: bool,
    pub fill: Color,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MilestoneMarker {
    pub day: i64,
    pub x_css_px: f64,
    pub size_css_px: f64,
    pub visible: bool,
    pub critical: bool,
    pub fill: Color,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkingBand {
    pub start_day: i64,
    pub end_day: i64,
    pub working: bool,
    pub holiday: bool,
    pub x_css_px: f64,
    pub width_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GanttRow {
    pub uid: u32,
    pub name: String,
    pub depth: u32,
    pub top_css_px: f64,
    pub height_css_px: f64,
    pub bar: Option<GanttBar>,
    pub baseline_bar: Option<GanttBar>,
    pub milestone: Option<MilestoneMarker>,
    pub accessible_label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DependencyEndpoint {
    pub predecessor_uid: u32,
    pub successor_uid: u32,
    pub kind: DependencyKind,
    pub code: &'static str,
    pub from_x_css_px: f64,
    pub from_y_css_px: f64,
    pub to_x_css_px: f64,
    pub to_y_css_px: f64,
    pub lag_days: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GanttGeometry {
    pub zoom: GanttZoom,
    pub px_per_day: f64,
    pub effective_start_day: i64,
    pub effective_end_day: i64,
    pub rows: Vec<GanttRow>,
    pub working_bands: Vec<WorkingBand>,
    pub dependency_endpoints: Vec<DependencyEndpoint>,
    pub rendered_days: usize,
    pub rendered_rows: usize,
}

pub use render::render_gantt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewRefusal {
    UnsupportedConstraint { uid: u32, reason: String },
    InvalidRange { start_day: i64, end_day: i64 },
    NonWorkingStart { day: i64 },
}

impl fmt::Display for PreviewRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PreviewRefusal::UnsupportedConstraint { uid, reason } => {
                write!(f, "task {uid} has unsupported constraint: {reason}")
            }
            PreviewRefusal::InvalidRange { start_day, end_day } => {
                write!(f, "drag preview range {start_day}..{end_day} is invalid")
            }
            PreviewRefusal::NonWorkingStart { day } => {
                write!(f, "drag preview cannot start on non-working day {day}")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragPreview {
    pub task_uid: u32,
    pub start_day: i64,
    pub end_day: i64,
    pub preview_only: bool,
    pub requires_explicit_commit: bool,
    pub applied: bool,
}

/// Produces a non-applying drag preview; unsupported constraints are refused.
/// Rendering and previewing cannot mutate the task, actuals, dates or baseline.
pub fn preview_drag(
    task: &GanttTask,
    proposed_start_day: i64,
    proposed_end_day: i64,
    calendar: &WorkCalendar,
) -> Result<DragPreview, PreviewRefusal> {
    if let Some(TaskConstraint::Unsupported(reason)) = &task.constraint {
        return Err(PreviewRefusal::UnsupportedConstraint {
            uid: task.uid,
            reason: reason.clone(),
        });
    }
    if proposed_end_day < proposed_start_day {
        return Err(PreviewRefusal::InvalidRange {
            start_day: proposed_start_day,
            end_day: proposed_end_day,
        });
    }
    if !calendar.is_working_day(proposed_start_day) {
        return Err(PreviewRefusal::NonWorkingStart {
            day: proposed_start_day,
        });
    }
    Ok(DragPreview {
        task_uid: task.uid,
        start_day: proposed_start_day,
        end_day: proposed_end_day,
        preview_only: true,
        requires_explicit_commit: true,
        applied: false,
    })
}


#[cfg(test)]
#[path = "gantt_tests.rs"]
mod tests;
