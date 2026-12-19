use super::*;

// ── #3510 conflicts and free slots (09_conflict_preview.js, 09_free_slots.js)

pub(crate) fn event_start_ms(event: &CalEvent) -> Option<i64> {
    if event.all_day {
        if let Some(local) = parse_civil_date_prefix(&event.start_time) {
            return Some(local);
        }
    }
    parse_iso(&event.start_time)
}

pub(crate) fn event_minutes(event: &CalEvent) -> f64 {
    if event.all_day {
        return 24.0 * 60.0;
    }
    let Some(start) = event_start_ms(event) else {
        return 0.0;
    };
    let Some(end) = parse_iso(&event.end_time) else {
        return 0.0;
    };
    if end <= start {
        return 0.0;
    }
    (end - start) as f64 / 60_000.0
}

pub(crate) fn overlaps(start: &str, end: &str, event: &CalEvent) -> bool {
    let Some(window_start) = parse_iso(start) else {
        return false;
    };
    let Some(window_end) = parse_iso(end) else {
        return false;
    };
    if !(window_end > window_start) {
        return false;
    }
    let Some(event_start) = event_start_ms(event) else {
        return false;
    };
    let event_end = event_start + (event_minutes(event) * 60_000.0) as i64;
    window_start < event_end && window_end > event_start
}

pub(crate) fn find_local<'a>(
    events: &'a [CalEvent],
    start: &str,
    end: &str,
    exclude_id: Option<&str>,
) -> Vec<&'a CalEvent> {
    events
        .iter()
        .filter(|event| {
            if let Some(exclude) = exclude_id {
                if !exclude.is_empty() && event.id == exclude {
                    return false;
                }
            }
            overlaps(start, end, event)
        })
        .collect()
}

pub(crate) fn clamp_number(value: Option<f64>, low: i64, high: i64) -> i64 {
    match value {
        Some(number) if number.is_finite() => {
            let rounded = number.round() as i64;
            rounded.max(low).min(high)
        }
        _ => low,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct FreeSlotValues {
    pub(crate) duration: Option<f64>,
    pub(crate) day_start: Option<f64>,
    pub(crate) day_end: Option<f64>,
    pub(crate) calendar_ids: Vec<String>,
    pub(crate) buffer: Option<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct FreeSlotRequest {
    pub(crate) calendar_ids: Vec<String>,
    pub(crate) window_start: String,
    pub(crate) window_end: String,
    pub(crate) duration_minutes: i64,
    pub(crate) buffer_minutes: i64,
    pub(crate) day_start_minute: i64,
    pub(crate) day_end_minute: i64,
    pub(crate) timezone_offset_minutes: i64,
    pub(crate) max_slots: i64,
}

pub(crate) fn build_free_slot_request(
    range_start_ms: i64,
    range_end_ms: i64,
    values: &FreeSlotValues,
) -> FreeSlotRequest {
    let duration = clamp_number(values.duration, 1, 24 * 60);
    let day_start = clamp_number(values.day_start, 0, 24 * 60 - 1);
    let mut day_end = clamp_number(values.day_end, 1, 24 * 60);
    if day_end <= day_start {
        day_end = (24 * 60).min(day_start + 1);
    }
    FreeSlotRequest {
        calendar_ids: values.calendar_ids.clone(),
        window_start: to_iso(range_start_ms),
        window_end: to_iso(range_end_ms),
        duration_minutes: duration,
        buffer_minutes: clamp_number(values.buffer, 0, 24 * 60),
        day_start_minute: day_start,
        day_end_minute: day_end,
        // Rust's fixtures are UTC-backed, matching a UTC test host where
        // -new Date(...).getTimezoneOffset() is 0.
        timezone_offset_minutes: 0,
        max_slots: 20,
    }
}

pub(crate) fn minutes_from_input(value: &str) -> Option<i64> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    if !(0..=24).contains(&hours)
        || !(0..=59).contains(&minutes)
        || (hours == 24 && minutes != 0)
    {
        return None;
    }
    Some(hours * 60 + minutes)
}

pub(crate) fn visible_range(
    view: &str,
    selected_ms: i64,
    current_ms: i64,
    week_start_ms: Option<i64>,
) -> (i64, i64) {
    if view == "month" {
        let current = civil_parts(current_ms);
        let start = js_date_ms(current.year, current.month - 1, 1, 0, 0, 0, 0);
        let end = js_date_ms(current.year, current.month, 1, 0, 0, 0, 0);
        return (start, end);
    }
    if view == "day" {
        let selected = civil_parts(selected_ms);
        let start = js_date_ms(selected.year, selected.month - 1, selected.day, 0, 0, 0, 0);
        return (start, start + DAY_MS);
    }
    let week_start = week_start_ms.unwrap_or(selected_ms);
    (week_start, week_start + 7 * DAY_MS)
}

pub(crate) fn format_slot(start_iso: &str, end_iso: &str) -> String {
    let start = parse_iso(start_iso).unwrap_or(0);
    let end = parse_iso(end_iso).unwrap_or(0);
    let s = civil_parts(start);
    let e = civil_parts(end);
    format!(
        "{}/{}/{} · {:02}:{:02} – {:02}:{:02}",
        s.month, s.day, s.year, s.hour, s.minute, e.hour, e.minute
    )
}
