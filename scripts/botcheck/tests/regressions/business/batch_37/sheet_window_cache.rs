use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};

use super::cell_cache::cell_byte_size;
use super::support::regex;

pub const WINDOW_CACHE_MAX_ENTRIES: usize = 40;
pub const WINDOW_CACHE_MAX_ROWS: i64 = 1000;
pub const WINDOW_CACHE_MAX_COLS: i64 = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Continuation {
    pub next_row: Option<i64>,
    pub next_col: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct WindowMeta {
    pub complete: bool,
    pub truncated: bool,
    pub pending: bool,
    pub continuation: Option<Continuation>,
    pub status: String,
}

#[derive(Clone, Debug)]
struct WindowEntry {
    cells: BTreeMap<String, Value>,
    bytes: usize,
    etag: Option<String>,
    complete: bool,
    truncated: bool,
    pending: bool,
    continuation: Option<Continuation>,
    status: String,
}

#[derive(Clone, Debug)]
pub struct WindowResult {
    pub cells: BTreeMap<String, Value>,
    pub complete: bool,
    pub truncated: bool,
    pub pending: bool,
    pub continuation: Option<Continuation>,
    pub status: String,
    pub from_cache: bool,
}

pub enum WindowResponse {
    Status304,
    Ok {
        etag: Option<String>,
        body: Value,
    },
    NotOk,
}

pub struct WindowCache {
    max_bytes: usize,
    entries: BTreeMap<String, WindowEntry>,
    order: VecDeque<String>,
    retained_bytes: usize,
    scope: String,
}

impl WindowCache {
    pub fn new(initial_scope: &str) -> Self {
        Self {
            max_bytes: super::cell_cache::CELL_CACHE_MAX_BYTES,
            entries: BTreeMap::new(),
            order: VecDeque::new(),
            retained_bytes: 0,
            scope: initial_scope.to_string(),
        }
    }

    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    pub fn sync_scope(&mut self, current_scope: &str) {
        if current_scope == self.scope {
            return;
        }
        self.entries.clear();
        self.order.clear();
        self.retained_bytes = 0;
        self.scope = current_scope.to_string();
    }

    pub fn cache_size(&self) -> usize {
        self.entries.len()
    }

    pub fn cache_bytes(&self) -> usize {
        self.retained_bytes
    }

    fn remove(&mut self, key: &str) {
        if let Some(entry) = self.entries.remove(key) {
            self.retained_bytes = self.retained_bytes.saturating_sub(entry.bytes);
        }
        if let Some(position) = self.order.iter().position(|entry| entry == key) {
            self.order.remove(position);
        }
    }

    fn touch(&mut self, key: String, entry: WindowEntry) {
        self.remove(&key);
        if entry.bytes > self.max_bytes {
            return;
        }
        let bytes = entry.bytes;
        self.entries.insert(key.clone(), entry);
        self.order.push_back(key);
        self.retained_bytes += bytes;
        while self.entries.len() > WINDOW_CACHE_MAX_ENTRIES
            || self.retained_bytes > self.max_bytes
        {
            let victim = match self.order.pop_front() {
                Some(key) => key,
                None => break,
            };
            if let Some(removed) = self.entries.remove(&victim) {
                self.retained_bytes = self.retained_bytes.saturating_sub(removed.bytes);
            }
        }
    }

    pub fn get_window(
        &mut self,
        range: &str,
        sheet_id: &str,
        ws: usize,
        current_scope: &str,
        response: WindowResponse,
    ) -> Option<WindowResult> {
        self.sync_scope(current_scope);
        let normalized = range.trim().to_uppercase();
        if !within_budget(&normalized) {
            return None;
        }
        if sheet_id.is_empty() {
            return None;
        }
        let key = format!("{sheet_id}|{ws}|{normalized}");
        let prior = self.entries.get(&key).cloned();
        match response {
            WindowResponse::NotOk => None,
            WindowResponse::Status304 => {
                let prior = prior?;
                self.touch(key, prior.clone());
                Some(WindowResult {
                    cells: prior.cells,
                    complete: prior.complete,
                    truncated: prior.truncated,
                    pending: prior.pending,
                    continuation: prior.continuation,
                    status: prior.status,
                    from_cache: true,
                })
            }
            WindowResponse::Ok { etag, body } => {
                if !body.is_object() {
                    return None;
                }
                let cells_object = body.get("cells")?.as_object()?;
                let cells: BTreeMap<String, Value> = cells_object
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                let meta = window_metadata(&body);
                let bytes = window_bytes(&cells, &key, self.max_bytes);
                let entry = WindowEntry {
                    cells: cells.clone(),
                    bytes,
                    etag,
                    complete: meta.complete,
                    truncated: meta.truncated,
                    pending: meta.pending,
                    continuation: meta.continuation.clone(),
                    status: meta.status.clone(),
                };
                if !meta.complete && cells.is_empty() {
                    self.remove(&key);
                } else {
                    self.touch(key, entry);
                }
                Some(WindowResult {
                    cells,
                    complete: meta.complete,
                    truncated: meta.truncated,
                    pending: meta.pending,
                    continuation: meta.continuation,
                    status: meta.status,
                    from_cache: false,
                })
            }
        }
    }
}

fn normalize_continuation(value: Option<&Value>) -> Option<Continuation> {
    let object = value?.as_object()?;
    let next_row = match object.get("next_row") {
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::Null) | None => object.get("nextRow").and_then(Value::as_i64),
        _ => None,
    };
    let next_col = match object.get("next_col") {
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::Null) | None => object.get("nextCol").and_then(Value::as_i64),
        _ => None,
    };
    Some(Continuation { next_row, next_col })
}

fn window_metadata(body: &Value) -> WindowMeta {
    let pending = body.get("pending") == Some(&Value::Bool(true))
        || body.get("status").and_then(Value::as_str) == Some("pending");
    let truncated_seed = body.get("truncated") == Some(&Value::Bool(true))
        || body.get("complete") == Some(&Value::Bool(false))
        || pending;
    let complete = match body.get("complete") {
        Some(Value::Bool(value)) => *value && !pending,
        _ => !truncated_seed && !pending,
    };
    let truncated = truncated_seed || !complete;
    let continuation = normalize_continuation(body.get("continuation"));
    let status = match body.get("status").and_then(Value::as_str) {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => {
            if pending {
                "pending".to_string()
            } else if truncated {
                "partial".to_string()
            } else {
                "complete".to_string()
            }
        }
    };
    WindowMeta {
        complete,
        truncated,
        pending,
        continuation,
        status,
    }
}

fn window_bytes(cells: &BTreeMap<String, Value>, key: &str, max_bytes: usize) -> usize {
    let mut bytes = 64 + key.len() * 2;
    for (coord, cell) in cells {
        bytes += 2 * coord.len() + cell_byte_size(cell);
        if bytes > max_bytes {
            break;
        }
    }
    bytes
}

fn parse_a1(reference: &str) -> Option<(i64, i64)> {
    let re = regex(r"^([A-Za-z]{1,3})([0-9]+)$");
    let captures = re.captures(reference.trim())?;
    let letters = captures.get(1)?.as_str().to_uppercase();
    let mut col = 0i64;
    for ch in letters.chars() {
        col = col * 26 + (ch as i64 - 64);
    }
    let row = captures.get(2)?.as_str().parse::<i64>().ok()? - 1;
    if col < 1 || row < 0 {
        return None;
    }
    Some((row, col - 1))
}

fn within_budget(range: &str) -> bool {
    let parts: Vec<&str> = range.split(':').collect();
    if parts.len() != 2 {
        return false;
    }
    let (a_row, a_col) = match parse_a1(parts[0]) {
        Some(value) => value,
        None => return false,
    };
    let (b_row, b_col) = match parse_a1(parts[1]) {
        Some(value) => value,
        None => return false,
    };
    if a_row > b_row || a_col > b_col {
        return false;
    }
    (b_row - a_row + 1) <= WINDOW_CACHE_MAX_ROWS
        && (b_col - a_col + 1) <= WINDOW_CACHE_MAX_COLS
}
