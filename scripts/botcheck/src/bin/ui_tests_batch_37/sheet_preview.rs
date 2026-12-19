use serde_json::Value;
use std::collections::HashMap;

use super::cell_cache::CellCache;
use super::sheet_geometry::{self, PrimeMetrics, SheetBook, Worksheet};

pub const PREVIEW_VIEW_ROWS: i64 = 60;
pub const PREVIEW_VIEW_COLS: i64 = 26;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetRef {
    pub id: String,
    pub name: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Evidence {
    pub id: String,
    pub worksheet_index: usize,
    pub range: String,
    pub cells: usize,
    pub bytes: usize,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct PreviewInstance {
    pub window_id: String,
    pub sheet_id: String,
    pub loaded_sheet: Option<SheetRef>,
    pub worksheet_index: usize,
    pub first_paint: Option<Evidence>,
    pub open_pending: bool,
    pub open_seq: usize,
    pub open_target: String,
    pub last_loaded_sheet: Option<SheetRef>,
}

impl PreviewInstance {
    pub fn new(window_id: &str, sheet_id: &str) -> Self {
        Self {
            window_id: window_id.to_string(),
            sheet_id: sheet_id.to_string(),
            loaded_sheet: None,
            worksheet_index: 0,
            first_paint: None,
            open_pending: false,
            open_seq: 0,
            open_target: String::new(),
            last_loaded_sheet: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreviewHost {
    pub html: String,
}

impl PreviewHost {
    pub fn new() -> Self {
        Self {
            html: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreviewGrid {
    pub cells: CellCache,
    pub rows_start: i64,
    pub cols_start: i64,
    pub pool: Vec<String>,
    pub used_count: usize,
    pub request_seq: usize,
    pub last_rendered_range: Option<String>,
    pub skip_first_range: bool,
    pub total_rows: i64,
    pub total_cols: i64,
    pub init_calls: usize,
    pub render_calls: usize,
    pub painted_cells: isize,
    pub painted_bytes: isize,
    pub root_exists: bool,
    pub root_parent_host: bool,
    pub instance: PreviewInstance,
}

impl PreviewGrid {
    pub fn new(instance: PreviewInstance) -> Self {
        Self {
            cells: CellCache::new_default(),
            rows_start: 0,
            cols_start: 0,
            pool: Vec::new(),
            used_count: 0,
            request_seq: 0,
            last_rendered_range: None,
            skip_first_range: false,
            total_rows: sheet_geometry::DEFAULT_TOTAL_ROWS,
            total_cols: sheet_geometry::DEFAULT_TOTAL_COLS,
            init_calls: 0,
            render_calls: 0,
            painted_cells: -1,
            painted_bytes: -1,
            root_exists: false,
            root_parent_host: false,
            instance,
        }
    }

    pub fn visible_rows(&self) -> (i64, i64) {
        (self.rows_start, self.rows_start + PREVIEW_VIEW_ROWS)
    }

    pub fn visible_cols(&self) -> (i64, i64) {
        (self.cols_start, self.cols_start + PREVIEW_VIEW_COLS)
    }

    pub fn prime(&mut self, book: &SheetBook, worksheet_index: usize, reset: bool) -> PrimeMetrics {
        let rows = self.visible_rows();
        let cols = self.visible_cols();
        sheet_geometry::prime(book, &mut self.cells, worksheet_index, rows, cols, reset)
    }

    pub fn init(&mut self, host: &mut PreviewHost) {
        self.init_calls += 1;
        host.html.clear();
        self.root_exists = true;
        self.root_parent_host = true;
    }

    pub fn render(&mut self) {
        self.render_calls += 1;
        self.painted_cells = self.cells.size() as isize;
        self.painted_bytes = self.cells.bytes as isize;
    }

    pub fn is_mounted(&self) -> bool {
        self.root_exists && self.root_parent_host
    }

    pub fn bind_sheet(&mut self, sheet: &SheetRef) {
        self.instance.sheet_id = sheet.id.clone();
        self.instance.loaded_sheet = Some(sheet.clone());
        self.instance.last_loaded_sheet = Some(sheet.clone());
    }

    pub fn clear_binding(&mut self) {
        self.instance.loaded_sheet = None;
        self.instance.last_loaded_sheet = None;
        self.instance.sheet_id.clear();
    }

    pub fn begin_open(&mut self, requested_id: &str) -> usize {
        self.instance.open_seq += 1;
        self.instance.open_pending = true;
        self.instance.open_target = requested_id.to_string();
        self.instance.open_seq
    }

    pub fn end_open(&mut self, token: usize) {
        if self.instance.open_seq != token {
            return;
        }
        self.instance.open_pending = false;
        self.instance.open_target.clear();
    }

    pub fn has_loaded_workbook(&self, sheet_id: &str) -> bool {
        if sheet_id.is_empty() {
            return false;
        }
        match &self.instance.loaded_sheet {
            Some(loaded) => loaded.id == sheet_id,
            None => false,
        }
    }
}

pub fn render_workbook(grid: &mut PreviewGrid, host: &mut PreviewHost, sheet: &SheetBook) -> Option<PrimeMetrics> {
    host.html.clear();
    grid.cells = CellCache::new_default();
    grid.pool.clear();
    grid.used_count = 0;
    grid.request_seq += 1;
    grid.last_rendered_range = None;
    if sheet_geometry::covers_first_viewport(sheet) {
        grid.skip_first_range = true;
    }
    grid.init(host);
    let mut metrics = None;
    if !sheet.worksheets.is_empty() {
        metrics = Some(grid.prime(sheet, 0, true));
        grid.request_seq += 1;
        grid.total_rows = std::cmp::max(grid.total_rows, 50);
        grid.render();
    }
    metrics
}

pub struct ViewportResponse {
    pub body: Option<Value>,
}

pub fn fetch_first_viewport(
    grid: &mut PreviewGrid,
    host: &mut PreviewHost,
    sheet_id: &str,
    worksheet_index: usize,
    owns_open: bool,
    response: ViewportResponse,
) -> Option<Evidence> {
    if sheet_id.trim().is_empty() || sheet_id == "current" || sheet_id == "loading" {
        return None;
    }
    let body = match response.body {
        Some(body) if body.is_object() => body,
        _ => return None,
    };
    let cells_value = match body.get("cells") {
        Some(Value::Object(map)) => map,
        _ => return None,
    };
    if !owns_open {
        return None;
    }
    if grid.has_loaded_workbook(sheet_id) {
        return None;
    }
    if !grid.is_mounted() {
        host.html.clear();
        grid.skip_first_range = true;
        grid.init(host);
    }
    let data: HashMap<String, Value> = cells_value
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let book = SheetBook {
        id: sheet_id.to_string(),
        name: sheet_id.to_string(),
        worksheets: vec![Worksheet {
            name: "Sheet1".to_string(),
            data,
        }],
    };
    let metrics = grid.prime(&book, worksheet_index, true);
    grid.request_seq += 1;
    grid.last_rendered_range = None;
    grid.render();
    let evidence = Evidence {
        id: sheet_id.to_string(),
        worksheet_index,
        range: metrics.range.clone(),
        cells: metrics.materialized,
        bytes: metrics.bytes,
        source: "window".to_string(),
    };
    grid.instance.first_paint = Some(evidence.clone());
    Some(evidence)
}
