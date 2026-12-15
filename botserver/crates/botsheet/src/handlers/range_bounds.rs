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
use botsheet_core::types::{CellData, Worksheet};

/// Last used 0-based row and column, as sent by `RangeResponse`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UsedBounds {
    pub total_rows: u32,
    pub total_cols: u32,
}

#[derive(Clone, Copy)]
struct CachedBounds {
    /// Session version (`SheetSession::latest_seq`) the bounds were computed at.
    revision: u64,
    /// Defensive guard for a mutation that did not reserve a revision.
    cells: usize,
    bounds: UsedBounds,
}

/// Live sessions are few; the cap only stops unbounded growth when sessions
/// leave the store through a path that does not evict their cache entry.
const MAX_ENTRIES: usize = 512;

static CACHE: LazyLock<Mutex<HashMap<(usize, usize), CachedBounds>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock_cache() -> MutexGuard<'static, HashMap<(usize, usize), CachedBounds>> {
    match CACHE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Used bounds for one worksheet, cached until the session revision or the
/// cell count changes.
pub fn used_bounds(
    session: &Arc<SheetSession>,
    worksheet_index: usize,
    worksheet: &Worksheet,
) -> UsedBounds {
    cached_used_bounds(
        Arc::as_ptr(session) as usize,
        session.latest_seq(),
        worksheet_index,
        &worksheet.data,
    )
}

fn cached_used_bounds(
    session_id: usize,
    revision: u64,
    worksheet_index: usize,
    data: &HashMap<String, CellData>,
) -> UsedBounds {
    let key = (session_id, worksheet_index);
    let cells = data.len();
    {
        let cache = lock_cache();
        if let Some(entry) = cache.get(&key) {
            if entry.revision == revision && entry.cells == cells {
                return entry.bounds;
            }
        }
    }

    let bounds = scan_used_bounds(data);

    let mut cache = lock_cache();
    if cache.len() >= MAX_ENTRIES && !cache.contains_key(&key) {
        cache.clear();
    }
    cache.insert(key, CachedBounds { revision, cells, bounds });
    bounds
}

/// One pass over the `row,col` keys. Rows and columns are independent maxima,
/// so a cell at `0,100` still reports `total_rows = 0` and
/// `total_cols = 100`, exactly what the two former scans produced.
fn scan_used_bounds(data: &HashMap<String, CellData>) -> UsedBounds {
    let mut bounds = UsedBounds::default();
    for key in data.keys() {
        let mut parts = key.split(',');
        if let Some(row) = parts.next().and_then(|row| row.parse::<u32>().ok()) {
            bounds.total_rows = bounds.total_rows.max(row);
        }
        if let Some(col) = parts.next().and_then(|col| col.parse::<u32>().ok()) {
            bounds.total_cols = bounds.total_cols.max(col);
        }
    }
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn cache_entries_do_not_leak_across_worksheets_or_sessions() {
        let first = worksheet(&["1,1"]);
        let second = worksheet(&["8,3"]);
        assert_eq!(cached_used_bounds(9_003, 0, 0, &first.data).total_rows, 1);
        assert_eq!(cached_used_bounds(9_003, 0, 1, &second.data).total_rows, 8);
        assert_eq!(cached_used_bounds(9_004, 0, 0, &second.data).total_rows, 8);
    }
}
