//! Serializable geometry DTOs exposed through the Project timeline API.
//!
//! These records mirror the validated `botooxml::gantt::GanttGeometry` output
//! without leaking botooxml's non-serde core types into the server JSON model.

use botooxml::gantt::{
    GanttBar, GanttGeometry, GanttRow, GanttZoom, MilestoneMarker, WorkingBand,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineGanttGeometry {
    pub zoom: String,
    pub px_per_day: f64,
    pub effective_start_day: i64,
    pub effective_end_day: i64,
    pub rendered_days: usize,
    pub rendered_rows: usize,
    pub rows: Vec<TimelineGanttRow>,
    pub working_bands: Vec<TimelineGanttWorkingBand>,
    pub dependency_endpoints: Vec<TimelineGanttDependencyEndpoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineGanttRow {
    pub uid: u32,
    pub name: String,
    pub depth: u32,
    pub top_css_px: f64,
    pub height_css_px: f64,
    pub bar: Option<TimelineGanttBar>,
    pub baseline_bar: Option<TimelineGanttBar>,
    pub milestone: Option<TimelineGanttMilestone>,
    pub accessible_label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineGanttBar {
    pub start_day: i64,
    pub end_day: i64,
    pub x_css_px: f64,
    pub width_css_px: f64,
    pub critical: bool,
    pub fill: TimelineGanttColor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineGanttMilestone {
    pub day: i64,
    pub x_css_px: f64,
    pub size_css_px: f64,
    pub visible: bool,
    pub critical: bool,
    pub fill: TimelineGanttColor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineGanttWorkingBand {
    pub start_day: i64,
    pub end_day: i64,
    pub working: bool,
    pub holiday: bool,
    pub x_css_px: f64,
    pub width_css_px: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineGanttDependencyEndpoint {
    pub predecessor_uid: u32,
    pub successor_uid: u32,
    pub kind: String,
    pub code: String,
    pub from_x_css_px: f64,
    pub from_y_css_px: f64,
    pub to_x_css_px: f64,
    pub to_y_css_px: f64,
    pub lag_days: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineGanttColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl From<&GanttGeometry> for TimelineGanttGeometry {
    fn from(geometry: &GanttGeometry) -> Self {
        Self {
            zoom: zoom_name(geometry.zoom).to_string(),
            px_per_day: geometry.px_per_day,
            effective_start_day: geometry.effective_start_day,
            effective_end_day: geometry.effective_end_day,
            rendered_days: geometry.rendered_days,
            rendered_rows: geometry.rendered_rows,
            rows: geometry.rows.iter().map(TimelineGanttRow::from).collect(),
            working_bands: geometry
                .working_bands
                .iter()
                .map(TimelineGanttWorkingBand::from)
                .collect(),
            dependency_endpoints: geometry
                .dependency_endpoints
                .iter()
                .map(|endpoint| TimelineGanttDependencyEndpoint {
                    predecessor_uid: endpoint.predecessor_uid,
                    successor_uid: endpoint.successor_uid,
                    kind: dependency_kind_name(endpoint.kind).to_string(),
                    code: endpoint.code.to_string(),
                    from_x_css_px: endpoint.from_x_css_px,
                    from_y_css_px: endpoint.from_y_css_px,
                    to_x_css_px: endpoint.to_x_css_px,
                    to_y_css_px: endpoint.to_y_css_px,
                    lag_days: endpoint.lag_days,
                })
                .collect(),
        }
    }
}

impl From<&GanttRow> for TimelineGanttRow {
    fn from(row: &GanttRow) -> Self {
        Self {
            uid: row.uid,
            name: row.name.clone(),
            depth: row.depth,
            top_css_px: row.top_css_px,
            height_css_px: row.height_css_px,
            bar: row.bar.as_ref().map(TimelineGanttBar::from),
            baseline_bar: row.baseline_bar.as_ref().map(TimelineGanttBar::from),
            milestone: row.milestone.as_ref().map(TimelineGanttMilestone::from),
            accessible_label: row.accessible_label.clone(),
        }
    }
}

impl From<&GanttBar> for TimelineGanttBar {
    fn from(bar: &GanttBar) -> Self {
        Self {
            start_day: bar.start_day,
            end_day: bar.end_day,
            x_css_px: bar.x_css_px,
            width_css_px: bar.width_css_px,
            critical: bar.critical,
            fill: TimelineGanttColor::from(bar.fill),
        }
    }
}

impl From<&MilestoneMarker> for TimelineGanttMilestone {
    fn from(marker: &MilestoneMarker) -> Self {
        Self {
            day: marker.day,
            x_css_px: marker.x_css_px,
            size_css_px: marker.size_css_px,
            visible: marker.visible,
            critical: marker.critical,
            fill: TimelineGanttColor::from(marker.fill),
        }
    }
}

impl From<&WorkingBand> for TimelineGanttWorkingBand {
    fn from(band: &WorkingBand) -> Self {
        Self {
            start_day: band.start_day,
            end_day: band.end_day,
            working: band.working,
            holiday: band.holiday,
            x_css_px: band.x_css_px,
            width_css_px: band.width_css_px,
        }
    }
}

impl From<botooxml::display_list::Color> for TimelineGanttColor {
    fn from(color: botooxml::display_list::Color) -> Self {
        Self {
            r: color.r,
            g: color.g,
            b: color.b,
            a: color.a,
        }
    }
}

fn zoom_name(zoom: GanttZoom) -> &'static str {
    match zoom {
        GanttZoom::Day => "day",
        GanttZoom::Week => "week",
        GanttZoom::Month => "month",
        GanttZoom::Quarter => "quarter",
    }
}

fn dependency_kind_name(kind: botooxml::gantt::DependencyKind) -> &'static str {
    match kind {
        botooxml::gantt::DependencyKind::FinishToStart => "finish_to_start",
        botooxml::gantt::DependencyKind::StartToStart => "start_to_start",
        botooxml::gantt::DependencyKind::FinishToFinish => "finish_to_finish",
        botooxml::gantt::DependencyKind::StartToFinish => "start_to_finish",
    }
}
