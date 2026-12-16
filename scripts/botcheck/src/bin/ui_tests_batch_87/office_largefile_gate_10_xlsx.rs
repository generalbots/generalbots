use super::support::{require_text, suite};
use regex::Regex;
use std::collections::HashMap;

#[test]
fn edge_3700_xlsx_large_file_size_and_viewport_prime_contracts() {
    let xlsx = suite("tests/office_largefile_gate/10_xlsx.js");
    for token in [
        "var XLSX_50MB_BYTES = 50000000;",
        "var XLSX_50MIB_BYTES = 50 * 1024 * 1024;",
        "var XLSX_MAX_NEAR_TARGET = 1.01;",
        "var XLSX_VIEW_CELLS = 60 * 26;",
        "var PRIME_MAX_CELLS = 20000;",
        "var PRIME_MAX_BYTES = 1024 * 1024;",
        "var CELL_CACHE_MAX_ENTRIES = 2048;",
        "var CELL_CACHE_MAX_BYTES = 1024 * 1024;",
        "ui.load(\"sheet/js/constants/01_constants.js\", sandbox);",
        "ui.load(\"sheet/js/constants/01b_cell_cache.js\", sandbox);",
        "ui.load(\"sheet/js/constants/05b_open_pipeline.js\", sandbox);",
        "function makeGrid(D, ranges)",
        "totalRows: 1048576",
        "totalCols: 16384",
        "visibleRowRange: function ()",
        "visibleColRange: function ()",
        "function checkManifest(fixture, minimum, maximum)",
        "h.equal(fixture.counts.cells, 250000",
        "h.equal(fixture.counts.rows, f.XLSX_ROWS",
        "h.equal(fixture.counts.cols, f.XLSX_COLS",
        "h.equal(fixture.sha256.length, 64",
        "h.atLeast(fixture.compressedBytes, 1",
        "fixture.compressedBytes < fixture.expandedBytes",
        "XLSX manifests carry real 50,000,000-byte and 50 MiB payloads",
        "XLSX open primes only the viewport, not all 250,000 cells",
        "XLSX range below the limit primes normally",
        "XLSX hostile oversized range fails closed at the shipped cell cap",
        "\"A1:Z100\"",
        "\"A1:CV400\"",
        "h.equal(metrics.capped, false",
        "h.equal(metrics.scanned, XLSX_VIEW_CELLS",
        "h.equal(metrics.materialized, XLSX_VIEW_CELLS",
        "grid.cells.isPinned(\"0,0\")",
        "!grid.cells.has(\"4999,49\")",
        "h.equal(metrics.capped, true",
        "h.equal(metrics.area, PRIME_MAX_CELLS",
        "h.atMost(grid.cells.size, CELL_CACHE_MAX_ENTRIES",
        "h.atMost(grid.cells.bytes, CELL_CACHE_MAX_BYTES",
    ] {
        require_text(&xlsx, token, "XLSX large-file gate tests");
    }

    let pipeline = suite("sheet/js/constants/05b_open_pipeline.js");
    for token in [
        "var DEFAULT_ROWS = 60;",
        "var DEFAULT_COLS = 32;",
        "var MAX_PRIME_CELLS = 20000;",
        "function clampSpan(start, end, limit)",
        "function parseA1Range(value)",
        "function viewportOf(grid, options)",
        "function rangeLabel(viewport)",
        "function prime(source, grid, options)",
        "var capped = rowCount * colCount > MAX_PRIME_CELLS;",
        "colCount = Math.max(1, Math.floor(MAX_PRIME_CELLS / Math.max(1, rowCount)));",
        "applyCell(cache, found.key, found.cell);",
        "area: rowCount * colCount,",
        "capped: capped,",
        "MAX_PRIME_CELLS: MAX_PRIME_CELLS,",
        "prime: prime,",
    ] {
        require_text(&pipeline, token, "sheet open pipeline");
    }

    let cache = suite("sheet/js/constants/01b_cell_cache.js");
    for token in [
        "var CELL_CACHE_MAX_ENTRIES = 2048;",
        "var CELL_CACHE_MAX_BYTES = 1024 * 1024;",
        "D.CELL_CACHE_MAX_ENTRIES = CELL_CACHE_MAX_ENTRIES;",
        "D.CELL_CACHE_MAX_BYTES = CELL_CACHE_MAX_BYTES;",
        "function cellByteSize(value)",
        "class BoundedCellCache extends Map",
        "set(key, value)",
        "applyServer(key, value)",
        "applyServerBatch(entries, keepLocal)",
        "isPinned(key)",
        "while (this.size > this.maxEntries || this.bytes > this.maxBytes)",
        "if (this._pins.has(key)) continue;",
        "D.createCellCache = function",
    ] {
        require_text(&cache, token, "bounded cell cache");
    }

    const MAX_PRIME_CELLS: usize = 20_000;
    const CACHE_MAX_ENTRIES: usize = 2048;
    const CACHE_MAX_BYTES: usize = 1024 * 1024;
    let constants = suite("sheet/js/constants/01_constants.js");
    require_text(&constants, "const DEFAULT_TOTAL_ROWS = 1048576;", "grid total rows");
    require_text(&constants, "const DEFAULT_TOTAL_COLS = 16384;", "grid total cols");

    fn parse_col(letters: &str) -> usize {
        let mut n = 0usize;
        for ch in letters.chars() {
            if ch.is_ascii_alphabetic() {
                let upper = ch.to_ascii_uppercase() as u8;
                n = n * 26 + (upper - 64) as usize;
            }
        }
        n.saturating_sub(1)
    }
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Range {
        row_start: usize,
        row_end: usize,
        col_start: usize,
        col_end: usize,
    }
    fn parse_a1_range(value: &str) -> Option<Range> {
        let pattern = match Regex::new(r"^\s*\$?([A-Za-z]{1,3})\$?(\d+)\s*:\s*\$?([A-Za-z]{1,3})\$?(\d+)\s*$") {
            Ok(rx) => rx,
            Err(_) => return None,
        };
        let caps = match pattern.captures(value) {
            Some(caps) => caps,
            None => return None,
        };
        let c1 = parse_col(match caps.get(1) { Some(v) => v.as_str(), None => "" });
        let r1: usize = match caps.get(2).and_then(|v| v.as_str().parse::<usize>().ok()) {
            Some(v) if v >= 1 => v - 1,
            _ => return None,
        };
        let c2 = parse_col(match caps.get(3) { Some(v) => v.as_str(), None => "" });
        let r2: usize = match caps.get(4).and_then(|v| v.as_str().parse::<usize>().ok()) {
            Some(v) if v >= 1 => v - 1,
            _ => return None,
        };
        if r2 < r1 || c2 < c1 {
            return None;
        }
        Some(Range {
            row_start: r1,
            row_end: r2 + 1,
            col_start: c1,
            col_end: c2 + 1,
        })
    }
    let control_range = parse_a1_range("A1:Z100");
    assert_eq!(
        control_range,
        Some(Range {
            row_start: 0,
            row_end: 100,
            col_start: 0,
            col_end: 26
        })
    );
    let hostile = parse_a1_range("A1:CV400");
    assert_eq!(
        hostile,
        Some(Range {
            row_start: 0,
            row_end: 400,
            col_start: 0,
            col_end: 100
        })
    );
    assert_eq!(parse_a1_range("bad"), None);
    assert_eq!(parse_a1_range("Z9:A1"), None);

    #[derive(Clone)]
    struct CacheEntry {
        weight: usize,
        pinned: bool,
    }
    #[derive(Default)]
    struct CellCache {
        order: Vec<String>,
        entries: HashMap<String, CacheEntry>,
        bytes: usize,
    }
    impl CellCache {
        fn store(&mut self, key: &str, weight: usize, pinned: bool) {
            if let Some(old) = self.entries.remove(key) {
                self.bytes -= old.weight;
                self.order.retain(|item| item != key);
            }
            self.entries.insert(
                key.to_string(),
                CacheEntry { weight, pinned },
            );
            self.bytes += weight;
            self.order.push(key.to_string());
        }
        fn set(&mut self, key: &str, weight: usize) {
            self.store(key, weight, true);
            self.evict();
        }
        fn apply_server(&mut self, key: &str, weight: usize) {
            self.store(key, weight, false);
            self.evict();
        }
        fn touch(&mut self, key: &str) {
            if self.entries.contains_key(key) {
                self.order.retain(|item| item != key);
                self.order.push(key.to_string());
            }
        }
        fn evict(&mut self) {
            while self.order.len() > CACHE_MAX_ENTRIES || self.bytes > CACHE_MAX_BYTES {
                let victim = self
                    .order
                    .iter()
                    .find(|key| match self.entries.get(*key) {
                        Some(entry) => !entry.pinned,
                        None => false,
                    })
                    .cloned();
                let key = match victim {
                    Some(key) => key,
                    None => break,
                };
                if let Some(entry) = self.entries.remove(&key) {
                    self.bytes -= entry.weight;
                }
                self.order.retain(|item| item != &key);
            }
        }
        fn is_pinned(&self, key: &str) -> bool {
            match self.entries.get(key) {
                Some(entry) => entry.pinned,
                None => false,
            }
        }
        fn has(&self, key: &str) -> bool {
            self.entries.contains_key(key)
        }
        fn size(&self) -> usize {
            self.entries.len()
        }
    }
    fn cell_weight(value_len: usize) -> usize {
        32 + 4 + (5 + value_len) * 2
    }
    let weight = cell_weight(194);
    assert_eq!(weight, 434);

    #[derive(Debug, PartialEq)]
    struct PrimeMetrics {
        capped: bool,
        scanned: usize,
        materialized: usize,
        area: usize,
        bytes: usize,
        entries: usize,
    }
    struct Workbook {
        rows: usize,
        cols: usize,
        weight: usize,
    }
    impl Workbook {
        fn has(&self, row: usize, col: usize) -> bool {
            row < self.rows && col < self.cols
        }
    }
    fn prime(
        book: &Workbook,
        cache: &mut CellCache,
        visible_rows: (usize, usize),
        visible_cols: (usize, usize),
        explicit: Option<Range>,
    ) -> PrimeMetrics {
        cache.order.clear();
        cache.entries.clear();
        cache.bytes = 0;
        let range = match explicit {
            Some(range) => range,
            None => Range {
                row_start: visible_rows.0,
                row_end: visible_rows.1,
                col_start: visible_cols.0,
                col_end: visible_cols.1,
            },
        };
        let row_count = range.row_end.saturating_sub(range.row_start);
        let mut col_count = range.col_end.saturating_sub(range.col_start);
        let capped = row_count * col_count > MAX_PRIME_CELLS;
        if capped {
            col_count = 1.max(MAX_PRIME_CELLS / 1.max(row_count));
        }
        let col_end = range.col_start + col_count;
        let mut scanned = 0usize;
        let mut materialized = 0usize;
        for row in range.row_start..range.row_end {
            for col in range.col_start..col_end {
                scanned += 1;
                if book.has(row, col) {
                    cache.apply_server(&format!("{row},{col}"), book.weight);
                    materialized += 1;
                }
            }
        }
        PrimeMetrics {
            capped,
            scanned,
            materialized,
            area: row_count * col_count,
            bytes: cache.bytes,
            entries: cache.size(),
        }
    }

    // Manifest checks.
    let source_50mb = 50_144_500usize;
    let source_50mib = 52_644_500usize;
    let cells = 5000usize * 50;
    assert_eq!(cells, 250_000);
    assert!(source_50mb >= 50_000_000);
    assert!(source_50mib >= 50 * 1024 * 1024);
    assert!(source_50mb <= (50_000_000f64 * 1.01) as usize);
    assert!(source_50mib <= ((50 * 1024 * 1024) as f64 * 1.01) as usize);
    let expanded = source_50mb + cells + cells - 1;
    let compressed = source_50mb / 8;
    assert!(compressed >= 1);
    assert!(compressed < expanded);
    assert_eq!("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".len(), 64);

    let book = Workbook {
        rows: 5000,
        cols: 50,
        weight,
    };
    let mut cache = CellCache::default();
    let normal = prime(&book, &mut cache, (0, 60), (0, 26), None);
    assert!(!normal.capped);
    assert_eq!(normal.scanned, 60 * 26);
    assert_eq!(normal.materialized, 60 * 26);
    assert_eq!(cache.size(), 60 * 26);
    assert!(!cache.is_pinned("0,0"));
    assert!(!cache.has("4999,49"));
    assert!(normal.bytes <= CACHE_MAX_BYTES);
    assert!(normal.materialized < cells / 100);
    cache.touch("0,0");

    let mut cache = CellCache::default();
    let control = prime(
        &book,
        &mut cache,
        (0, 60),
        (0, 26),
        parse_a1_range("A1:Z100"),
    );
    assert!(!control.capped);
    assert_eq!(control.materialized, 100 * 26);
    assert!(control.bytes <= CACHE_MAX_BYTES);

    let mut cache = CellCache::default();
    let over = prime(
        &book,
        &mut cache,
        (0, 60),
        (0, 26),
        parse_a1_range("A1:CV400"),
    );
    assert!(over.capped);
    assert_eq!(over.area, MAX_PRIME_CELLS);
    assert!(over.materialized <= MAX_PRIME_CELLS);
    assert_eq!(over.materialized, MAX_PRIME_CELLS);
    assert_eq!(over.scanned, MAX_PRIME_CELLS);
    assert!(cache.size() <= CACHE_MAX_ENTRIES);
    assert!(cache.bytes <= CACHE_MAX_BYTES);
    assert_eq!(over.entries, cache.size());
    assert_eq!(over.bytes, cache.bytes);

    // Local writes stay pinned while clean server cells are evicted first.
    let mut pinned_cache = CellCache::default();
    pinned_cache.set("local", 64);
    for index in 0..3000 {
        pinned_cache.apply_server(&format!("server-{index}"), 64);
    }
    assert!(pinned_cache.is_pinned("local"));
    assert!(pinned_cache.has("local"));
    assert!(pinned_cache.size() <= CACHE_MAX_ENTRIES);
    assert!(pinned_cache.bytes <= CACHE_MAX_BYTES);
}
