//! #3703 offline regression — viewport cap, revision-keyed bounds cache and
//! session/worksheet isolation.
//!
//! The assertions are pure: no server, no Drive and no workbook file. They pin
//! the three behaviours the issue asks for:
//! 1. an oversized (or inverted, or out-of-grid) rectangle is refused before
//!    the worksheet loop starts;
//! 2. an edit that replaced the worksheet data invalidates the cached rectangle
//!    and the next lookup rescans exactly once, then hits again;
//! 3. a cache hit pulls **no** worksheet key, so repeated lookups in an
//!    unchanged worksheet never walk unrelated keys.

use super::*;
use crate::handlers::window::{WindowRange, MAX_WINDOW_COLS, MAX_WINDOW_ROWS};

fn data_with(keys: &[&str]) -> HashMap<String, CellData> {
    let mut data = HashMap::new();
    for key in keys {
        data.insert((*key).to_string(), CellData::default());
    }
    data
}

/// Iterator spy: counts how many keys the scan actually pulls.
struct SpyKeys<'a> {
    inner: std::collections::hash_map::Keys<'a, String, CellData>,
    visits: &'a std::cell::Cell<usize>,
}

impl<'a> Iterator for SpyKeys<'a> {
    type Item = &'a String;

    fn next(&mut self) -> Option<Self::Item> {
        match self.inner.next() {
            Some(key) => {
                self.visits.set(self.visits.get() + 1);
                Some(key)
            }
            None => None,
        }
    }
}

/// Scanner that counts invocations and worksheet keys pulled.
fn spy_scan<'a>(
    scans: &'a std::cell::Cell<usize>,
    visits: &'a std::cell::Cell<usize>,
) -> impl Fn(&HashMap<String, CellData>) -> UsedBounds + 'a {
    move |data| {
        scans.set(scans.get() + 1);
        scan_bounds_from(SpyKeys {
            inner: data.keys(),
            visits,
        })
    }
}

#[test]
fn issue_3703_viewport_cap_refuses_oversized_rectangles() {
    // The 36 x 13 viewport the issue times stays accepted.
    assert!(WindowRange::bounded(0, 0, 35, 12).is_some());
    // Exactly the per-axis caps stay accepted.
    assert!(
        WindowRange::bounded(0, 0, MAX_WINDOW_ROWS - 1, MAX_WINDOW_COLS - 1).is_some(),
        "a rectangle at the cap must be served"
    );

    assert!(
        WindowRange::bounded(0, 0, 90_000, 12).is_none(),
        "a tall rectangle must be refused"
    );
    assert!(
        WindowRange::bounded(0, 0, 35, 5_000).is_none(),
        "a wide rectangle must be refused"
    );
    assert!(
        WindowRange::bounded(0, 0, MAX_WINDOW_ROWS, 12).is_none(),
        "one row past the cap must be refused"
    );
    assert!(
        WindowRange::bounded(0, 0, 35, MAX_WINDOW_COLS).is_none(),
        "one column past the cap must be refused"
    );
}

#[test]
fn issue_3703_viewport_cap_refuses_inverted_and_out_of_grid_ranges() {
    assert!(
        WindowRange::bounded(9, 0, 2, 12).is_none(),
        "end before start must be refused"
    );
    assert!(
        WindowRange::bounded(0, 9, 12, 2).is_none(),
        "end before start must be refused on the column axis too"
    );
    // The indexed Excel grid ends at row 1_048_576 and column 16_384 (XFD).
    assert!(
        WindowRange::bounded(0, 0, 1_048_576, 0).is_none(),
        "past the indexed row grid must be refused"
    );
    assert!(
        WindowRange::bounded(0, 0, 0, 16_384).is_none(),
        "past the indexed column grid must be refused"
    );
}

#[test]
fn issue_3703_cache_hit_pulls_no_worksheet_keys() {
    let data = data_with(&["0,0", "4,2", "9,1", "2,9"]);
    let at = DateTime::UNIX_EPOCH;
    let scans = std::cell::Cell::new(0);
    let visits = std::cell::Cell::new(0);

    let first =
        cached_used_bounds_with(9_401, (3, at), 0, &data, spy_scan(&scans, &visits));
    assert_eq!(
        first,
        UsedBounds {
            total_rows: 9,
            total_cols: 9,
        }
    );
    assert_eq!(scans.get(), 1, "a cold viewport pays one dimension scan");
    assert_eq!(visits.get(), data.len(), "one pass over every key");

    let second =
        cached_used_bounds_with(9_401, (3, at), 0, &data, spy_scan(&scans, &visits));
    assert_eq!(first, second);
    assert_eq!(scans.get(), 1, "an unchanged revision must not rescan");
    assert_eq!(
        visits.get(),
        data.len(),
        "a cache hit must not pull a single worksheet key"
    );
}

#[test]
fn issue_3703_edit_invalidation_forces_one_rescan_then_hits() {
    let mut data = data_with(&["0,0", "9,9"]);
    let at = DateTime::UNIX_EPOCH;
    let patched_at = at + chrono::Duration::seconds(1);
    let scans = std::cell::Cell::new(0);
    let visits = std::cell::Cell::new(0);

    let warm = cached_used_bounds_with(9_402, (1, at), 0, &data, spy_scan(&scans, &visits));
    assert_eq!(warm.total_rows, 9);
    assert_eq!(scans.get(), 1);

    // A paste/undo/replay reserved its sequence *before* the workbook write and
    // then changed the rectangle with the same cell count: the workbook
    // timestamp under the write guard is what must invalidate the cache.
    data.clear();
    data.insert("0,0".to_string(), CellData::default());
    let after_edit =
        cached_used_bounds_with(9_402, (1, patched_at), 0, &data, spy_scan(&scans, &visits));
    assert_eq!(
        after_edit,
        UsedBounds {
            total_rows: 0,
            total_cols: 0,
        }
    );
    assert_eq!(scans.get(), 2, "the patched revision rescans exactly once");

    let repeated =
        cached_used_bounds_with(9_402, (1, patched_at), 0, &data, spy_scan(&scans, &visits));
    assert_eq!(after_edit, repeated);
    assert_eq!(scans.get(), 2, "the refreshed entry is served from cache");

    // A later edit reserves a new sequence, which must also miss.
    data.insert("5,5".to_string(), CellData::default());
    let later = cached_used_bounds_with(
        9_402,
        (2, patched_at),
        0,
        &data,
        spy_scan(&scans, &visits),
    );
    assert_eq!(later.total_rows, 5);
    assert_eq!(scans.get(), 3, "a new sequence pays one more scan");
}

#[test]
fn issue_3703_cache_entries_do_not_leak_across_worksheets_or_sessions() {
    let first = data_with(&["1,1"]);
    let second = data_with(&["8,3"]);
    let at = DateTime::UNIX_EPOCH;
    let scans = std::cell::Cell::new(0);
    let visits = std::cell::Cell::new(0);

    cached_used_bounds_with(9_403, (1, at), 0, &first, spy_scan(&scans, &visits));
    cached_used_bounds_with(9_403, (1, at), 1, &second, spy_scan(&scans, &visits));
    cached_used_bounds_with(9_404, (1, at), 0, &second, spy_scan(&scans, &visits));
    assert_eq!(scans.get(), 3, "every distinct key pays its own cold scan");

    // Each key is now warm; touching one never serves another's value.
    cached_used_bounds_with(9_403, (1, at), 0, &first, spy_scan(&scans, &visits));
    cached_used_bounds_with(9_403, (1, at), 1, &second, spy_scan(&scans, &visits));
    cached_used_bounds_with(9_404, (1, at), 0, &second, spy_scan(&scans, &visits));
    assert_eq!(scans.get(), 3, "unrelated keys keep their entries");
}

#[test]
fn issue_3703_scan_pulls_each_worksheet_key_exactly_once() {
    let data = data_with(&["0,0", "4,2", "9,1", "2,9"]);
    let visits = std::cell::Cell::new(0);
    let bounds = scan_bounds_from(SpyKeys {
        inner: data.keys(),
        visits: &visits,
    });
    assert_eq!(
        bounds,
        UsedBounds {
            total_rows: 9,
            total_cols: 9,
        }
    );
    assert_eq!(
        visits.get(),
        data.len(),
        "dimension calculation must pull each key once, not once per axis"
    );
}

#[test]
fn issue_3703_scan_reports_rows_and_columns_independently() {
    let data = data_with(&["0,4", "7,2", "3,9"]);
    assert_eq!(
        scan_used_bounds(&data),
        UsedBounds {
            total_rows: 7,
            total_cols: 9,
        }
    );
}

#[test]
fn issue_3703_scan_ignores_unparseable_keys() {
    let data = data_with(&["x,2", "4,y", "not-a-cell", "4,2"]);
    assert_eq!(
        scan_used_bounds(&data),
        UsedBounds {
            total_rows: 4,
            total_cols: 2,
        }
    );
}

#[test]
fn issue_3703_scan_keeps_the_legacy_second_segment_semantics() {
    // The old column scan used `split(',').nth(1)`, so `1,2,3` counted
    // column 2 — it was not a parse failure.
    let data = data_with(&["1,2,3"]);
    assert_eq!(
        scan_used_bounds(&data),
        UsedBounds {
            total_rows: 1,
            total_cols: 2,
        }
    );
}

#[test]
fn issue_3703_empty_data_is_zero() {
    assert_eq!(scan_used_bounds(&HashMap::new()), UsedBounds::default());
}
