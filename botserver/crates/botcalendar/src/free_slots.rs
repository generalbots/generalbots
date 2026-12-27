use super::*;
use botschema::{calendar_events, calendars};

// #3510 — a shared free slot is a window where every selected calendar is
// free. The single-calendar overlap check lives in `conflicts.rs` (used while
// dragging); this module answers "when can we all meet?" by subtracting the
// merged, buffered busy intervals from each day's working window.

/// A year-long scan would load the whole table and is never what the dialog asks for.
pub(crate) const MAX_WINDOW_DAYS: i64 = 31;
pub(crate) const MAX_SLOTS: usize = 50;
const MINUTES_PER_DAY: i64 = 24 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreeSlotRequest {
    /// Calendars that must be free. Empty means "every calendar in scope".
    #[serde(default)]
    pub calendar_ids: Vec<Uuid>,
    pub window_start: DateTime<Utc>,
    pub window_end: DateTime<Utc>,
    #[serde(default = "default_duration")]
    pub duration_minutes: i64,
    #[serde(default)]
    pub buffer_minutes: i64,
    #[serde(default)]
    pub exclude_event_id: Option<Uuid>,
    #[serde(default = "default_day_start")]
    pub day_start_minute: i64,
    #[serde(default = "default_day_end")]
    pub day_end_minute: i64,
    /// Minutes ahead of UTC for the caller (`-getTimezoneOffset()` in JS). The
    /// window is sliced into days in the caller's local time, not UTC.
    #[serde(default)]
    pub timezone_offset_minutes: i64,
    #[serde(default = "default_max_slots")]
    pub max_slots: usize,
    /// Optional resource (room/equipment) id to check together with the
    /// selected calendars. A resource id present in `calendar_ids` is also
    /// recognized so older callers keep working.
    #[serde(default)]
    pub resource_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreeSlotWindow {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub duration_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusyBlock {
    pub event_id: Uuid,
    pub calendar_id: Uuid,
    pub title: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    /// The calendar is flagged `is_shared`, so a clash here is a shared clash.
    pub shared: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreeSlotResponse {
    pub window_start: DateTime<Utc>,
    pub window_end: DateTime<Utc>,
    pub duration_minutes: i64,
    pub searched_calendars: usize,
    pub free_slots: Vec<FreeSlotWindow>,
    pub busy: Vec<BusyBlock>,
    /// `false` when the deployment has no resource tables, so the client can
    /// label room booking unavailable instead of assuming a room is free.
    #[serde(default)]
    pub resource_supported: bool,
}

fn default_duration() -> i64 {
    30
}

fn default_day_start() -> i64 {
    0
}

fn default_day_end() -> i64 {
    MINUTES_PER_DAY
}

fn default_max_slots() -> usize {
    20
}

/// Request with every unbounded field clamped to a value the interval search can
/// finish with. `None` means the window itself is unusable (empty, inverted).
#[derive(Debug, Clone)]
pub(crate) struct FreeSlotQuery {
    pub(crate) window_start: DateTime<Utc>,
    pub(crate) window_end: DateTime<Utc>,
    pub(crate) duration_minutes: i64,
    pub(crate) buffer_minutes: i64,
    pub(crate) day_start_minute: i64,
    pub(crate) day_end_minute: i64,
    pub(crate) max_slots: usize,
}

pub(crate) fn normalize(request: &FreeSlotRequest) -> Option<FreeSlotQuery> {
    if request.window_end <= request.window_start {
        return None;
    }
    let window_start = request.window_start;
    let max_window_end = window_start.checked_add_signed(Duration::days(MAX_WINDOW_DAYS))?;
    let window_end = request.window_end.min(max_window_end);
    let day_start_minute = request.day_start_minute.clamp(0, MINUTES_PER_DAY - 1);
    let day_end_minute = request
        .day_end_minute
        .clamp(day_start_minute + 1, MINUTES_PER_DAY);
    Some(FreeSlotQuery {
        window_start,
        window_end,
        duration_minutes: request.duration_minutes.clamp(1, MINUTES_PER_DAY),
        buffer_minutes: request.buffer_minutes.clamp(0, MINUTES_PER_DAY),
        day_start_minute,
        day_end_minute,
        max_slots: request.max_slots.clamp(1, MAX_SLOTS),
    })
}

fn utc_day_start(at: DateTime<Utc>) -> DateTime<Utc> {
    match at.date_naive().and_hms_opt(0, 0, 0) {
        Some(midnight) => Utc.from_utc_datetime(&midnight),
        None => at,
    }
}

/// All-day rows store the civil day at UTC midnight. In the caller's clock the
/// whole local day is busy, not a 24-hour block shifted by the offset.
fn busy_interval(
    record: &CalendarEventRecord,
    zone_offset: Duration,
) -> (DateTime<Utc>, DateTime<Utc>) {
    let all_day_start = if record.all_day {
        record.start_time.date_naive().and_hms_opt(0, 0, 0)
    } else {
        None
    };
    match all_day_start {
        Some(midnight) => {
            let start = Utc.from_utc_datetime(&midnight);
            (start, start + Duration::days(1))
        }
        None => (
            record.start_time + zone_offset,
            record.end_time + zone_offset,
        ),
    }
}

/// Merges busy intervals after expanding them by the buffer. Touching blocks
/// (`end == next.start`) merge, which keeps a 0-minute gap from being offered.
fn merge_busy(
    busy: &[(DateTime<Utc>, DateTime<Utc>)],
    buffer_minutes: i64,
) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    let buffer = Duration::minutes(buffer_minutes);
    let mut blocks: Vec<(DateTime<Utc>, DateTime<Utc>)> = busy
        .iter()
        .filter(|(start, end)| end > start)
        .map(|(start, end)| (*start - buffer, *end + buffer))
        .collect();
    blocks.sort_by_key(|(start, _)| *start);
    let mut merged: Vec<(DateTime<Utc>, DateTime<Utc>)> = Vec::new();
    for (start, end) in blocks {
        match merged.last_mut() {
            Some(last) if start <= last.1 => {
                if end > last.1 {
                    last.1 = end;
                }
            }
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Free windows at least `duration_minutes` long, inside the daily working
/// window and the requested window. Pure, so the interval rules are unit-tested
/// without a database.
pub(crate) fn compute_free_slots(
    query: &FreeSlotQuery,
    busy: &[(DateTime<Utc>, DateTime<Utc>)],
) -> Vec<FreeSlotWindow> {
    let merged = merge_busy(busy, query.buffer_minutes);
    let duration = Duration::minutes(query.duration_minutes);
    let mut slots: Vec<FreeSlotWindow> = Vec::new();
    let mut day = utc_day_start(query.window_start);

    while day < query.window_end && slots.len() < query.max_slots {
        let work_start = day + Duration::minutes(query.day_start_minute);
        let work_end = day + Duration::minutes(query.day_end_minute);
        let from = work_start.max(query.window_start);
        let to = work_end.min(query.window_end);
        let mut cursor = from;

        if to > from {
            for (start, end) in &merged {
                if *end <= cursor {
                    continue;
                }
                if *start >= to {
                    break;
                }
                if *start > cursor {
                    push_gap(
                        &mut slots,
                        cursor,
                        (*start).min(to),
                        duration,
                        query.max_slots,
                    );
                }
                if *end > cursor {
                    cursor = *end;
                }
                if cursor >= to {
                    break;
                }
            }
            if cursor < to {
                push_gap(&mut slots, cursor, to, duration, query.max_slots);
            }
        }
        day += Duration::days(1);
    }

    slots
}

fn push_gap(
    slots: &mut Vec<FreeSlotWindow>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    duration: Duration,
    max_slots: usize,
) {
    if slots.len() >= max_slots {
        return;
    }
    if end - start < duration {
        return;
    }
    slots.push(FreeSlotWindow {
        start,
        end,
        duration_minutes: (end - start).num_minutes(),
    });
}

pub async fn find_free_slots_api(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<FreeSlotRequest>,
) -> Result<Json<FreeSlotResponse>, StatusCode> {
    let Some(mut query) = normalize(&request) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    // Slicing days in the caller's local time: shift the window by the same
    // offset as every busy interval, then shift the answer back.
    let zone_offset = Duration::minutes(request.timezone_offset_minutes.clamp(-14 * 60, 14 * 60));
    let window_start = query.window_start;
    let window_end = query.window_end;
    query.window_start += zone_offset;
    query.window_end += zone_offset;
    let requested = request.calendar_ids;
    let requested_resource = request.resource_id.filter(|id| !id.is_nil());
    let exclude_event_id = request.exclude_event_id;
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let in_scope = calendars::table
            .filter(calendars::org_id.eq(scope.org_id))
            .filter(calendars::bot_id.eq(scope.bot_id))
            .load::<CalendarRecord>(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        // A calendar id from another tenant never filters into the set: an
        // unknown id is simply ignored, so the request cannot probe for it.
        let selected: Vec<CalendarRecord> = if requested.is_empty() {
            in_scope
        } else {
            in_scope
                .into_iter()
                .filter(|calendar| requested.contains(&calendar.id))
                .collect()
        };
        let calendar_ids: Vec<Uuid> = selected.iter().map(|calendar| calendar.id).collect();

        let (resource_supported, resources) =
            match crate::resources::load_resources(&mut conn, scope.bot_id) {
                Ok(rows) => (true, rows),
                Err(_) => (false, Vec::new()),
            };
        let resource_ids = crate::resources::requested_resource_ids(
            &resources,
            &requested,
            requested_resource,
        );
        let searched_calendars = calendar_ids.len() + resource_ids.len();
        if searched_calendars == 0 {
            return Ok::<_, StatusCode>(FreeSlotResponse {
                window_start,
                window_end,
                duration_minutes: query.duration_minutes,
                searched_calendars: 0,
                free_slots: Vec::new(),
                busy: Vec::new(),
                resource_supported,
            });
        }

        let records = if calendar_ids.is_empty() {
            Vec::new()
        } else {
            let mut events_query = calendar_events::table
                .filter(calendar_events::org_id.eq(scope.org_id))
                .filter(calendar_events::bot_id.eq(scope.bot_id))
                .filter(calendar_events::calendar_id.eq_any(&calendar_ids))
                .filter(calendar_events::start_time.lt(window_end))
                .filter(calendar_events::end_time.gt(window_start))
                .filter(calendar_events::status.ne("cancelled"))
                // Transparent events are shown but do not block a shared slot.
                .filter(calendar_events::busy_status.ne("free"))
                .into_boxed();
            if let Some(event_id) = exclude_event_id {
                events_query = events_query.filter(calendar_events::id.ne(event_id));
            }
            events_query
                .order(calendar_events::start_time.asc())
                .load::<CalendarEventRecord>(&mut conn)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        };

        let mut intervals: Vec<(DateTime<Utc>, DateTime<Utc>)> = records
            .iter()
            .map(|record| busy_interval(record, zone_offset))
            .collect();
        let busy = records
            .iter()
            .map(|record| BusyBlock {
                event_id: record.id,
                calendar_id: record.calendar_id,
                title: record.title.clone(),
                start: record.start_time,
                end: record.end_time,
                shared: selected
                    .iter()
                    .any(|calendar| calendar.id == record.calendar_id && calendar.is_shared),
            })
            .collect::<Vec<_>>();
        let resource_blocks = crate::resources::resource_busy_blocks(
            &mut conn,
            &resource_ids,
            window_start,
            window_end,
        )
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        for block in &resource_blocks {
            intervals.push((block.start + zone_offset, block.end + zone_offset));
        }

        let windows = compute_free_slots(&query, &intervals)
            .into_iter()
            .map(|mut slot| {
                slot.start -= zone_offset;
                slot.end -= zone_offset;
                slot
            })
            .collect();
        let mut all_busy = busy;
        all_busy.extend(resource_blocks);

        Ok(FreeSlotResponse {
            window_start,
            window_end,
            duration_minutes: query.duration_minutes,
            searched_calendars,
            free_slots: windows,
            busy: all_busy,
            resource_supported,
        })
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    result.map(Json)
}

#[cfg(test)]
#[path = "free_slots_tests.rs"]
mod free_slots_tests;
