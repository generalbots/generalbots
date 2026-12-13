use super::*;
use botschema::{calendar_events, calendars};

// #3510 — a shared free slot is a window where every selected calendar is
// free. The overlap check for a single calendar already lives in `conflicts.rs`
// (used while dragging); this module answers the "when can we all meet?"
// question and is the only mounted caller of the interval search.
//
// The window is sliced into UTC days so work hours (`day_start_minute` ..
// `day_end_minute`) do not leak into the next day. Busy intervals are expanded
// by the buffer, merged, and subtracted from each day's working window.

/// Upper bound on the searched window; a year-long scan would load the whole
/// table and is never what the dialog asks for.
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
    let window_end = request
        .window_end
        .min(window_start + Duration::days(MAX_WINDOW_DAYS));
    let day_start_minute = request.day_start_minute.clamp(0, MINUTES_PER_DAY - 1);
    let day_end_minute = request.day_end_minute.clamp(day_start_minute + 1, MINUTES_PER_DAY);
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
                    push_gap(&mut slots, cursor, (*start).min(to), duration, query.max_slots);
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
        if calendar_ids.is_empty() {
            return Ok::<_, StatusCode>(FreeSlotResponse {
                window_start,
                window_end,
                duration_minutes: query.duration_minutes,
                searched_calendars: 0,
                free_slots: Vec::new(),
                busy: Vec::new(),
            });
        }

        let mut events_query = calendar_events::table
            .filter(calendar_events::org_id.eq(scope.org_id))
            .filter(calendar_events::bot_id.eq(scope.bot_id))
            .filter(calendar_events::calendar_id.eq_any(&calendar_ids))
            .filter(calendar_events::start_time.lt(query.window_end))
            .filter(calendar_events::end_time.gt(query.window_start))
            .filter(calendar_events::status.ne("cancelled"))
            // Transparent events are shown but do not block a shared slot.
            .filter(calendar_events::busy_status.ne("free"))
            .into_boxed();
        if let Some(event_id) = exclude_event_id {
            events_query = events_query.filter(calendar_events::id.ne(event_id));
        }
        let records = events_query
            .order(calendar_events::start_time.asc())
            .load::<CalendarEventRecord>(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let intervals: Vec<(DateTime<Utc>, DateTime<Utc>)> = records
            .iter()
            .map(|record| (record.start_time + zone_offset, record.end_time + zone_offset))
            .collect();
        let windows = compute_free_slots(&query, &intervals)
            .into_iter()
            .map(|mut slot| {
                slot.start -= zone_offset;
                slot.end -= zone_offset;
                slot
            })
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
            .collect();

        Ok(FreeSlotResponse {
            window_start,
            window_end,
            duration_minutes: query.duration_minutes,
            searched_calendars: calendar_ids.len(),
            free_slots: windows,
            busy,
        })
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    result.map(Json)
}

#[cfg(test)]
mod free_slot_tests {
    use super::*;

    fn at(hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 14, hour, minute, 0)
            .single()
            .expect("valid test instant")
    }

    fn query(duration: i64) -> FreeSlotQuery {
        FreeSlotQuery {
            window_start: at(0, 0),
            window_end: at(23, 59),
            duration_minutes: duration,
            buffer_minutes: 0,
            day_start_minute: 0,
            day_end_minute: MINUTES_PER_DAY,
            max_slots: MAX_SLOTS,
        }
    }

    fn request(start: DateTime<Utc>, end: DateTime<Utc>) -> FreeSlotRequest {
        FreeSlotRequest {
            calendar_ids: Vec::new(),
            window_start: start,
            window_end: end,
            duration_minutes: 30,
            buffer_minutes: 0,
            exclude_event_id: None,
            day_start_minute: 0,
            day_end_minute: MINUTES_PER_DAY,
            timezone_offset_minutes: 0,
            max_slots: 20,
        }
    }

    #[test]
    fn normalize_rejects_an_inverted_window() {
        assert!(normalize(&request(at(10, 0), at(9, 0))).is_none());
    }

    #[test]
    fn normalize_clamps_duration_and_bounds() {
        let mut req = request(at(9, 0), at(10, 0));
        req.duration_minutes = 0;
        req.buffer_minutes = 99_999;
        req.day_start_minute = 1_500;
        req.day_end_minute = -10;
        req.max_slots = 0;
        let query = normalize(&req).expect("window is usable");
        assert_eq!(query.duration_minutes, 1);
        assert_eq!(query.buffer_minutes, MINUTES_PER_DAY);
        assert_eq!(query.day_start_minute, MINUTES_PER_DAY - 1);
        assert_eq!(query.day_end_minute, MINUTES_PER_DAY);
        assert_eq!(query.max_slots, 1);
    }

    #[test]
    fn empty_day_is_one_free_window() {
        let slots = compute_free_slots(&query(30), &[]);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].start, at(0, 0));
        assert!(slots[0].duration_minutes >= 30);
    }

    #[test]
    fn busy_block_splits_the_day_and_small_gaps_are_dropped() {
        let busy = [(at(9, 0), at(10, 0)), (at(10, 10), at(11, 0))];
        let slots = compute_free_slots(&query(30), &busy);
        // 00:00-09:00, then the 10-minute 10:00-10:10 gap is below the duration.
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[0].end, at(9, 0));
        assert_eq!(slots[1].start, at(11, 0));
    }

    #[test]
    fn buffer_removes_slots_that_only_almost_fit() {
        let mut q = query(60);
        q.buffer_minutes = 15;
        let busy = [(at(10, 0), at(11, 0))];
        let slots = compute_free_slots(&q, &busy);
        assert_eq!(slots[0].end, at(9, 45));
        assert_eq!(slots[1].start, at(11, 15));
    }

    #[test]
    fn work_hours_limit_the_windows() {
        let mut q = query(30);
        q.day_start_minute = 9 * 60;
        q.day_end_minute = 17 * 60;
        let slots = compute_free_slots(&q, &[]);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].start, at(9, 0));
        assert_eq!(slots[0].end, at(17, 0));
    }

    #[test]
    fn max_slots_truncates_the_result() {
        let mut q = query(30);
        q.max_slots = 2;
        let busy = [
            (at(3, 0), at(4, 0)),
            (at(6, 0), at(7, 0)),
            (at(9, 0), at(10, 0)),
        ];
        assert_eq!(compute_free_slots(&q, &busy).len(), 2);
    }

    #[test]
    fn a_gap_shorter_than_the_duration_is_not_a_slot() {
        let busy = [(at(0, 0), at(10, 0)), (at(10, 20), at(23, 59))];
        assert!(compute_free_slots(&query(60), &busy).is_empty());
    }

    #[test]
    fn every_day_of_a_multi_day_window_is_offered() {
        let mut q = query(30);
        q.window_end = at(0, 0) + Duration::days(3);
        let slots = compute_free_slots(&q, &[]);
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[1].start, at(0, 0) + Duration::days(1));
    }
}
