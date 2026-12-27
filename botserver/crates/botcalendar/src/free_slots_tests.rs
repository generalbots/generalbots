// #3510 — interval rules for the shared free-slot search. Split from
// `free_slots.rs` so the request/handler file stays inside the size limit.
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
        resource_id: None,
    }
}

#[test]
fn normalize_rejects_an_inverted_window() {
    assert!(normalize(&request(at(10, 0), at(9, 0))).is_none());
}

#[test]
fn normalize_rejects_a_window_whose_bounded_end_overflows() {
    let start = DateTime::<Utc>::MAX_UTC - Duration::days(1);
    let req = request(start, DateTime::<Utc>::MAX_UTC);
    assert!(normalize(&req).is_none());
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
