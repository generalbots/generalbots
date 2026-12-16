use super::issue_3705_model::{numeric, value_to_opt};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct GridCell {
    pub value: Option<String>,
    pub formula: Option<String>,
    pub seq: Option<i64>,
}

impl GridCell {
    pub fn text(&self) -> String {
        if let Some(formula) = &self.formula {
            if !formula.is_empty() {
                return formula.clone();
            }
        }
        self.value.clone().unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub cells: BTreeMap<String, GridCell>,
    pub worksheet_index: usize,
    pub sheet_id: Option<String>,
    pub loaded_sheet_id: Option<String>,
    pub window_id: String,
    pub last_rendered_range: String,
}

impl Grid {
    pub fn new(window_id: String) -> Self {
        Self {
            cells: BTreeMap::new(),
            worksheet_index: 0,
            sheet_id: None,
            loaded_sheet_id: None,
            window_id,
            last_rendered_range: "0:1000|0:100".to_string(),
        }
    }

    pub fn clear(&mut self) {
        self.cells.clear();
    }

    pub fn cell_text(&self, key: &str) -> String {
        self.cells
            .get(key)
            .map(|cell| cell.text())
            .unwrap_or_default()
    }

    pub fn apply_key(&mut self, key: &str, value: Option<&String>) {
        let text = value.cloned().unwrap_or_default();
        let seq = self.cells.get(key).and_then(|cell| cell.seq);
        let cell = if text.starts_with('=') {
            GridCell {
                value: Some(String::new()),
                formula: Some(text),
                seq,
            }
        } else {
            GridCell {
                value: Some(text),
                formula: None,
                seq,
            }
        };
        self.cells.insert(key.to_string(), cell);
    }

    pub fn seed_workbook(&mut self, workbook: &Value, index: usize) {
        self.cells.clear();
        let data = workbook
            .get("worksheets")
            .and_then(Value::as_array)
            .and_then(|items| items.get(index))
            .and_then(|worksheet| worksheet.get("data"))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for (key, item) in data {
            let value = value_to_opt(item.get("value"));
            let formula = item
                .get("formula")
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_string);
            self.cells.insert(
                key,
                GridCell {
                    value,
                    formula,
                    seq: None,
                },
            );
        }
    }

    pub fn apply_remote_value(&mut self, key: &str, value: &str, seq: Option<i64>) {
        let mut cell = self.cells.get(key).cloned().unwrap_or_default();
        cell.value = Some(value.to_string());
        if seq.is_some() {
            cell.seq = seq;
        }
        self.cells.insert(key.to_string(), cell);
    }

    pub fn grid_value(&self, row: i64, col: i64) -> String {
        self.cell_text(&format!("{row},{col}"))
    }

    pub fn grid_hash(&self) -> String {
        let mut keys: Vec<&String> = self.cells.keys().collect();
        keys.sort_by(|left, right| cell_sort_key(left).cmp(&cell_sort_key(right)));
        let rows: Vec<Value> = keys
            .into_iter()
            .map(|key| {
                let value = self
                    .cells
                    .get(key)
                    .map(|cell| cell.text())
                    .unwrap_or_default();
                json!([key, value])
            })
            .collect();
        serde_json::to_string(&rows).unwrap_or_default()
    }
}

fn cell_sort_key(key: &str) -> (i64, i64) {
    let mut parts = key.split(',');
    let row = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let col = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (row, col)
}

pub fn sheet_hash(workbook: &Value, index: usize) -> String {
    let data = workbook
        .get("worksheets")
        .and_then(Value::as_array)
        .and_then(|items| items.get(index))
        .and_then(|worksheet| worksheet.get("data"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut keys: Vec<&String> = data.keys().collect();
    keys.sort_by(|left, right| cell_sort_key(left).cmp(&cell_sort_key(right)));
    let rows: Vec<Value> = keys
        .into_iter()
        .map(|key| {
            let item = data.get(key).cloned().unwrap_or_else(|| json!({}));
            let formula = item.get("formula").and_then(Value::as_str).unwrap_or("");
            let value = if !formula.is_empty() {
                formula.to_string()
            } else {
                match item.get("value") {
                    None | Some(Value::Null) => String::new(),
                    Some(Value::String(text)) => text.clone(),
                    Some(other) => other.to_string(),
                }
            };
            json!([key, value])
        })
        .collect();
    serde_json::to_string(&rows).unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct Anchor {
    pub id: usize,
    pub space: usize,
    pub row: i64,
    pub col: i64,
    pub status: String,
}

#[derive(Clone, Debug, Default)]
pub struct EngineKnown {
    pub id: String,
    pub actor: String,
    pub clock: i64,
    pub value: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct EngineRecord {
    pub changes: Vec<(String, Option<String>, Option<String>)>,
}

#[derive(Clone, Debug, Default)]
pub struct EngineStacks {
    pub undo: Vec<EngineRecord>,
    pub redo: Vec<EngineRecord>,
}

#[derive(Clone, Debug)]
pub struct QueueItem {
    pub key: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ReplayItem {
    pub key: String,
    pub value: Option<String>,
    pub clock: i64,
}

#[derive(Clone, Debug)]
pub struct Engine {
    pub actor_id: String,
    pub clock: i64,
    pub known: BTreeMap<String, EngineKnown>,
    pub stacks: BTreeMap<String, EngineStacks>,
    pub anchors: BTreeMap<usize, Anchor>,
    pub next_anchor: usize,
    pub online: bool,
    pub queue: Vec<QueueItem>,
    pub superseded: usize,
    pub max_depth: usize,
}

impl Engine {
    pub fn new(actor: &str) -> Self {
        Self {
            actor_id: actor.to_string(),
            clock: 0,
            known: BTreeMap::new(),
            stacks: BTreeMap::new(),
            anchors: BTreeMap::new(),
            next_anchor: 1,
            online: true,
            queue: Vec::new(),
            superseded: 0,
            max_depth: 100,
        }
    }

    pub fn tick(&mut self) -> i64 {
        self.clock += 1;
        self.clock
    }

    pub fn observe_clock(&mut self, value: i64) {
        if value > self.clock {
            self.clock = value;
        }
    }

    pub fn stacks_for(&mut self, actor: &str) -> &mut EngineStacks {
        let id = if actor.is_empty() {
            self.actor_id.clone()
        } else {
            actor.to_string()
        };
        self.stacks.entry(id).or_default()
    }

    pub fn observe_remote(
        &mut self,
        key: &str,
        actor: &str,
        clock: i64,
        value: Option<String>,
    ) -> Option<EngineKnown> {
        if key.is_empty() {
            return None;
        }
        let incoming = EngineKnown {
            id: format!("{actor}:{clock}"),
            actor: actor.to_string(),
            clock,
            value,
        };
        self.observe_clock(clock);
        let current = self.known.get(key).cloned();
        let replaces = match &current {
            None => true,
            Some(current) => {
                let left = (incoming.clock, incoming.actor.as_str(), incoming.id.as_str());
                let right = (current.clock, current.actor.as_str(), current.id.as_str());
                left > right
            }
        };
        if replaces {
            self.known.insert(key.to_string(), incoming.clone());
            Some(incoming)
        } else {
            current
        }
    }

    pub fn note_local(
        &mut self,
        key: &str,
        before: Option<String>,
        after: Option<String>,
    ) {
        self.note_bulk(vec![(key.to_string(), before, after)]);
    }

    pub fn note_bulk(&mut self, changes: Vec<(String, Option<String>, Option<String>)>) {
        if changes.is_empty() {
            return;
        }
        let actor = self.actor_id.clone();
        let mut record = EngineRecord::default();
        for (key, before, after) in changes {
            if key.is_empty() {
                continue;
            }
            record.changes.push((key.clone(), before, after.clone()));
            let clock = self.tick();
            self.known.insert(
                key.clone(),
                EngineKnown {
                    id: format!("{actor}:{clock}"),
                    actor: actor.clone(),
                    clock,
                    value: after.clone(),
                },
            );
            if !self.online {
                self.enqueue(&key, after);
            }
        }
        if record.changes.is_empty() {
            return;
        }
        let max_depth = self.max_depth;
        let stacks = self.stacks.entry(actor).or_default();
        stacks.undo.push(record);
        while stacks.undo.len() > max_depth {
            stacks.undo.remove(0);
        }
        stacks.redo.clear();
    }

    pub fn enqueue(&mut self, key: &str, value: Option<String>) {
        if key.is_empty() {
            return;
        }
        for item in &mut self.queue {
            if item.key == key {
                item.value = value;
                self.superseded += 1;
                return;
            }
        }
        self.queue.push(QueueItem {
            key: key.to_string(),
            value,
        });
    }

    pub fn queue_size(&self) -> usize {
        self.queue.len()
    }

    pub fn set_online(&mut self, flag: bool) {
        self.online = flag;
    }

    pub fn reconcile(&self) -> (Vec<ReplayItem>, usize) {
        let mut state = self.known.clone();
        let mut max_clock = self.clock;
        for item in state.values() {
            if item.clock > max_clock {
                max_clock = item.clock;
            }
        }
        let mut replay = Vec::new();
        for item in &self.queue {
            let winner = state.get(&item.key);
            let clock = max_clock.max(winner.map(|known| known.clock).unwrap_or(0)) + 1;
            replay.push(ReplayItem {
                key: item.key.clone(),
                value: item.value.clone(),
                clock,
            });
            state.insert(
                item.key.clone(),
                EngineKnown {
                    id: format!("{}:{clock}", self.actor_id),
                    actor: self.actor_id.clone(),
                    clock,
                    value: item.value.clone(),
                },
            );
            max_clock = clock;
        }
        (replay, self.superseded)
    }

    pub fn undo_depth(&mut self, actor: &str) -> usize {
        self.stacks_for(actor).undo.len()
    }

    pub fn history_pop(&mut self, actor: &str, ack: bool) {
        let stacks = self.stacks_for(actor);
        let record = stacks.undo.pop();
        if let Some(record) = record {
            if ack {
                stacks.redo.push(record);
            }
        }
    }

    pub fn create_anchor(&mut self, space: usize, row: i64, col: i64) -> usize {
        let id = self.next_anchor;
        self.next_anchor += 1;
        self.anchors.insert(
            id,
            Anchor {
                id,
                space,
                row,
                col,
                status: "live".to_string(),
            },
        );
        id
    }

    pub fn resolve_anchor(&self, id: usize) -> Option<(usize, i64, i64)> {
        self.anchors.get(&id).and_then(|anchor| {
            if anchor.status == "live" {
                Some((anchor.space, anchor.row, anchor.col))
            } else {
                None
            }
        })
    }

    pub fn insert_rows(&mut self, space: usize, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        for anchor in self.anchors.values_mut() {
            if anchor.space == space && anchor.status == "live" && anchor.row >= at {
                anchor.row += count;
            }
        }
    }

    pub fn delete_rows(&mut self, space: usize, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        let end = at + count;
        for anchor in self.anchors.values_mut() {
            if anchor.space != space || anchor.status != "live" {
                continue;
            }
            if anchor.row >= at && anchor.row < end {
                anchor.status = "orphaned".to_string();
            } else if anchor.row >= end {
                anchor.row -= count;
            }
        }
    }

    pub fn insert_columns(&mut self, space: usize, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        for anchor in self.anchors.values_mut() {
            if anchor.space == space && anchor.status == "live" && anchor.col >= at {
                anchor.col += count;
            }
        }
    }

    pub fn delete_columns(&mut self, space: usize, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        let end = at + count;
        for anchor in self.anchors.values_mut() {
            if anchor.space != space || anchor.status != "live" {
                continue;
            }
            if anchor.col >= at && anchor.col < end {
                anchor.status = "orphaned".to_string();
            } else if anchor.col >= end {
                anchor.col -= count;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SheetVersion {
    pub cursors: BTreeMap<String, i64>,
    pub applied: BTreeMap<String, BTreeMap<String, i64>>,
    pub stale_docs: BTreeSet<String>,
}

fn doc_key(doc_id: &str) -> String {
    if doc_id.is_empty() {
        "current".to_string()
    } else {
        doc_id.to_string()
    }
}

impl SheetVersion {
    pub fn cursor(&self, doc_id: &str) -> i64 {
        self.cursors.get(&doc_key(doc_id)).copied().unwrap_or(0)
    }

    pub fn observe(&mut self, doc_id: &str, seq: i64) {
        let key = doc_key(doc_id);
        let at = self.cursors.get(&key).copied().unwrap_or(0);
        if seq > at {
            self.cursors.insert(key, seq);
        }
    }

    pub fn reset(&mut self, doc_id: &str, seq: i64) {
        let key = doc_key(doc_id);
        self.cursors.insert(key.clone(), seq);
        self.applied.remove(&key);
        self.stale_docs.remove(&key);
    }

    pub fn has_cursor(&self, doc_id: &str) -> bool {
        self.cursors.contains_key(&doc_key(doc_id))
    }

    pub fn mark_stale(&mut self, doc_id: &str) {
        self.stale_docs.insert(doc_key(doc_id));
    }

    pub fn is_stale(&self, doc_id: &str) -> bool {
        self.stale_docs.contains(&doc_key(doc_id))
    }

    pub fn clear_stale(&mut self, doc_id: &str) {
        self.stale_docs.remove(&doc_key(doc_id));
    }

    pub fn seen_seq(&self, doc_id: &str, key: &str) -> i64 {
        self.applied
            .get(&doc_key(doc_id))
            .and_then(|map| map.get(key))
            .copied()
            .unwrap_or(0)
    }

    pub fn mark_applied(&mut self, doc_id: &str, key: &str, seq: i64) {
        let doc = doc_key(doc_id);
        let map = self.applied.entry(doc).or_default();
        let current = map.get(key).copied().unwrap_or(0);
        if seq > current {
            map.insert(key.to_string(), seq);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Conflict {
    pub key: String,
    pub mine: Option<String>,
    pub conflict: Value,
}

#[derive(Clone, Debug)]
pub struct ConflictOutcome {
    pub kind: String,
    pub value: Option<String>,
    pub result: Option<Value>,
}

pub struct Client {
    pub id: String,
    pub name: String,
    pub cookie_session: bool,
    pub grid: Grid,
    pub doc_id: Option<String>,
    pub engine: Engine,
    pub version: SheetVersion,
    pub known_users: BTreeMap<String, Value>,
    pub conflict: Option<Conflict>,
    pub conn: Option<usize>,
    pub connected: bool,
    pub reconnect_timer: Option<i64>,
    pub reconnect_attempts: usize,
    pub terminal: bool,
    pub manual_close: bool,
    pub last_socket_url: String,
    pub now: i64,
    pub last_seq: i64,
}

impl Client {
    pub fn new(id: &str, name: &str, cookie_session: bool) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            cookie_session,
            grid: Grid::new(format!("win-{id}")),
            doc_id: None,
            engine: Engine::new(id),
            version: SheetVersion::default(),
            known_users: BTreeMap::new(),
            conflict: None,
            conn: None,
            connected: false,
            reconnect_timer: None,
            reconnect_attempts: 0,
            terminal: false,
            manual_close: false,
            last_socket_url: String::new(),
            now: 0,
            last_seq: 0,
        }
    }

    pub fn presence(&self) -> Vec<Value> {
        self.known_users.values().cloned().collect()
    }

    pub fn presence_len(&self) -> usize {
        self.known_users.len()
    }

    pub fn doc_id_str(&self) -> String {
        self.doc_id.clone().unwrap_or_default()
    }

    pub fn cell_text(&self, row: i64, col: i64) -> String {
        self.grid.cell_text(&format!("{row},{col}"))
    }

    pub fn grid_value(&self, row: i64, col: i64) -> String {
        self.grid.grid_value(row, col)
    }

    pub fn switch_tab(&mut self, index: usize, workbook: &Value) {
        self.grid.worksheet_index = index;
        self.grid.seed_workbook(workbook, index);
    }

    pub fn seed(&mut self, workbook: &Value) {
        self.grid.seed_workbook(workbook, 0);
    }

    fn cell_of(msg: &Value) -> Option<(Option<usize>, i64, i64, String, i64)> {
        fn pick<'a>(msg: &'a Value, payload: Option<&'a Value>, key: &str) -> Option<&'a Value> {
            msg.get(key)
                .filter(|value| !value.is_null())
                .or_else(|| {
                    payload
                        .and_then(|item| item.get(key))
                        .filter(|value| !value.is_null())
                })
        }
        let payload = msg.get("payload");
        let row_value = pick(msg, payload, "row")?;
        let col_value = pick(msg, payload, "col")?;
        let row = numeric(row_value);
        let col = numeric(col_value);
        let worksheet = match pick(msg, payload, "worksheet_index") {
            Some(value) => Some(numeric(value) as usize),
            None => None,
        };
        let value = pick(msg, payload, "content")
            .or_else(|| pick(msg, payload, "value"))
            .or_else(|| payload.and_then(|item| item.get("value")))
            .cloned()
            .unwrap_or(Value::Null);
        let value = match value {
            Value::Null => String::new(),
            Value::String(text) => text,
            other => other.to_string(),
        };
        let seq = msg
            .get("seq")
            .filter(|item| item.is_number())
            .map(numeric)
            .unwrap_or(0);
        Some((worksheet, row, col, value, seq))
    }

    pub fn apply_remote(&mut self, doc_id: &str, msg: &Value) -> bool {
        let Some((worksheet, row, col, value, seq)) = Self::cell_of(msg) else {
            return false;
        };
        let active = self.grid.worksheet_index;
        if let Some(worksheet) = worksheet {
            if worksheet != active {
                self.version.observe(doc_id, seq);
                return false;
            }
        }
        let key = format!("{row},{col}");
        if seq != 0 && seq <= self.version.seen_seq(doc_id, &key) {
            self.version.observe(doc_id, seq);
            return false;
        }
        self.grid.apply_remote_value(
            &key,
            &value,
            if seq != 0 { Some(seq) } else { None },
        );
        if seq != 0 {
            self.version.mark_applied(doc_id, &key, seq);
        }
        self.version.observe(doc_id, seq);
        let actor = msg
            .get("user_id")
            .and_then(Value::as_str)
            .or_else(|| msg.get("user_name").and_then(Value::as_str))
            .unwrap_or("peer")
            .to_string();
        self.engine
            .observe_remote(&key, &actor, seq, Some(value.clone()));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::issue_3705_harness::fixture;
    use crate::support::require_text;

    #[test]
    fn client_grid_formula_and_anchor_primitives_work() {
        let source = crate::support::suite("tests/issue_3705_five_editor_client.js");
        for marker in ["createClient", "switchTab", "applyKey", "docIdOfUrl", "resolveStale"] {
            require_text(&source, marker, "client harness helpers");
        }
        let mut client = Client::new("alice-3705", "Alice", false);
        client.seed(&fixture());
        assert_eq!(client.grid_value(0, 0), "1");
        client.grid.apply_key("0,0", Some(&"=A1*2".to_string()));
        assert_eq!(client.grid_value(0, 0), "=A1*2");
        client.grid.apply_key("0,0", Some(&"9".to_string()));
        assert_eq!(client.grid_value(0, 0), "9");
        let anchor = client.engine.create_anchor(0, 3, 1);
        client.engine.insert_rows(0, 0, 1);
        assert_eq!(client.engine.resolve_anchor(anchor), Some((0, 4, 1)));
        client.engine.delete_rows(0, 0, 1);
        assert_eq!(client.engine.resolve_anchor(anchor), Some((0, 3, 1)));
        let mut engine = Engine::new("erin-3705");
        engine.set_online(false);
        engine.note_local("0,1", Some(String::new()), Some("offline-intent".to_string()));
        engine.note_local("0,1", Some(String::new()), Some("offline-intent-2".to_string()));
        assert_eq!(engine.queue_size(), 1, "one pending edit per cell");
        assert_eq!(engine.superseded, 1);
        let (replay, dropped) = engine.reconcile();
        assert_eq!(replay.len(), 1);
        assert_eq!(dropped, 1);
        assert!(replay[0].clock > engine.clock || replay[0].clock == engine.clock + 1);
    }
}
