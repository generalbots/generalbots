use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::cell_cache::CellCache;
use super::sheet_geometry::{
    visible_col_range, visible_row_range, DEFAULT_TOTAL_COLS, DEFAULT_TOTAL_ROWS,
};
pub use super::sheet_grid_fixture::{
    large_workbook, DeferredOutcome, DeferredRequest, FetchOutcome, Fixture, RequestMeta,
};

#[derive(Clone, Debug)]
pub struct Inst {
    pub window_id: String,
    pub sheet_id: String,
    pub loaded_sheet_id: Option<String>,
    pub worksheet_index: usize,
    pub open_pending: bool,
    pub open_seq: usize,
    pub open_target: String,
}

pub fn bound_sheet_id(inst: &Inst) -> String {
    if let Some(loaded) = &inst.loaded_sheet_id {
        if !loaded.is_empty() {
            return loaded.clone();
        }
    }
    inst.sheet_id.clone()
}

#[derive(Clone, Debug)]
pub struct FailedRange {
    pub key: String,
    pub status: u16,
}

#[derive(Clone, Debug)]
pub struct FailureView {
    pub display: String,
    pub message: String,
    pub button_text: String,
}

pub struct VirtualGrid {
    pub cells: CellCache,
    pub instance: Inst,
    pub viewport_height: i64,
    pub viewport_width: i64,
    pub scroll_top: i64,
    pub scroll_left: i64,
    pub total_rows: i64,
    pub total_cols: i64,
    pub request_seq: usize,
    pub last_rendered_range: Option<String>,
    pub range_in_flight: Option<String>,
    pub last_success_range: Option<String>,
    pub last_success_write_revision: usize,
    pub failed_range: Option<FailedRange>,
    pub pending_range: Option<String>,
    pub failure_view: Option<FailureView>,
    pub cache_scope: Option<String>,
    pub skip_first_range: bool,
}

impl VirtualGrid {
    pub fn new(sheet_id: &str, worksheet_index: usize) -> Self {
        Self {
            cells: CellCache::new_default(),
            instance: Inst {
                window_id: format!("vm-{sheet_id}"),
                sheet_id: sheet_id.to_string(),
                loaded_sheet_id: Some(sheet_id.to_string()),
                worksheet_index,
                open_pending: false,
                open_seq: 0,
                open_target: String::new(),
            },
            viewport_height: 720,
            viewport_width: 1152,
            scroll_top: 0,
            scroll_left: 0,
            total_rows: DEFAULT_TOTAL_ROWS,
            total_cols: DEFAULT_TOTAL_COLS,
            request_seq: 0,
            last_rendered_range: None,
            range_in_flight: None,
            last_success_range: None,
            last_success_write_revision: 0,
            failed_range: None,
            pending_range: None,
            failure_view: None,
            cache_scope: None,
            skip_first_range: false,
        }
    }

    pub fn visible_rows(&self) -> (i64, i64) {
        visible_row_range(self.scroll_top, self.viewport_height, self.total_rows)
    }

    pub fn visible_cols(&self) -> (i64, i64) {
        visible_col_range(self.scroll_left, self.viewport_width, self.total_cols)
    }

    pub fn range_key_of(&self) -> String {
        let rows = self.visible_rows();
        let cols = self.visible_cols();
        format!("{}:{}|{}:{}", rows.0, rows.1, cols.0, cols.1)
    }

    fn current_cache_scope(&self, fixture: &Fixture) -> String {
        format!(
            "{}|{}|{}",
            fixture.session_scope,
            bound_sheet_id(&self.instance),
            self.instance.worksheet_index
        )
    }

    fn show_range_failure(&mut self) {
        match &mut self.failure_view {
            Some(view) => {
                view.display = "flex".to_string();
                view.message = "Could not load this content".to_string();
                view.button_text = "Retry".to_string();
            }
            None => {
                self.failure_view = Some(FailureView {
                    display: "flex".to_string(),
                    message: "Could not load this content".to_string(),
                    button_text: "Retry".to_string(),
                });
            }
        }
    }

    fn hide_range_failure(&mut self) {
        if let Some(view) = &mut self.failure_view {
            view.display = "none".to_string();
        }
    }

    pub fn reset_cell_cache(&mut self) {
        self.request_seq += 1;
        self.cells = CellCache::new_default();
        self.range_in_flight = None;
        self.last_success_range = None;
        self.failed_range = None;
        self.pending_range = None;
        self.last_rendered_range = None;
        self.hide_range_failure();
    }

    pub fn invalidate_cell(&mut self, row: i64, col: i64) {
        self.request_seq += 1;
        let key = format!("{row},{col}");
        self.cells.delete(&key);
        self.range_in_flight = None;
        self.failed_range = None;
        self.pending_range = None;
        self.hide_range_failure();
        self.last_success_range = None;
        self.last_rendered_range = None;
    }

    pub fn retry_failed_range(&mut self, fixture: &mut Fixture) -> bool {
        if self.failed_range.is_none() {
            return false;
        }
        self.failed_range = None;
        self.hide_range_failure();
        self.last_success_range = None;
        self.last_rendered_range = None;
        self.request_range_with_force(fixture, true);
        true
    }

    pub fn request_range(&mut self, fixture: &mut Fixture) {
        self.request_range_with_force(fixture, false);
    }

    fn request_range_with_force(&mut self, fixture: &mut Fixture, force: bool) {
        if self.skip_first_range {
            self.skip_first_range = false;
            return;
        }
        if self.viewport_height == 0 {
            return;
        }
        if self.instance.open_pending {
            return;
        }
        let scope = self.current_cache_scope(fixture);
        if self.cache_scope.as_deref() != Some(scope.as_str()) {
            if self.cache_scope.is_some() {
                self.reset_cell_cache();
            }
            self.cache_scope = Some(scope.clone());
        }
        let issued_scope = self.cache_scope.clone();
        let range = self.visible_rows();
        let cols = self.visible_cols();
        let range_key = format!("{}:{}|{}:{}", range.0, range.1, cols.0, cols.1);
        let issued_id = bound_sheet_id(&self.instance);
        let write_revision = fixture.dirty_revisions.get(&issued_id).copied().unwrap_or(0);
        let pending_writes = fixture.pending_writes.contains_key(&issued_id);
        if self.last_success_range.as_deref() == Some(range_key.as_str())
            && self.last_success_write_revision != write_revision
        {
            self.last_success_range = None;
            self.last_rendered_range = None;
        }
        if !force {
            if self.range_in_flight.as_deref() == Some(range_key.as_str()) {
                return;
            }
            if self.last_success_range.as_deref() == Some(range_key.as_str()) {
                self.last_rendered_range = Some(range_key);
                return;
            }
            if let Some(failed) = &self.failed_range {
                if failed.key == range_key {
                    self.show_range_failure();
                    return;
                }
            }
            if self.last_rendered_range.as_deref() == Some(range_key.as_str()) {
                return;
            }
        }
        self.last_rendered_range = Some(range_key.clone());
        self.range_in_flight = Some(range_key.clone());
        self.request_seq += 1;
        let seq = self.request_seq;
        let body = json!({
            "sheet_id": issued_id,
            "worksheet_index": self.instance.worksheet_index,
            "start_row": range.0,
            "start_col": cols.0,
            "end_row": range.1 - 1,
            "end_col": cols.1 - 1,
        });
        let meta = RequestMeta {
            grid_seq: seq,
            issued_scope,
            issued_id,
            range_key,
            range,
            cols,
            write_revision,
            pending_writes_at_issue: pending_writes,
        };
        match fixture.fetch_range(body) {
            FetchOutcome::Deferred => {
                fixture.deferred = Some(DeferredRequest { meta });
            }
            FetchOutcome::Rejected(_message) => {
                self.apply_failure(fixture, &meta, 0);
            }
            FetchOutcome::Response { ok, status, cells } => {
                if ok {
                    self.apply_success(fixture, meta, cells, false);
                } else {
                    self.apply_failure(fixture, &meta, status);
                }
            }
        }
    }

    fn apply_success(
        &mut self,
        fixture: &Fixture,
        meta: RequestMeta,
        cells: Option<BTreeMap<String, Value>>,
        pending_response: bool,
    ) {
        if meta.grid_seq != self.request_seq {
            return;
        }
        if let Some(issued_scope) = &meta.issued_scope {
            if &self.current_cache_scope(fixture) != issued_scope {
                return;
            }
        }
        if bound_sheet_id(&self.instance) != meta.issued_id {
            return;
        }
        if self.range_in_flight.as_deref() == Some(meta.range_key.as_str()) {
            self.range_in_flight = None;
        }
        if pending_response {
            self.last_success_range = None;
            self.last_rendered_range = None;
            self.pending_range = Some(meta.range_key.clone());
        } else {
            self.last_success_range = Some(meta.range_key.clone());
            self.last_success_write_revision = meta.write_revision;
            self.pending_range = None;
        }
        self.failed_range = None;
        if !pending_response {
            self.hide_range_failure();
        }
        if let Some(cells) = cells {
            let keep_local = meta.pending_writes_at_issue
                || fixture.pending_writes.contains_key(&meta.issued_id)
                || fixture.dirty_revisions.get(&meta.issued_id).copied().unwrap_or(0)
                    != meta.write_revision;
            self.cells.apply_server_batch(&cells, keep_local);
        }
    }

    fn apply_failure(&mut self, fixture: &Fixture, meta: &RequestMeta, status: u16) {
        if meta.grid_seq != self.request_seq {
            return;
        }
        if let Some(issued_scope) = &meta.issued_scope {
            if &self.current_cache_scope(fixture) != issued_scope {
                return;
            }
        }
        if bound_sheet_id(&self.instance) != meta.issued_id {
            return;
        }
        if self.range_in_flight.as_deref() == Some(meta.range_key.as_str()) {
            self.range_in_flight = None;
        }
        if self.last_rendered_range.as_deref() == Some(meta.range_key.as_str()) {
            self.last_rendered_range = None;
        }
        if self.last_success_range.as_deref() == Some(meta.range_key.as_str()) {
            self.last_success_range = None;
        }
        self.failed_range = Some(FailedRange {
            key: meta.range_key.clone(),
            status,
        });
        self.show_range_failure();
    }

    pub fn resolve_deferred(
        &mut self,
        fixture: &Fixture,
        request: &DeferredRequest,
        outcome: DeferredOutcome,
    ) {
        match outcome {
            DeferredOutcome::Ok(cells) => {
                self.apply_success(fixture, request.meta.clone(), Some(cells), false);
            }
            DeferredOutcome::HttpError(status) => {
                self.apply_failure(fixture, &request.meta, status);
            }
        }
    }
}
