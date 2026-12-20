use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug)]
pub struct RequestMeta {
    pub grid_seq: usize,
    pub issued_scope: Option<String>,
    pub issued_id: String,
    pub range_key: String,
    pub range: (i64, i64),
    pub cols: (i64, i64),
    pub write_revision: usize,
    pub pending_writes_at_issue: bool,
}

#[derive(Clone, Debug)]
pub struct DeferredRequest {
    pub meta: RequestMeta,
}

pub enum DeferredOutcome {
    Ok(BTreeMap<String, Value>),
    HttpError(u16),
}

pub enum FetchOutcome {
    Response {
        ok: bool,
        status: u16,
        cells: Option<BTreeMap<String, Value>>,
    },
    Rejected(String),
    Deferred,
}

pub struct Fixture {
    pub calls: usize,
    pub fail_next: bool,
    pub status_next: bool,
    pub empty_next: bool,
    pub defer_next: bool,
    pub deferred: Option<DeferredRequest>,
    pub bodies: Vec<Value>,
    pub book: Option<HashMap<String, Value>>,
    pub value_pad: usize,
    pub pending_writes: BTreeMap<String, BTreeSet<usize>>,
    pub dirty_revisions: BTreeMap<String, usize>,
    pub session_scope: String,
}

impl Fixture {
    pub fn new() -> Self {
        Self {
            calls: 0,
            fail_next: false,
            status_next: false,
            empty_next: false,
            defer_next: false,
            deferred: None,
            bodies: Vec::new(),
            book: None,
            value_pad: 0,
            pending_writes: BTreeMap::new(),
            dirty_revisions: BTreeMap::new(),
            session_scope: "session-none".to_string(),
        }
    }

    fn response_cells(
        &mut self,
        start_row: i64,
        start_col: i64,
        end_row: i64,
        end_col: i64,
    ) -> BTreeMap<String, Value> {
        let mut cells = BTreeMap::new();
        if !self.empty_next {
            for row in start_row..=end_row {
                for col in start_col..=end_col {
                    let key = format!("{row},{col}");
                    let base = match &self.book {
                        Some(book) => book
                            .get(&key)
                            .and_then(|cell| cell.get("value"))
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("r{row}c{col}")),
                        None => format!("r{row}c{col}"),
                    };
                    let text = if self.value_pad > 0 {
                        format!("{base}{}", "x".repeat(self.value_pad))
                    } else {
                        base
                    };
                    cells.insert(key, json!({ "value": text }));
                }
            }
        }
        self.empty_next = false;
        cells
    }

    pub fn fetch_range(&mut self, body: Value) -> FetchOutcome {
        self.calls += 1;
        let start_row = body.get("start_row").and_then(Value::as_i64).unwrap_or(0);
        let start_col = body.get("start_col").and_then(Value::as_i64).unwrap_or(0);
        let end_row = body.get("end_row").and_then(Value::as_i64).unwrap_or(0);
        let end_col = body.get("end_col").and_then(Value::as_i64).unwrap_or(0);
        self.bodies.push(body);
        if self.fail_next {
            self.fail_next = false;
            return FetchOutcome::Rejected("network down".to_string());
        }
        if self.status_next {
            self.status_next = false;
            return FetchOutcome::Response {
                ok: false,
                status: 503,
                cells: None,
            };
        }
        if self.defer_next {
            self.defer_next = false;
            return FetchOutcome::Deferred;
        }
        let cells = self.response_cells(start_row, start_col, end_row, end_col);
        FetchOutcome::Response {
            ok: true,
            status: 200,
            cells: Some(cells),
        }
    }

    pub fn last_deferred(&self) -> DeferredRequest {
        match &self.deferred {
            Some(request) => request.clone(),
            None => {
                assert!(false, "expected a deferred range request");
                loop {}
            }
        }
    }
}

pub fn large_workbook(rows: usize, cols: usize) -> (HashMap<String, Value>, usize) {
    let mut book = HashMap::new();
    let mut text_bytes = 0usize;
    for row in 0..rows {
        for col in 0..cols {
            let value = format!("w{row}-{col}");
            text_bytes += value.len();
            book.insert(format!("{row},{col}"), json!({ "value": value }));
        }
    }
    (book, text_bytes)
}
