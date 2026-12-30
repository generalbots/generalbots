//! Bounded `GBGR1` codec for the shared native/WASM Gantt render geometry.
//!
//! Requests carry one immutable schedule snapshot (tasks, dependencies and
//! work calendar) plus an explicit bounded viewport request. Responses
//! serialize normalized render geometry: stable row UIDs/order, fixed-point
//! milli-CSS-pixel coordinates, colors, labels and dependency endpoints. No
//! file, network or mutation is available and the request bytes are never
//! modified.

use std::collections::BTreeSet;

use crate::bridge::{hex_decode, hex_encode};
use crate::gantt::{
    BaselineBar, Dependency, DependencyKind, GanttError, GanttGeometry, GanttRenderRequest,
    GanttTask, GanttZoom, ScheduleResult, TaskConstraint, WorkCalendar, MAX_GANTT_DAY,
    MAX_GANTT_HOLIDAYS, MAX_GANTT_MESSAGE_BYTES, MAX_GANTT_REASON_BYTES,
};
use super::render_gantt;

pub const MAX_GANTT_RENDER_TASKS: usize = 400;
pub const MAX_GANTT_RENDER_DEPENDENCIES: usize = 1000;
pub const MAX_GANTT_RENDER_NAME_BYTES: usize = 256;
pub const MAX_GANTT_RENDER_OUTPUT_BYTES: usize = 32 * 1024;
const MAX_RAW_INDEX: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CodecError {
    TooLarge,
    MalformedEncoding,
    InvalidRequest,
    NonFinite,
    DuplicateUid,
    UnknownDependency,
}

impl CodecError {
    const fn code(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::MalformedEncoding => "malformed_encoding",
            Self::InvalidRequest => "invalid_request",
            Self::NonFinite => "non_finite",
            Self::DuplicateUid => "duplicate_uid",
            Self::UnknownDependency => "unknown_dependency",
        }
    }
}

fn malformed() -> CodecError { CodecError::MalformedEncoding }

fn field<'a>(value: Option<&'a str>, prefix: &str) -> Result<&'a str, CodecError> {
    value.and_then(|item| item.strip_prefix(prefix)).ok_or_else(malformed)
}

fn parse_bounded(value: &str, min: i64, max: i64) -> Result<i64, CodecError> {
    let parsed = value.parse::<i64>().map_err(|_| malformed())?;
    if !(min..=max).contains(&parsed) {
        return Err(malformed());
    }
    Ok(parsed)
}

fn parse_day(value: &str) -> Result<i64, CodecError> {
    if value.is_empty() {
        return Err(malformed());
    }
    parse_bounded(value, -MAX_GANTT_DAY, MAX_GANTT_DAY)
}

fn parse_optional_day(value: &str) -> Result<Option<i64>, CodecError> {
    if value.is_empty() { return Ok(None); }
    Ok(Some(parse_day(value)?))
}

fn parse_u32(value: &str, min: u32, max: u32) -> Result<u32, CodecError> {
    let parsed = value.parse::<u32>().map_err(|_| malformed())?;
    if !(min..=max).contains(&parsed) {
        return Err(malformed());
    }
    Ok(parsed)
}

fn parse_usize(value: &str) -> Result<usize, CodecError> {
    let parsed = value.parse::<usize>().map_err(|_| malformed())?;
    if parsed > MAX_RAW_INDEX { return Err(malformed()); }
    Ok(parsed)
}

fn parse_flag(value: &str) -> Result<bool, CodecError> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(malformed()),
    }
}

fn parse_hex_text(value: &str, max_bytes: usize) -> Result<String, CodecError> {
    if value.len() > max_bytes.saturating_mul(2) {
        return Err(CodecError::TooLarge);
    }
    let bytes = hex_decode(value).map_err(|_| malformed())?;
    if bytes.len() > max_bytes {
        return Err(CodecError::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| malformed())
}

fn parse_constraint(value: &str) -> Result<Option<TaskConstraint>, CodecError> {
    if value == "none" { return Ok(None); }
    if value == "as_soon_as_possible" { return Ok(Some(TaskConstraint::AsSoonAsPossible)); }
    if let Some(day) = value.strip_prefix("must_start_on:") {
        return Ok(Some(TaskConstraint::MustStartOn(parse_day(day)?)));
    }
    if let Some(encoded) = value.strip_prefix("unsupported:") {
        return Ok(Some(TaskConstraint::Unsupported(parse_hex_text(
            encoded,
            MAX_GANTT_REASON_BYTES,
        )?)));
    }
    Err(malformed())
}

fn parse_task(value: &str) -> Result<GanttTask, CodecError> {
    let fields: Vec<&str> = value.split(';').collect();
    if fields.len() != 13 {
        return Err(malformed());
    }
    let baseline = match (fields[6], fields[7]) {
        ("", "") => None,
        (start, end) if !start.is_empty() && !end.is_empty() => Some(BaselineBar {
            start_day: parse_day(start)?,
            end_day: parse_day(end)?,
        }),
        _ => return Err(malformed()),
    };
    let parent_uid = if fields[10].is_empty() { None } else { Some(parse_u32(fields[10], 1, u32::MAX)?) };
    Ok(GanttTask {
        uid: parse_u32(fields[0], 1, u32::MAX)?,
        name: parse_hex_text(fields[1], MAX_GANTT_RENDER_NAME_BYTES)?,
        start_day: parse_day(fields[2])?,
        end_day: parse_day(fields[3])?,
        is_milestone: parse_flag(fields[4])?,
        is_critical: parse_flag(fields[5])?,
        baseline,
        actual_start_day: parse_optional_day(fields[8])?,
        actual_end_day: parse_optional_day(fields[9])?,
        parent_uid,
        depth: fields[11].parse::<u32>().map_err(|_| malformed())?,
        constraint: parse_constraint(fields[12])?,
    })
}

fn parse_dependency(value: &str) -> Result<Dependency, CodecError> {
    let fields: Vec<&str> = value.split(':').collect();
    if fields.len() != 4 {
        return Err(malformed());
    }
    let kind = match fields[2] {
        "FS" => DependencyKind::FinishToStart,
        "SS" => DependencyKind::StartToStart,
        "FF" => DependencyKind::FinishToFinish,
        "SF" => DependencyKind::StartToFinish,
        _ => return Err(malformed()),
    };
    Ok(Dependency {
        predecessor_uid: parse_u32(fields[0], 1, u32::MAX)?,
        successor_uid: parse_u32(fields[1], 1, u32::MAX)?,
        kind,
        lag_days: fields[3].parse::<i32>().map_err(|_| malformed())?,
    })
}

fn parse_zoom(value: &str) -> Result<GanttZoom, CodecError> {
    match value {
        "day" => Ok(GanttZoom::Day),
        "week" => Ok(GanttZoom::Week),
        "month" => Ok(GanttZoom::Month),
        "quarter" => Ok(GanttZoom::Quarter),
        _ => Err(malformed()),
    }
}

fn parse_view(value: &str) -> Result<GanttRenderRequest, CodecError> {
    let fields: Vec<&str> = value.split(':').collect();
    if fields.len() != 10 {
        return Err(malformed());
    }
    let row_height_milli = parse_bounded(fields[3], -1_000_000_000, 1_000_000_000)?;
    Ok(GanttRenderRequest {
        visible_start_day: parse_day(fields[0])?,
        visible_end_day: parse_day(fields[1])?,
        zoom: parse_zoom(fields[2])?,
        row_height_css_px: row_height_milli as f64 / 1000.0,
        first_visible_row: parse_usize(fields[4])?,
        visible_rows: parse_usize(fields[5])?,
        collapsed_uids: BTreeSet::new(),
        date_margin_days: parse_bounded(fields[6], -1_000_000, 1_000_000)?,
        row_margin: parse_usize(fields[7])?,
        max_days: parse_usize(fields[8])?,
        max_rows: parse_usize(fields[9])?,
    })
}

fn parse_collapsed(value: &str, collapsed: &mut BTreeSet<u32>) -> Result<(), CodecError> {
    if value.is_empty() { return Ok(()); }
    let items: Vec<&str> = value.split(',').collect();
    if items.len() > MAX_GANTT_RENDER_TASKS { return Err(CodecError::TooLarge); }
    for item in items { collapsed.insert(parse_u32(item, 1, u32::MAX)?); }
    Ok(())
}

fn parse_calendar(value: &str) -> Result<WorkCalendar, CodecError> {
    let (weekdays_raw, holidays_raw) = value.split_once(':').ok_or_else(malformed)?;
    if weekdays_raw.len() != 7 { return Err(malformed()); }
    let mut working_weekdays = [false; 7];
    for (index, ch) in weekdays_raw.chars().enumerate() {
        working_weekdays[index] = match ch {
            '0' => false,
            '1' => true,
            _ => return Err(malformed()),
        };
    }
    let mut holidays = BTreeSet::new();
    if !holidays_raw.is_empty() {
        let mut count = 0usize;
        for raw in holidays_raw.split(',') {
            count += 1;
            if count > MAX_GANTT_HOLIDAYS { return Err(CodecError::TooLarge); }
            holidays.insert(parse_day(raw)?);
        }
    }
    Ok(WorkCalendar { working_weekdays, holidays })
}

fn decode_render_request(input: &[u8]) -> Result<(ScheduleResult, GanttRenderRequest), CodecError> {
    if input.len() > MAX_GANTT_MESSAGE_BYTES { return Err(CodecError::TooLarge); }
    let text = std::str::from_utf8(input).map_err(|_| malformed())?;
    let text = text.strip_suffix('\n').unwrap_or(text);
    let mut parts = text.split('|');
    if parts.next() != Some("GBGR1") {
        return Err(malformed());
    }
    let view_raw = field(parts.next(), "view=")?;
    let mut request = parse_view(view_raw)?;
    let mut next = parts.next();
    if let Some(encoded) = next.and_then(|part| part.strip_prefix("collapsed=")) {
        parse_collapsed(encoded, &mut request.collapsed_uids)?;
        next = parts.next();
    }
    let calendar = parse_calendar(field(next, "calendar=")?)?;
    let mut tasks = Vec::new();
    let mut dependencies = Vec::new();
    let mut seen_dependency = false;
    for part in parts {
        if let Some(value) = part.strip_prefix("task=") {
            if seen_dependency {
                return Err(malformed());
            }
            if tasks.len() >= MAX_GANTT_RENDER_TASKS {
                return Err(CodecError::TooLarge);
            }
            tasks.push(parse_task(value)?);
        } else if let Some(value) = part.strip_prefix("dep=") {
            seen_dependency = true;
            if dependencies.len() >= MAX_GANTT_RENDER_DEPENDENCIES {
                return Err(CodecError::TooLarge);
            }
            dependencies.push(parse_dependency(value)?);
        } else {
            return Err(malformed());
        }
    }
    Ok((ScheduleResult { tasks, dependencies, calendar }, request))
}

fn zoom_code(zoom: GanttZoom) -> &'static str {
    match zoom {
        GanttZoom::Day => "day",
        GanttZoom::Week => "week",
        GanttZoom::Month => "month",
        GanttZoom::Quarter => "quarter",
    }
}

fn milli(value: f64) -> i64 {
    (value * 1000.0).round() as i64
}

fn flag(value: bool) -> u8 {
    if value {
        b'1'
    } else {
        b'0'
    }
}

fn encode_bar(bar: &crate::gantt::GanttBar) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}:{}:{}",
        bar.start_day,
        bar.end_day,
        milli(bar.x_css_px),
        milli(bar.width_css_px),
        flag(bar.critical) as char,
        bar.fill.r,
        bar.fill.g,
        bar.fill.b,
        bar.fill.a
    )
}

fn encode_milestone(marker: &crate::gantt::MilestoneMarker) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}:{}:{}",
        marker.day,
        milli(marker.x_css_px),
        milli(marker.size_css_px),
        flag(marker.visible) as char,
        flag(marker.critical) as char,
        marker.fill.r,
        marker.fill.g,
        marker.fill.b,
        marker.fill.a
    )
}

fn encode_geometry(geometry: &GanttGeometry) -> Result<Vec<u8>, CodecError> {
    let mut out = format!(
        "GBGR1|status=ok|zoom={}|px_per_day_milli={}|effective_start_day={}|effective_end_day={}|rendered_days={}|rendered_rows={}",
        zoom_code(geometry.zoom),
        milli(geometry.px_per_day),
        geometry.effective_start_day,
        geometry.effective_end_day,
        geometry.rendered_days,
        geometry.rendered_rows
    );
    for row in &geometry.rows {
        let bar = row.bar.as_ref().map(encode_bar).unwrap_or_else(|| "none".to_string());
        let baseline = row
            .baseline_bar
            .as_ref()
            .map(encode_bar)
            .unwrap_or_else(|| "none".to_string());
        let milestone = row
            .milestone
            .as_ref()
            .map(encode_milestone)
            .unwrap_or_else(|| "none".to_string());
        out.push_str(&format!(
            "|row={};{};{};{};{};{};{};{};{}",
            row.uid,
            hex_encode(row.name.as_bytes()),
            row.depth,
            milli(row.top_css_px),
            milli(row.height_css_px),
            bar,
            baseline,
            milestone,
            hex_encode(row.accessible_label.as_bytes())
        ));
        if out.len() > MAX_GANTT_RENDER_OUTPUT_BYTES {
            return Err(CodecError::TooLarge);
        }
    }
    for band in &geometry.working_bands {
        out.push_str(&format!(
            "|band={}:{}:{}:{}:{}:{}",
            band.start_day,
            band.end_day,
            flag(band.working) as char,
            flag(band.holiday) as char,
            milli(band.x_css_px),
            milli(band.width_css_px)
        ));
        if out.len() > MAX_GANTT_RENDER_OUTPUT_BYTES {
            return Err(CodecError::TooLarge);
        }
    }
    for endpoint in &geometry.dependency_endpoints {
        out.push_str(&format!(
            "|dep={}:{}:{}:{}:{}:{}:{}:{}",
            endpoint.predecessor_uid,
            endpoint.successor_uid,
            endpoint.code,
            milli(endpoint.from_x_css_px),
            milli(endpoint.from_y_css_px),
            milli(endpoint.to_x_css_px),
            milli(endpoint.to_y_css_px),
            endpoint.lag_days
        ));
        if out.len() > MAX_GANTT_RENDER_OUTPUT_BYTES {
            return Err(CodecError::TooLarge);
        }
    }
    out.push('\n');
    if out.len() > MAX_GANTT_RENDER_OUTPUT_BYTES {
        return Err(CodecError::TooLarge);
    }
    Ok(out.into_bytes())
}

fn map_gantt_error(error: GanttError) -> CodecError {
    match error {
        GanttError::InvalidRequest(_) => CodecError::InvalidRequest,
        GanttError::NonFinite(_) => CodecError::NonFinite,
        GanttError::DuplicateUid(_) => CodecError::DuplicateUid,
        GanttError::UnknownDependency(_) => CodecError::UnknownDependency,
        GanttError::NonWorkingProposal => CodecError::InvalidRequest,
    }
}

fn encode_error(error: CodecError) -> Vec<u8> {
    format!("GBGR1|status=error|code={}\n", error.code()).into_bytes()
}

/// Runs one bounded `GBGR1` render request and returns the normalized geometry.
pub fn run_render_request(input: &[u8]) -> Vec<u8> {
    let result = decode_render_request(input).and_then(|(schedule, request)| {
        let geometry = render_gantt(&schedule, &request).map_err(map_gantt_error)?;
        encode_geometry(&geometry)
    });
    match result {
        Ok(bytes) => bytes,
        Err(error) => encode_error(error),
    }
}
