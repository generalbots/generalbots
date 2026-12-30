//! Bounded `GBGP1` codec for the shared native/WASM Gantt drag preview.
//!
//! Requests carry only the preview inputs: task uid, optional constraint,
//! proposed inclusive day span and working calendar. No file, network or
//! mutation is available; responses serialize the stable refusal codes from
//! [`PreviewRefusal`] and always keep `applied=false`.

use std::collections::BTreeSet;

use super::{
    preview_drag, DragPreview, GanttTask, PreviewRefusal, TaskConstraint, WorkCalendar,
};
use crate::bridge::{hex_decode, hex_encode};

pub const MAX_GANTT_MESSAGE_BYTES: usize = 16 * 1024;
pub const MAX_GANTT_HOLIDAYS: usize = 64;
pub const MAX_GANTT_REASON_BYTES: usize = 256;
pub const MAX_GANTT_DAY: i64 = 100_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GanttPreviewCodecError {
    TooLarge,
    MalformedEncoding,
}

impl GanttPreviewCodecError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::MalformedEncoding => "malformed_encoding",
        }
    }
}

impl PreviewRefusal {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedConstraint { .. } => "unsupported_constraint",
            Self::InvalidRange { .. } => "invalid_range",
            Self::NonWorkingStart { .. } => "non_working_start",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPreviewRequest {
    pub task: GanttTask,
    pub start_day: i64,
    pub end_day: i64,
    pub calendar: WorkCalendar,
}

fn field<'a>(
    value: Option<&'a str>,
    prefix: &str,
) -> Result<&'a str, GanttPreviewCodecError> {
    value
        .and_then(|line| line.strip_prefix(prefix))
        .ok_or(GanttPreviewCodecError::MalformedEncoding)
}

fn parse_day(value: &str) -> Result<i64, GanttPreviewCodecError> {
    let day = value
        .parse::<i64>()
        .map_err(|_| GanttPreviewCodecError::MalformedEncoding)?;
    if !(-MAX_GANTT_DAY..=MAX_GANTT_DAY).contains(&day) {
        return Err(GanttPreviewCodecError::MalformedEncoding);
    }
    Ok(day)
}

fn constraint_text(constraint: &Option<TaskConstraint>) -> String {
    match constraint {
        None => "none".to_string(),
        Some(TaskConstraint::AsSoonAsPossible) => "as_soon_as_possible".to_string(),
        Some(TaskConstraint::MustStartOn(day)) => format!("must_start_on:{day}"),
        Some(TaskConstraint::Unsupported(reason)) => {
            format!("unsupported:{}", hex_encode(reason.as_bytes()))
        }
    }
}

fn parse_constraint(value: &str) -> Result<Option<TaskConstraint>, GanttPreviewCodecError> {
    if value == "none" {
        return Ok(None);
    }
    if value == "as_soon_as_possible" {
        return Ok(Some(TaskConstraint::AsSoonAsPossible));
    }
    if let Some(day) = value.strip_prefix("must_start_on:") {
        return Ok(Some(TaskConstraint::MustStartOn(parse_day(day)?)));
    }
    if let Some(encoded) = value.strip_prefix("unsupported:") {
        let bytes =
            hex_decode(encoded).map_err(|_| GanttPreviewCodecError::MalformedEncoding)?;
        if bytes.len() > MAX_GANTT_REASON_BYTES {
            return Err(GanttPreviewCodecError::TooLarge);
        }
        let reason =
            String::from_utf8(bytes).map_err(|_| GanttPreviewCodecError::MalformedEncoding)?;
        return Ok(Some(TaskConstraint::Unsupported(reason)));
    }
    Err(GanttPreviewCodecError::MalformedEncoding)
}

/// Encodes one bounded `GBGP1` preview request from a task and calendar.
pub fn encode_preview_request(
    task: &GanttTask,
    start_day: i64,
    end_day: i64,
    calendar: &WorkCalendar,
) -> Vec<u8> {
    let weekdays: String = calendar
        .working_weekdays
        .iter()
        .map(|working| if *working { '1' } else { '0' })
        .collect();
    let holidays = calendar
        .holidays
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "GBGP1|uid={}|start={start_day}|end={end_day}|constraint={}|weekdays={weekdays}|holidays={holidays}\n",
        task.uid,
        constraint_text(&task.constraint)
    )
    .into_bytes()
}

/// Decodes one strictly bounded `GBGP1` request.
pub fn decode_preview_request(input: &[u8]) -> Result<DecodedPreviewRequest, GanttPreviewCodecError> {
    if input.len() > MAX_GANTT_MESSAGE_BYTES {
        return Err(GanttPreviewCodecError::TooLarge);
    }
    let text = std::str::from_utf8(input)
        .map_err(|_| GanttPreviewCodecError::MalformedEncoding)?;
    let text = text.strip_suffix('\n').unwrap_or(text);
    let mut parts = text.split('|');
    if parts.next() != Some("GBGP1") {
        return Err(GanttPreviewCodecError::MalformedEncoding);
    }
    let uid = field(parts.next(), "uid=")?
        .parse::<u32>()
        .map_err(|_| GanttPreviewCodecError::MalformedEncoding)?;
    if uid == 0 {
        return Err(GanttPreviewCodecError::MalformedEncoding);
    }
    let start_day = field(parts.next(), "start=")?
        .parse::<i64>()
        .map_err(|_| GanttPreviewCodecError::MalformedEncoding)?;
    let end_day = field(parts.next(), "end=")?
        .parse::<i64>()
        .map_err(|_| GanttPreviewCodecError::MalformedEncoding)?;
    let constraint = parse_constraint(field(parts.next(), "constraint=")?)?;
    let weekdays_raw = field(parts.next(), "weekdays=")?;
    if weekdays_raw.len() != 7 {
        return Err(GanttPreviewCodecError::MalformedEncoding);
    }
    let mut working_weekdays = [false; 7];
    for (index, ch) in weekdays_raw.chars().enumerate() {
        working_weekdays[index] = match ch {
            '0' => false,
            '1' => true,
            _ => return Err(GanttPreviewCodecError::MalformedEncoding),
        };
    }
    let holidays_raw = field(parts.next(), "holidays=")?;
    if parts.next().is_some() {
        return Err(GanttPreviewCodecError::MalformedEncoding);
    }
    let mut holidays = BTreeSet::new();
    if !holidays_raw.is_empty() {
        let mut count = 0usize;
        for raw in holidays_raw.split(',') {
            count += 1;
            if count > MAX_GANTT_HOLIDAYS {
                return Err(GanttPreviewCodecError::TooLarge);
            }
            holidays.insert(parse_day(raw)?);
        }
    }
    Ok(DecodedPreviewRequest {
        task: GanttTask {
            uid,
            name: String::new(),
            start_day: 0,
            end_day: 0,
            is_milestone: false,
            is_critical: false,
            baseline: None,
            actual_start_day: None,
            actual_end_day: None,
            parent_uid: None,
            depth: 0,
            constraint,
        },
        start_day,
        end_day,
        calendar: WorkCalendar {
            working_weekdays,
            holidays,
        },
    })
}

fn encode_ok(preview: &DragPreview) -> Vec<u8> {
    format!(
        "GBGP1|status=ok|task_uid={}|start_day={}|end_day={}|preview_only={}|requires_explicit_commit={}|applied={}\n",
        preview.task_uid,
        preview.start_day,
        preview.end_day,
        preview.preview_only,
        preview.requires_explicit_commit,
        preview.applied
    )
    .into_bytes()
}

fn encode_refusal(
    refusal: &PreviewRefusal,
    uid: u32,
    start_day: i64,
    end_day: i64,
) -> Vec<u8> {
    let reason = hex_encode(refusal.to_string().as_bytes());
    format!(
        "GBGP1|status=refused|code={}|task_uid={uid}|start_day={start_day}|end_day={end_day}|preview_only=true|requires_explicit_commit=true|applied=false|reason={reason}\n",
        refusal.code()
    )
    .into_bytes()
}

/// Runs one bounded `GBGP1` preview request and returns the encoded response.
pub fn run_preview_request(input: &[u8]) -> Vec<u8> {
    let request = match decode_preview_request(input) {
        Ok(request) => request,
        Err(error) => {
            return format!("GBGP1|status=error|code={}\n", error.code()).into_bytes();
        }
    };
    let in_day_bounds = |day: i64| (-MAX_GANTT_DAY..=MAX_GANTT_DAY).contains(&day);
    if !in_day_bounds(request.start_day) || !in_day_bounds(request.end_day) {
        let refusal = PreviewRefusal::InvalidRange {
            start_day: request.start_day,
            end_day: request.end_day,
        };
        return encode_refusal(&refusal, request.task.uid, request.start_day, request.end_day);
    }
    match preview_drag(
        &request.task,
        request.start_day,
        request.end_day,
        &request.calendar,
    ) {
        Ok(preview) => encode_ok(&preview),
        Err(refusal) => encode_refusal(
            &refusal,
            request.task.uid,
            request.start_day,
            request.end_day,
        ),
    }
}
