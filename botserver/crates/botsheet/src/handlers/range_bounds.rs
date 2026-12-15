//! #3703 — revision-keyed used-bounds cache for the viewport rectangle.
//!
//! `handle_get_range` and `handle_worksheet_meta` need the last used row and
//! column of a worksheet. The original code walked `Worksheet::data` twice on
//! every call, once for rows and once for columns, so a scroll paid two full
//! map scans. This module scans the keys once and keeps the result until the
//! session revision, the cell count or the worksheet changes.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use botsheet_core::sessions::SheetSession;
use botsheet_core::types::{CellData, Spreadsheet};
use chrono::{DateTime, Utc};

/// Last used 0-based row and column, as sent by `RangeResponse`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UsedBounds {
    pub total_rows: u32,
    pub total_cols: u32,
}

#[derive(Clone, Copy)]
struct CachedBounds {
    /// A collaborative sequence can be reserved before its workbook patch.
    /// The workbook timestamp is set under the write guard at patch time.
    revision: (u64, DateTime<Utc>),
    /// Defensive guard for a mutation that did not reserve a revision.
    cells: usize,
    bounds: UsedBounds,
}

/// Live sessions are few; the cap only stops unbounded growth when sessions
/// leave the store through a path that does not evict their cache entry.
const MAX_ENTRIES: usize = 512;

type CacheEntry = Arc<Mutex<Option<CachedBounds>>>;
type Cache = HashMap<(u64, usize), CacheEntry>;
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock_cache() -> MutexGuard<'static, Cache> {
    match CACHE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Used bounds for one worksheet, cached until the session revision or the
/// cell count changes.
pub fn used_bounds(
    session: &SheetSession,
    worksheet_index: usize,
    workbook: &Spreadsheet,
) -> UsedBounds {
    cached_used_bounds_with(
        session.cache_id(),
        (session.latest_seq(), workbook.updated_at),
        worksheet_index,
        &workbook.worksheets[worksheet_index].data,
        scan_used_bounds,
    )
}

#[cfg(test)]
fn cached_used_bounds(
    session_id: u64,
    revision: u64,
    worksheet_index: usize,
    data: &HashMap<String, CellData>,
) -> UsedBounds {
    cached_used_bounds_with(session_id, (revision, DateTime::UNIX_EPOCH), worksheet_index, data, scan_used_bounds)
}

/// Cache lookup with an injectable scanner, so tests can count how many times
/// a viewport request actually walks the worksheet.
fn cached_used_bounds_with<F>(
    session_id: u64,
    revision: (u64, DateTime<Utc>),
    worksheet_index: usize,
    data: &HashMap<String, CellData>,
    scan: F,
) -> UsedBounds
where
    F: FnOnce(&HashMap<String, CellData>) -> UsedBounds,
{
    let key = (session_id, worksheet_index);
    let cells = data.len();
    let entry = {
        let mut cache = lock_cache();
        if cache.len() >= MAX_ENTRIES && !cache.contains_key(&key) {
            cache.clear();
        }
        Arc::clone(cache.entry(key).or_default())
    };
    // Share a cold scan among readers of this worksheet without holding the
    // global cache lock during a scan.
    let mut value = entry.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(entry) = *value {
        if entry.revision == revision && entry.cells == cells {
            return entry.bounds;
        }
    }
    let bounds = scan(data);
    *value = Some(CachedBounds { revision, cells, bounds });
    bounds
}

/// One pass over the `row,col` keys. Rows and columns are independent maxima,
/// so a cell at `0,100` still reports `total_rows = 0` and
/// `total_cols = 100`, exactly what the two former scans produced.
fn scan_used_bounds(data: &HashMap<String, CellData>) -> UsedBounds {
    scan_bounds_from(data.keys())
}

/// Single fold over a key stream; split out so a test can hand it a counting
/// iterator and prove every worksheet key is pulled exactly once.
fn scan_bounds_from<'a, I>(keys: I) -> UsedBounds
where
    I: Iterator<Item = &'a String>,
{
    keys.fold(UsedBounds::default(), |mut bounds, key| {
        let mut parts = key.split(',');
        if let Some(row) = parts.next().and_then(|row| row.parse::<u32>().ok()) {
            bounds.total_rows = bounds.total_rows.max(row);
        }
        if let Some(col) = parts.next().and_then(|col| col.parse::<u32>().ok()) {
            bounds.total_cols = bounds.total_cols.max(col);
        }
        bounds
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsheet_core::types::Worksheet;

    fn worksheet(keys: &[&str]) -> Worksheet {
        let mut data = HashMap::new();
        for key in keys {
            data.insert((*key).to_string(), CellData::default());
        }
        Worksheet {
            data,
            ..Default::default()
        }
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

    fn counting_scan(
        scans: &std::cell::Cell<usize>,
    ) -> impl Fn(&HashMap<String, CellData>) -> UsedBounds + '_ {
        move |data| {
            scans.set(scans.get() + 1);
            scan_used_bounds(data)
        }
    }

    #[test]
    fn scan_pulls_each_worksheet_key_exactly_once() {
        let sheet = worksheet(&["0,0", "4,2", "9,1", "2,9"]);
        let visits = std::cell::Cell::new(0);

        let bounds = scan_bounds_from(SpyKeys {
            inner: sheet.data.keys(),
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
            sheet.data.len(),
            "dimension calculation must pull each key once, not once per axis"
        );
    }

    #[test]
    fn scan_reports_rows_and_columns_independently() {
        let sheet = worksheet(&["0,4", "7,2", "3,9"]);
        assert_eq!(
            scan_used_bounds(&sheet.data),
            UsedBounds {
                total_rows: 7,
                total_cols: 9,
            }
        );
    }

    #[test]
    fn scan_ignores_unparseable_keys() {
        let sheet = worksheet(&["x,2", "4,y", "not-a-cell", "4,2"]);
        assert_eq!(
            scan_used_bounds(&sheet.data),
            UsedBounds {
                total_rows: 4,
                total_cols: 2,
            }
        );
    }

    #[test]
    fn scan_keeps_the_legacy_second_segment_semantics() {
        // The old column scan used `split(',').nth(1)`, so `1,2,3` counted
        // column 2 — it was not a parse failure.
        let sheet = worksheet(&["1,2,3"]);
        assert_eq!(
            scan_used_bounds(&sheet.data),
            UsedBounds {
                total_rows: 1,
                total_cols: 2,
            }
        );
    }

    #[test]
    fn empty_data_is_zero() {
        assert_eq!(
            scan_used_bounds(&HashMap::new()),
            UsedBounds::default()
        );
    }

    #[test]
    fn cache_reuses_bounds_until_the_revision_moves() {
        let mut sheet = worksheet(&["9,9"]);
        let first = cached_used_bounds(9_001, 5, 0, &sheet.data);
        assert_eq!(
            first,
            UsedBounds {
                total_rows: 9,
                total_cols: 9,
            }
        );

        // Same revision and same cell count: the cached value wins, even if
        // the keys changed without a revision.
        sheet.data.clear();
        sheet.data.insert("1,1".to_string(), CellData::default());
        assert_eq!(cached_used_bounds(9_001, 5, 0, &sheet.data), first);

        // A real edit reserves a new revision, so the cache re-scans.
        assert_eq!(
            cached_used_bounds(9_001, 6, 0, &sheet.data),
            UsedBounds {
                total_rows: 1,
                total_cols: 1,
            }
        );
    }

    #[test]
    fn cache_invalidates_when_the_cell_count_changes_without_a_revision() {
        let mut sheet = worksheet(&["0,0"]);
        assert_eq!(cached_used_bounds(9_002, 1, 0, &sheet.data).total_cols, 0);
        sheet.data.insert("0,20".to_string(), CellData::default());
        assert_eq!(cached_used_bounds(9_002, 1, 0, &sheet.data).total_cols, 20);
    }

    #[test]
    fn cached_lookup_walks_the_worksheet_once_then_serves_from_cache() {
        let sheet = worksheet(&["3,3", "8,1"]);
        let scans = std::cell::Cell::new(0);

        let first = cached_used_bounds_with(9_005, (1, DateTime::UNIX_EPOCH), 0, &sheet.data, counting_scan(&scans));
        assert_eq!(scans.get(), 1, "a cold viewport pays one dimension scan");

        let second = cached_used_bounds_with(9_005, (1, DateTime::UNIX_EPOCH), 0, &sheet.data, counting_scan(&scans));
        assert_eq!(first, second);
        assert_eq!(scans.get(), 1, "an unchanged revision must not rescan");

        let third = cached_used_bounds_with(9_005, (2, DateTime::UNIX_EPOCH), 0, &sheet.data, counting_scan(&scans));
        assert_eq!(third, second);
        assert_eq!(scans.get(), 2, "a new revision pays exactly one more scan");
    }

    #[test]
    fn same_count_patch_invalidates_preallocated_collaboration_revision() {
        let before = worksheet(&["10,10"]);
        let after = worksheet(&["1,2"]);
        let at = DateTime::UNIX_EPOCH;
        let patched = at + chrono::Duration::seconds(1);
        assert_eq!(
            cached_used_bounds_with(9_007, (1, at), 0, &before.data, scan_used_bounds).total_rows,
            10,
        );
        assert_eq!(
            cached_used_bounds_with(9_007, (1, patched), 0, &after.data, scan_used_bounds).total_rows,
            1,
        );
    }

    #[test]
    fn simultaneous_cold_viewports_share_one_scan() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Barrier;

        let sheet = worksheet(&["1,1", "10,3"]);
        let scans = AtomicUsize::new(0);
        let start = Barrier::new(5);
        std::thread::scope(|scope| {
            for _ in 0..5 {
                scope.spawn(|| {
                    start.wait();
                    let bounds = cached_used_bounds_with(9_006, (1, DateTime::UNIX_EPOCH), 0, &sheet.data, |data| {
                        scans.fetch_add(1, Ordering::Relaxed);
                        scan_used_bounds(data)
                    });
                    assert_eq!(bounds.total_rows, 10);
                });
            }
        });
        assert_eq!(scans.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn cache_entries_do_not_leak_across_worksheets_or_sessions() {
        let first = worksheet(&["1,1"]);
        let second = worksheet(&["8,3"]);
        assert_eq!(cached_used_bounds(9_003, 0, 0, &first.data).total_rows, 1);
        assert_eq!(cached_used_bounds(9_003, 0, 1, &second.data).total_rows, 8);
        assert_eq!(cached_used_bounds(9_004, 0, 0, &second.data).total_rows, 8);
    }
}

#[cfg(test)]
#[path = "issue_3703_range_bounds_tests.rs"]
mod issue_3703_tests;

