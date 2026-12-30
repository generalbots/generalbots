use std::collections::{BTreeMap, BTreeSet};

use super::{
    DependencyEndpoint, DependencyKind, GanttBar, GanttError, GanttGeometry, GanttRenderRequest,
    GanttRow, GanttTask, MilestoneMarker, ScheduleResult, WorkingBand,
    MILESTONE_MARKER_SIZE_CSS_PX,
};
use crate::display_list::Color;
use crate::text::FontRegistry;

fn critical_fill() -> Color {
    Color { r: 220, g: 38, b: 38, a: 255 }
}

fn normal_fill() -> Color {
    Color { r: 37, g: 99, b: 235, a: 255 }
}

fn baseline_fill() -> Color {
    Color { r: 107, g: 114, b: 128, a: 255 }
}

pub fn render_gantt(
    schedule: &ScheduleResult,
    request: &GanttRenderRequest,
) -> Result<GanttGeometry, GanttError> {
    request.validate()?;
    let registry = FontRegistry::pinned_defaults();
    let _metrics = registry
        .resolve("Helvetica")
        .face
        .metrics(12.0, false)
        .map_err(|_| GanttError::NonFinite("label metrics"))?;
    let mut task_by_uid: BTreeMap<u32, &GanttTask> = BTreeMap::new();
    for task in &schedule.tasks {
        if task_by_uid.insert(task.uid, task).is_some() {
            return Err(GanttError::DuplicateUid(task.uid));
        }
    }
    for dependency in &schedule.dependencies {
        if !task_by_uid.contains_key(&dependency.predecessor_uid) {
            return Err(GanttError::UnknownDependency(dependency.predecessor_uid));
        }
        if !task_by_uid.contains_key(&dependency.successor_uid) {
            return Err(GanttError::UnknownDependency(dependency.successor_uid));
        }
    }
    let effective_start_day = request.visible_start_day - request.date_margin_days;
    let effective_end_day = request.visible_end_day + request.date_margin_days;
    let px_per_day = request.zoom.px_per_day();
    let mut working_bands: Vec<WorkingBand> = Vec::new();
    let mut day = effective_start_day;
    while day <= effective_end_day {
        let working = schedule.calendar.is_working_day(day);
        let holiday = schedule.calendar.is_holiday(day);
        match working_bands.last_mut() {
            Some(band) if band.working == working && band.holiday == holiday => {
                band.end_day = day;
                band.width_css_px = ((band.end_day - band.start_day + 1) as f64) * px_per_day;
            }
            _ => {
                let x = (day - effective_start_day) as f64 * px_per_day;
                working_bands.push(WorkingBand {
                    start_day: day,
                    end_day: day,
                    working,
                    holiday,
                    x_css_px: x,
                    width_css_px: px_per_day,
                });
            }
        }
        day = day
            .checked_add(1)
            .ok_or(GanttError::InvalidRequest("day overflow"))?;
    }
    let visible_task_indices = flatten_visible_tasks(&schedule.tasks, &request.collapsed_uids);
    let start_index = request.first_visible_row.min(visible_task_indices.len());
    let end_index = start_index
        .saturating_add(request.visible_rows)
        .min(visible_task_indices.len());
    let margin_start = start_index.saturating_sub(request.row_margin);
    let margin_end = end_index
        .saturating_add(request.row_margin)
        .min(visible_task_indices.len());
    let row_count_cap = request.max_rows.min(request.visible_rows.saturating_add(request.row_margin * 2));
    let mut rows = Vec::new();
    for visible_index in margin_start..margin_end {
        if rows.len() >= row_count_cap {
            break;
        }
        let task_index = match visible_task_indices.get(visible_index) {
            Some(index) => *index,
            None => continue,
        };
        let task = match schedule.tasks.get(task_index) {
            Some(task) => task,
            None => continue,
        };
        let top = (visible_index as f64 - request.first_visible_row as f64) * request.row_height_css_px;
        let height = request.row_height_css_px;
        let x_for_day = |origin: i64| -> f64 { (origin - effective_start_day) as f64 * px_per_day };
        let (bar, milestone) = if task.is_milestone {
            let fill = if task.is_critical { critical_fill() } else { normal_fill() };
            let marker = MilestoneMarker {
                day: task.start_day,
                x_css_px: x_for_day(task.start_day) + px_per_day / 2.0,
                size_css_px: MILESTONE_MARKER_SIZE_CSS_PX,
                visible: task.start_day >= effective_start_day && task.start_day <= effective_end_day,
                critical: task.is_critical,
                fill,
            };
            (None, Some(marker))
        } else {
            let fill = if task.is_critical { critical_fill() } else { normal_fill() };
            let width = ((task.end_day - task.start_day + 1).max(1) as f64) * px_per_day;
            (
                Some(GanttBar {
                    start_day: task.start_day,
                    end_day: task.end_day,
                    x_css_px: x_for_day(task.start_day),
                    width_css_px: width,
                    critical: task.is_critical,
                    fill,
                }),
                None,
            )
        };
        let baseline_bar = task.baseline.as_ref().map(|baseline| GanttBar {
            start_day: baseline.start_day,
            end_day: baseline.end_day,
            x_css_px: x_for_day(baseline.start_day),
            width_css_px: ((baseline.end_day - baseline.start_day + 1).max(1) as f64) * px_per_day,
            critical: false,
            fill: baseline_fill(),
        });
        let accessible_label = accessible_label(task);
        rows.push(GanttRow {
            uid: task.uid,
            name: task.name.clone(),
            depth: task.depth,
            top_css_px: top,
            height_css_px: height,
            bar,
            baseline_bar,
            milestone,
            accessible_label,
        });
    }
    let mut row_positions: BTreeMap<u32, (f64, &GanttRow)> = BTreeMap::new();
    for row in &rows {
        row_positions.insert(row.uid, (row.top_css_px + row.height_css_px / 2.0, row));
    }
    let mut dependency_endpoints = Vec::new();
    for dependency in &schedule.dependencies {
        let predecessor = match task_by_uid.get(&dependency.predecessor_uid) {
            Some(task) => *task,
            None => continue,
        };
        let successor = match task_by_uid.get(&dependency.successor_uid) {
            Some(task) => *task,
            None => continue,
        };
        let from_row = row_positions.get(&predecessor.uid);
        let to_row = row_positions.get(&successor.uid);
        if let (Some((from_y, _)), Some((to_y, _))) = (from_row, to_row) {
            let x_for_day = |origin: i64| -> f64 { (origin - effective_start_day) as f64 * px_per_day };
            let (from_x, to_x) = match dependency.kind {
                DependencyKind::FinishToStart => (x_for_day(predecessor.end_day + 1), x_for_day(successor.start_day)),
                DependencyKind::StartToStart => (x_for_day(predecessor.start_day), x_for_day(successor.start_day)),
                DependencyKind::FinishToFinish => (x_for_day(predecessor.end_day + 1), x_for_day(successor.end_day + 1)),
                DependencyKind::StartToFinish => (x_for_day(predecessor.start_day), x_for_day(successor.end_day + 1)),
            };
            dependency_endpoints.push(DependencyEndpoint {
                predecessor_uid: dependency.predecessor_uid,
                successor_uid: dependency.successor_uid,
                kind: dependency.kind,
                code: dependency.kind.code(),
                from_x_css_px: from_x,
                from_y_css_px: *from_y,
                to_x_css_px: to_x,
                to_y_css_px: *to_y,
                lag_days: dependency.lag_days,
            });
        }
    }
    let rendered_days = working_bands
        .iter()
        .map(|band| (band.end_day - band.start_day + 1).max(0) as usize)
        .sum();
    drop(row_positions);
    Ok(GanttGeometry {
        zoom: request.zoom,
        px_per_day,
        effective_start_day,
        effective_end_day,
        rendered_rows: rows.len(),
        rows,
        working_bands,
        dependency_endpoints,
        rendered_days,
    })
}

fn flatten_visible_tasks(tasks: &[GanttTask], collapsed: &BTreeSet<u32>) -> Vec<usize> {
    let mut visible = Vec::new();
    let mut parent_by_uid: BTreeMap<u32, Option<u32>> = BTreeMap::new();
    for task in tasks {
        parent_by_uid.insert(task.uid, task.parent_uid);
    }
    for (index, task) in tasks.iter().enumerate() {
        let mut ancestor = task.parent_uid;
        let mut hidden = false;
        let mut guard = 0usize;
        while let Some(uid) = ancestor {
            if collapsed.contains(&uid) {
                hidden = true;
                break;
            }
            if guard > tasks.len() {
                break;
            }
            guard += 1;
            ancestor = match parent_by_uid.get(&uid) {
                Some(parent) => *parent,
                None => None,
            };
        }
        if !hidden {
            visible.push(index);
        }
    }
    visible
}

fn accessible_label(task: &GanttTask) -> String {
    let mut label = format!(
        "{} (task {}, days {} to {})",
        task.name, task.uid, task.start_day, task.end_day
    );
    if task.is_milestone {
        label.push_str(", milestone");
    }
    if task.is_critical {
        label.push_str(", critical");
    }
    if task.baseline.is_some() {
        label.push_str(", has baseline");
    }
    if task.actual_start_day.is_some() || task.actual_end_day.is_some() {
        label.push_str(", has actuals");
    }
    label
}

#[path = "gantt_render_codec.rs"]
mod codec;
#[cfg(test)]
#[path = "gantt_render_tests.rs"]
mod tests;

impl GanttRenderRequest {
    /// Maximum bounded request size for the `GBGR1` render codec.
    pub const RENDER_MESSAGE_MAX_BYTES: usize = crate::gantt::MAX_GANTT_MESSAGE_BYTES;
    /// Maximum bounded response size for the `GBGR1` render codec.
    pub const RENDER_OUTPUT_MAX_BYTES: usize = codec::MAX_GANTT_RENDER_OUTPUT_BYTES;

    /// Runs one bounded `GBGR1` render request and returns the normalized
    /// render geometry (or a typed error response) as UTF-8 bytes.
    pub fn run_render_request(input: &[u8]) -> Vec<u8> {
        codec::run_render_request(input)
    }
}
