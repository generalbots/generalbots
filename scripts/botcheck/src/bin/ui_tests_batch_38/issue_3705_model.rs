use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn key_of(ws: usize, row: i64, col: i64) -> String {
    format!("{ws}:{row}:{col}")
}

pub fn coord_of(key: &str) -> (usize, i64, i64) {
    let mut parts = key.split(':');
    let ws = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let row = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let col = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (ws, row, col)
}

pub fn col_index(name: &str) -> i64 {
    let mut n = 0i64;
    for byte in name.bytes() {
        n = n * 26 + (byte as i64 - 64);
    }
    n - 1
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellOp {
    pub id: String,
    pub actor: String,
    pub clock: i64,
    pub cell: String,
    pub value: Option<String>,
}

pub fn dominates(left: &CellOp, right: &CellOp) -> bool {
    let rank_l = (left.clock, left.actor.as_str(), left.id.as_str());
    let rank_r = (right.clock, right.actor.as_str(), right.id.as_str());
    rank_l > rank_r
}

#[derive(Clone, Debug, Default)]
pub struct CellState {
    pub winners: BTreeMap<String, CellOp>,
}

impl CellState {
    pub fn apply(&mut self, op: CellOp) -> bool {
        if let Some(current) = self.winners.get(&op.cell) {
            if !dominates(&op, current) {
                return false;
            }
        }
        self.winners.insert(op.cell.clone(), op);
        true
    }

    pub fn op(&self, cell: &str) -> Option<CellOp> {
        self.winners.get(cell).cloned()
    }

    pub fn max_clock(&self) -> i64 {
        self.winners
            .values()
            .map(|op| op.clock)
            .max()
            .unwrap_or(0)
    }

    pub fn size(&self) -> usize {
        self.winners.len()
    }
}

#[derive(Clone, Debug, Default)]
pub struct UndoRecord {
    pub changes: Vec<(String, Option<String>, Option<String>)>,
}

#[derive(Clone, Debug, Default)]
pub struct UndoBucket {
    pub undo: Vec<UndoRecord>,
    pub redo: Vec<UndoRecord>,
}

#[derive(Clone, Debug, Default)]
pub struct UndoState {
    pub stacks: BTreeMap<String, UndoBucket>,
    pub clock: i64,
}

#[derive(Clone, Debug, Default)]
pub struct StepOp {
    pub cell: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct UndoOutcome {
    pub ok: bool,
    pub reason: String,
    pub ops: Vec<StepOp>,
    pub skipped: Vec<String>,
}

impl UndoState {
    pub fn observe(&mut self, value: i64) {
        if value > self.clock {
            self.clock = value;
        }
    }

    pub fn reset(&mut self, value: i64) {
        self.stacks.clear();
        self.clock = value;
    }

    pub fn record(
        &mut self,
        actor: &str,
        cell: &str,
        before: Option<String>,
        after: Option<String>,
    ) {
        let bucket = self.stacks.entry(actor.to_string()).or_default();
        bucket.undo.push(UndoRecord {
            changes: vec![(cell.to_string(), before, after)],
        });
        bucket.redo.clear();
    }

    pub fn depth(&self, actor: &str) -> (usize, usize) {
        let bucket = self.stacks.get(actor);
        match bucket {
            Some(found) => (found.undo.len(), found.redo.len()),
            None => (0, 0),
        }
    }

    pub fn step(&mut self, actor: &str, direction: &str, state: &CellState) -> UndoOutcome {
        let bucket = self.stacks.entry(actor.to_string()).or_default();
        let is_redo = direction == "redo";
        let record = if is_redo {
            bucket.redo.pop()
        } else {
            bucket.undo.pop()
        };
        let Some(record) = record else {
            return UndoOutcome {
                ok: false,
                reason: "empty".to_string(),
                ..UndoOutcome::default()
            };
        };
        let mut ops = Vec::new();
        let mut skipped = Vec::new();
        for (cell, before, after) in &record.changes {
            let winner = state.op(cell);
            match winner {
                Some(winner) if winner.actor == actor => {
                    let value = if is_redo { after.clone() } else { before.clone() };
                    ops.push(StepOp {
                        cell: cell.clone(),
                        value,
                    });
                }
                _ => skipped.push(cell.clone()),
            }
        }
        if ops.is_empty() {
            return UndoOutcome {
                ok: false,
                reason: "overwritten".to_string(),
                ops,
                skipped,
            };
        }
        if is_redo {
            bucket.undo.push(record);
        } else {
            bucket.redo.push(record);
        }
        UndoOutcome {
            ok: true,
            reason: String::new(),
            ops,
            skipped,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Collab {
    pub cells: CellState,
    pub undo: UndoState,
}

#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub materializations: usize,
    pub scratch_sessions: usize,
    pub loads: usize,
    pub saves: usize,
    pub accepted: usize,
    pub stale: usize,
    pub replays: usize,
    pub undo: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    pub workbook: Value,
    pub oplog_version: i64,
    pub ops: Vec<Value>,
    pub writes: usize,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub key: String,
    pub id: String,
    pub user: String,
    pub workbook: Value,
    pub ops: Vec<Value>,
    pub version: i64,
    pub dirty: bool,
    pub deleted: bool,
    pub save_count: usize,
}

pub struct Server {
    pub store: Store,
    pub metrics: Metrics,
    pub sessions: BTreeMap<String, Session>,
    pub collab: BTreeMap<String, Collab>,
}

pub fn opt_to_value(value: Option<String>) -> Value {
    match value {
        Some(text) => Value::String(text),
        None => Value::Null,
    }
}

pub fn value_to_opt(value: Option<&Value>) -> Option<String> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::Bool(flag)) => Some(flag.to_string()),
        Some(other) => Some(other.to_string()),
    }
}

pub fn numeric(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number as i64))
        .unwrap_or(0)
}

fn number_to_js_string(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e21 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

fn eval_expression(expression: &str) -> Result<f64, ()> {
    struct Parser<'a> {
        bytes: &'a [u8],
        at: usize,
    }
    impl<'a> Parser<'a> {
        fn skip(&mut self) {
            while self.at < self.bytes.len() && (self.bytes[self.at] as char).is_whitespace() {
                self.at += 1;
            }
        }
        fn peek(&mut self) -> Option<u8> {
            self.skip();
            self.bytes.get(self.at).copied()
        }
        fn parse_expr(&mut self) -> Result<f64, ()> {
            let mut value = self.parse_term()?;
            loop {
                match self.peek() {
                    Some(b'+') => {
                        self.at += 1;
                        value += self.parse_term()?;
                    }
                    Some(b'-') => {
                        self.at += 1;
                        value -= self.parse_term()?;
                    }
                    _ => break,
                }
            }
            Ok(value)
        }
        fn parse_term(&mut self) -> Result<f64, ()> {
            let mut value = self.parse_factor()?;
            loop {
                match self.peek() {
                    Some(b'*') => {
                        self.at += 1;
                        value *= self.parse_factor()?;
                    }
                    Some(b'/') => {
                        self.at += 1;
                        let divisor = self.parse_factor()?;
                        if divisor == 0.0 {
                            return Err(());
                        }
                        value /= divisor;
                    }
                    _ => break,
                }
            }
            Ok(value)
        }
        fn parse_factor(&mut self) -> Result<f64, ()> {
            match self.peek() {
                Some(b'+') => {
                    self.at += 1;
                    self.parse_factor()
                }
                Some(b'-') => {
                    self.at += 1;
                    Ok(-self.parse_factor()?)
                }
                Some(b'(') => {
                    self.at += 1;
                    let value = self.parse_expr()?;
                    if self.peek() != Some(b')') {
                        return Err(());
                    }
                    self.at += 1;
                    Ok(value)
                }
                Some(byte) if (byte as char).is_ascii_digit() || byte == b'.' => {
                    let start = self.at;
                    while self.at < self.bytes.len()
                        && ((self.bytes[self.at] as char).is_ascii_digit()
                            || self.bytes[self.at] == b'.')
                    {
                        self.at += 1;
                    }
                    let text = std::str::from_utf8(&self.bytes[start..self.at]).map_err(|_| ())?;
                    text.parse::<f64>().map_err(|_| ())
                }
                _ => Err(()),
            }
        }
    }
    let mut parser = Parser {
        bytes: expression.as_bytes(),
        at: 0,
    };
    let value = parser.parse_expr()?;
    parser.skip();
    if parser.at != parser.bytes.len() || !value.is_finite() {
        return Err(());
    }
    Ok(value)
}

pub fn eval_formula(text: &str, worksheet: &Value) -> String {
    let expression = if text.len() > 1 { &text[1..] } else { "" };
    let reference = Regex::new(r"\b([A-Z]+)([0-9]+)\b").expect("formula reference regex");
    let mut replaced = String::new();
    let mut last = 0usize;
    let mut bad = false;
    for capture in reference.captures_iter(expression) {
        let whole = capture.get(0).expect("whole match");
        replaced.push_str(&expression[last..whole.start()]);
        let col = capture.get(1).map(|m| m.as_str()).unwrap_or("A");
        let row_text = capture.get(2).map(|m| m.as_str()).unwrap_or("1");
        let row = row_text.parse::<i64>().unwrap_or(0);
        let key = format!("{},{}", row - 1, col_index(col));
        let raw = worksheet
            .get("data")
            .and_then(|data| data.get(&key))
            .and_then(|cell| cell.get("value"))
            .and_then(|value| match value {
                Value::Null => None,
                Value::String(text) => Some(text.clone()),
                other => Some(other.to_string()),
            })
            .unwrap_or_default();
        if raw.is_empty() || raw.starts_with('#') {
            bad = true;
            replaced.push('0');
        } else {
            match raw.parse::<f64>() {
                Ok(number) if number.is_finite() => {
                    replaced.push_str(&number_to_js_string(number));
                }
                _ => {
                    bad = true;
                    replaced.push('0');
                }
            }
        }
        last = whole.end();
    }
    replaced.push_str(&expression[last..]);
    let allowed = Regex::new(r"^[0-9+\-*/(). ]+$").expect("formula charset regex");
    if bad || !allowed.is_match(&replaced) {
        return "#VALUE!".to_string();
    }
    match eval_expression(&replaced) {
        Ok(value) if value.is_finite() => number_to_js_string(value),
        _ => "#VALUE!".to_string(),
    }
}

pub fn recalc(workbook: &mut Value) {
    let Some(worksheets) = workbook.get_mut("worksheets").and_then(Value::as_array_mut) else {
        return;
    };
    for worksheet in worksheets {
        let snapshot = worksheet.clone();
        let keys: Vec<String> = snapshot
            .get("data")
            .and_then(Value::as_object)
            .map(|data| data.keys().cloned().collect())
            .unwrap_or_default();
        for key in keys {
            let formula = snapshot
                .get("data")
                .and_then(|data| data.get(&key))
                .and_then(|cell| cell.get("formula"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if formula.is_empty() {
                continue;
            }
            let value = eval_formula(&formula, &snapshot);
            if let Some(cell) = worksheet
                .get_mut("data")
                .and_then(Value::as_object_mut)
                .and_then(|data| data.get_mut(&key))
                .and_then(Value::as_object_mut)
            {
                cell.insert("value".to_string(), Value::String(value));
            }
        }
    }
}

fn write_cell(workbook: &mut Value, ws: usize, row: i64, col: i64, value: Option<String>) {
    let text = value.unwrap_or_default();
    let key = format!("{row},{col}");
    let Some(worksheet) = workbook
        .get_mut("worksheets")
        .and_then(Value::as_array_mut)
        .and_then(|items| items.get_mut(ws))
    else {
        return;
    };
    let evaluated = if text.starts_with('=') {
        Some(eval_formula(&text, worksheet))
    } else {
        None
    };
    let data = worksheet
        .as_object_mut()
        .expect("worksheet object")
        .entry("data".to_string())
        .or_insert_with(|| json!({}));
    let map = data.as_object_mut().expect("worksheet data object");
    let entry = map.entry(key).or_insert_with(|| json!({}));
    let cell = entry.as_object_mut().expect("cell object");
    if text.starts_with('=') {
        cell.insert("formula".to_string(), Value::String(text));
        cell.insert(
            "value".to_string(),
            Value::String(evaluated.unwrap_or_else(|| "#VALUE!".to_string())),
        );
    } else {
        cell.insert("formula".to_string(), Value::Null);
        cell.insert("value".to_string(), Value::String(text));
    }
    recalc(workbook);
}

fn can_edit(workbook: &Value, user: &str) -> bool {
    if workbook.get("owner_id").and_then(Value::as_str) == Some(user) {
        return true;
    }
    let Some(acl) = workbook.get("acl").and_then(Value::as_object) else {
        return true;
    };
    if acl.is_empty() {
        return true;
    }
    matches!(
        acl.get(user).and_then(Value::as_str),
        Some("owner") | Some("editor")
    )
}

fn stale_result(winner: Option<&CellOp>, base: i64) -> Value {
    json!({
        "ok": false,
        "code": "sheet_write_stale",
        "conflict": {
            "base_seq": base,
            "current_seq": winner.map(|op| op.clock).unwrap_or(0),
            "current_actor": winner.map(|op| op.actor.clone()).unwrap_or_default(),
            "current_value": opt_to_value(winner.and_then(|op| op.value.clone())),
        }
    })
}

fn skipped_coords(skipped: &[String]) -> Vec<Value> {
    skipped
        .iter()
        .map(|cell| {
            let (ws, row, col) = coord_of(cell);
            json!({"ws": ws, "row": row, "col": col})
        })
        .collect()
}

impl Server {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            metrics: Metrics::default(),
            sessions: BTreeMap::new(),
            collab: BTreeMap::new(),
        }
    }

    fn session_key(user: &str, id: &str) -> String {
        if !id.is_empty() && id != "current" {
            id.to_string()
        } else {
            format!("{user}:{id}")
        }
    }

    pub fn ensure_open(&mut self, user: &str, id: &str) -> Result<String, String> {
        let key = Self::session_key(user, id);
        if self.sessions.contains_key(&key) {
            return Ok(key);
        }
        let workbook_id = if id.is_empty() { "current" } else { id };
        if workbook_id != "current" {
            if self.store.workbook.get("id").and_then(Value::as_str) != Some(workbook_id) {
                return Err(format!("sheet not found: {workbook_id}"));
            }
            self.metrics.materializations += 1;
            self.sessions.insert(
                key.clone(),
                Session {
                    key: key.clone(),
                    id: workbook_id.to_string(),
                    user: user.to_string(),
                    workbook: self.store.workbook.clone(),
                    ops: self.store.ops.clone(),
                    version: self.store.oplog_version,
                    dirty: false,
                    deleted: false,
                    save_count: 0,
                },
            );
        } else {
            self.metrics.scratch_sessions += 1;
            let workbook = json!({
                "id": "current",
                "name": format!("Scratch {user}"),
                "owner_id": user,
                "acl": {},
                "worksheets": [{"name": "Sheet1", "data": {}}]
            });
            self.sessions.insert(
                key.clone(),
                Session {
                    key: key.clone(),
                    id: "current".to_string(),
                    user: user.to_string(),
                    workbook,
                    ops: Vec::new(),
                    version: 0,
                    dirty: false,
                    deleted: false,
                    save_count: 0,
                },
            );
        }
        Ok(key)
    }

    fn ensure_collab(&mut self, session_id: &str, session_key: &str) {
        let need_replay = match self.collab.get(session_id) {
            Some(state) => state.cells.size() == 0,
            None => true,
        };
        if !need_replay {
            return;
        }
        let ops = self
            .sessions
            .get(session_key)
            .map(|session| session.ops.clone())
            .unwrap_or_default();
        let mut state = self
            .collab
            .remove(session_id)
            .unwrap_or_else(Collab::default);
        if state.cells.size() == 0 {
            for op in &ops {
                if op.get("kind").and_then(Value::as_str) != Some("cell_update") {
                    continue;
                }
                let payload = op.get("payload").cloned().unwrap_or_else(|| json!({}));
                let seq = op.get("seq").map(numeric).unwrap_or(0);
                let clock = payload
                    .get("clock")
                    .map(numeric)
                    .filter(|value| *value != 0)
                    .unwrap_or(seq);
                let user_id = op
                    .get("user_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let ws = payload
                    .get("worksheet_index")
                    .map(numeric)
                    .unwrap_or(0) as usize;
                let row = payload.get("row").map(numeric).unwrap_or(0);
                let col = payload.get("col").map(numeric).unwrap_or(0);
                let value = value_to_opt(payload.get("value"));
                state.cells.apply(CellOp {
                    id: format!("{user_id}:{clock}"),
                    actor: user_id,
                    clock,
                    cell: key_of(ws, row, col),
                    value,
                });
            }
            let max = state.cells.max_clock();
            state.undo.reset(max);
        }
        self.collab.insert(session_id.to_string(), state);
    }

    fn log_op(
        &mut self,
        key: &str,
        seq: i64,
        user: &str,
        kind: &str,
        payload: Value,
    ) {
        if let Some(session) = self.sessions.get_mut(key) {
            session.ops.push(json!({
                "seq": seq,
                "user_id": user,
                "kind": kind,
                "payload": payload,
            }));
            while session.ops.len() > 512 {
                session.ops.remove(0);
            }
        }
    }

    pub fn update_cell(
        &mut self,
        user: &str,
        id: &str,
        ws: usize,
        row: i64,
        col: i64,
        value: Option<String>,
        base: Option<i64>,
        inverse: bool,
    ) -> Value {
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let (session_id, ws_exists, allowed) = {
            let session = self.sessions.get(&key).expect("session");
            let exists = session
                .workbook
                .get("worksheets")
                .and_then(Value::as_array)
                .map(|items| ws < items.len())
                .unwrap_or(false);
            (session.id.clone(), exists, can_edit(&session.workbook, user))
        };
        if !ws_exists {
            return json!({"ok": false, "error": "Invalid worksheet index"});
        }
        if !allowed {
            return json!({"ok": false, "error": "forbidden"});
        }
        self.ensure_collab(&session_id, &key);
        let cell = key_of(ws, row, col);
        let winner = self
            .collab
            .get(&session_id)
            .and_then(|state| state.cells.op(&cell));
        if let (Some(cursor), Some(winner)) = (base, winner.as_ref()) {
            if winner.clock > cursor {
                self.metrics.stale += 1;
                return stale_result(Some(winner), cursor);
            }
        }
        let seq = {
            let session = self.sessions.get_mut(&key).expect("session");
            session.version += 1;
            session.version
        };
        if inverse
            && (winner.is_none()
                || winner.as_ref().map(|op| op.actor.as_str()) != Some(user))
        {
            self.metrics.stale += 1;
            return stale_result(winner.as_ref(), 0);
        }
        let op = CellOp {
            id: format!("{user}:{seq}"),
            actor: user.to_string(),
            clock: seq,
            cell: cell.clone(),
            value: value.clone(),
        };
        let applied = self
            .collab
            .get_mut(&session_id)
            .map(|state| state.cells.apply(op.clone()))
            .unwrap_or(false);
        if !applied {
            self.metrics.stale += 1;
            let current = self
                .collab
                .get(&session_id)
                .and_then(|state| state.cells.op(&cell));
            return stale_result(current.as_ref(), base.unwrap_or(0));
        }
        let before = winner.as_ref().and_then(|op| op.value.clone());
        if !inverse {
            if let Some(state) = self.collab.get_mut(&session_id) {
                state.undo.record(user, &cell, before, op.value.clone());
            }
        }
        if let Some(state) = self.collab.get_mut(&session_id) {
            state.undo.observe(seq);
        }
        self.log_op(
            &key,
            seq,
            user,
            "cell_update",
            json!({
                "row": row,
                "col": col,
                "worksheet_index": ws,
                "value": opt_to_value(op.value.clone()),
            }),
        );
        if let Some(session) = self.sessions.get_mut(&key) {
            write_cell(&mut session.workbook, ws, row, col, op.value.clone());
            session.dirty = true;
        }
        self.metrics.accepted += 1;
        let event = json!({
            "msg_type": "cell_update",
            "sheet_id": session_id,
            "user_id": user,
            "row": row,
            "col": col,
            "worksheet_index": ws,
            "value": opt_to_value(op.value.clone()),
            "seq": seq,
        });
        json!({
            "ok": true,
            "success": true,
            "seq": seq,
            "event": event,
            "cell": {
                "worksheet_index": ws,
                "row": row,
                "col": col,
                "value": opt_to_value(op.value),
                "seq": seq,
            }
        })
    }

    pub fn merge_replay(&mut self, user: &str, id: &str, cursor: i64, ops: &[Value]) -> Value {
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let session_id = self.sessions.get(&key).expect("session").id.clone();
        self.ensure_collab(&session_id, &key);
        let floor = cursor + 1;
        let mut latest: BTreeMap<String, Value> = BTreeMap::new();
        for op in ops {
            let ws = op.get("worksheet_index").map(numeric).unwrap_or(0) as usize;
            let row = op.get("row").map(numeric).unwrap_or(0);
            let col = op.get("col").map(numeric).unwrap_or(0);
            latest.insert(key_of(ws, row, col), op.clone());
        }
        let superseded = ops.len().saturating_sub(latest.len());
        let mut applied: Vec<Value> = Vec::new();
        let mut lost = 0usize;
        for (cell, item) in &latest {
            let (ws, row, col) = coord_of(cell);
            let clock = item.get("clock").map(numeric).unwrap_or(0).max(floor);
            let value = value_to_opt(item.get("value"));
            let candidate = CellOp {
                id: format!("{user}:{clock}"),
                actor: user.to_string(),
                clock,
                cell: cell.clone(),
                value: value.clone(),
            };
            let ok = self
                .collab
                .get_mut(&session_id)
                .map(|state| {
                    let applied = state.cells.apply(candidate.clone());
                    if applied {
                        state.undo.record(user, cell, None, candidate.value.clone());
                        state.undo.observe(clock);
                    }
                    applied
                })
                .unwrap_or(false);
            if ok {
                applied.push(json!({
                    "ws": ws,
                    "row": row,
                    "col": col,
                    "value": opt_to_value(value),
                    "clock": clock,
                }));
            } else {
                lost += 1;
            }
        }
        if !applied.is_empty() {
            let max_clock = applied
                .iter()
                .filter_map(|item| item.get("clock").map(numeric))
                .max()
                .unwrap_or(0);
            if let Some(session) = self.sessions.get_mut(&key) {
                session.version = session.version.max(max_clock);
            }
        }
        let mut writes = Vec::new();
        for item in &applied {
            let ws = item.get("ws").map(numeric).unwrap_or(0) as usize;
            let row = item.get("row").map(numeric).unwrap_or(0);
            let col = item.get("col").map(numeric).unwrap_or(0);
            let value = item.get("value").cloned().unwrap_or(Value::Null);
            let clock = item.get("clock").map(numeric).unwrap_or(0);
            let seq = {
                let session = self.sessions.get_mut(&key).expect("session");
                session.version += 1;
                session.version
            };
            self.log_op(
                &key,
                seq,
                user,
                "cell_update",
                json!({
                    "row": row,
                    "col": col,
                    "worksheet_index": ws,
                    "value": value.clone(),
                    "clock": clock,
                    "source": "offline_replay",
                }),
            );
            let opt = value_to_opt(Some(&value));
            if let Some(session) = self.sessions.get_mut(&key) {
                write_cell(&mut session.workbook, ws, row, col, opt);
            }
            writes.push(json!({
                "worksheet_index": ws,
                "row": row,
                "col": col,
                "value": value,
                "seq": seq,
            }));
        }
        if let Some(session) = self.sessions.get_mut(&key) {
            session.dirty = true;
        }
        self.metrics.replays += 1;
        let version = self.sessions.get(&key).expect("session").version;
        json!({
            "ok": true,
            "applied": writes,
            "lost": lost,
            "superseded": superseded,
            "version": version,
        })
    }

    pub fn undo_step(&mut self, user: &str, id: &str, direction: &str) -> Value {
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let session_id = self.sessions.get(&key).expect("session").id.clone();
        self.ensure_collab(&session_id, &key);
        let outcome = {
            let state = self.collab.get_mut(&session_id).expect("collab");
            let Collab { cells, undo } = state;
            undo.step(user, direction, cells)
        };
        let skipped = skipped_coords(&outcome.skipped);
        if !outcome.ok {
            return json!({
                "ok": false,
                "reason": outcome.reason,
                "applied": [],
                "skipped": skipped,
            });
        }
        let mut writes = Vec::new();
        let mut skipped_cells = skipped;
        for step in &outcome.ops {
            let (ws, row, col) = coord_of(&step.cell);
            let result = self.update_cell(
                user,
                id,
                ws,
                row,
                col,
                step.value.clone(),
                None,
                true,
            );
            if result.get("ok").and_then(Value::as_bool) == Some(true) {
                if let Some(cell) = result.get("cell") {
                    writes.push(cell.clone());
                }
            } else if result.get("code").and_then(Value::as_str) == Some("sheet_write_stale") {
                let mut point = serde_json::Map::new();
                point.insert("ws".to_string(), json!(ws));
                point.insert("row".to_string(), json!(row));
                point.insert("col".to_string(), json!(col));
                skipped_cells.push(Value::Object(point));
            }
        }
        if writes.is_empty() {
            return json!({
                "ok": false,
                "reason": "overwritten",
                "applied": [],
                "skipped": skipped_cells,
            });
        }
        self.metrics.undo += 1;
        let (u, r) = self
            .collab
            .get(&session_id)
            .map(|state| state.undo.depth(user))
            .unwrap_or((0, 0));
        let version = self.sessions.get(&key).expect("session").version;
        json!({
            "ok": true,
            "applied": writes,
            "skipped": skipped_cells,
            "remaining": {"undo": u, "redo": r},
            "version": version,
        })
    }

    pub fn ops_since(&mut self, user: &str, id: &str, since: i64) -> Value {
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let session = self.sessions.get(&key).expect("session");
        let ops: Vec<Value> = session
            .ops
            .iter()
            .filter(|op| op.get("seq").map(numeric).unwrap_or(0) > since)
            .cloned()
            .collect();
        let oldest = session
            .ops
            .first()
            .and_then(|op| op.get("seq"))
            .map(numeric)
            .unwrap_or(0);
        let truncated = since > 0 && since < oldest - 1;
        json!({
            "ok": true,
            "truncated": truncated,
            "version": session.version,
            "ops": ops,
        })
    }

    pub fn version(&mut self, id: &str, user: Option<&str>) -> Value {
        let user = user.unwrap_or("reader");
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"error": error}),
        };
        let version = self.sessions.get(&key).expect("session").version;
        json!({"version": version})
    }

    pub fn load(&mut self, user: &str, id: &str) -> Value {
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"error": error}),
        };
        self.metrics.loads += 1;
        self.sessions.get(&key).expect("session").workbook.clone()
    }

    pub fn scratch(&mut self, user: &str) -> Value {
        let key = self
            .ensure_open(user, "current")
            .expect("scratch session opens");
        self.sessions.get(&key).expect("session").workbook.clone()
    }

    pub fn persist(&mut self, key: &str) {
        let Some(session) = self.sessions.get(key) else {
            return;
        };
        if session.deleted || session.id == "current" {
            return;
        }
        let workbook = session.workbook.clone();
        let version = session.version;
        let ops = session.ops.clone();
        self.store.workbook = workbook;
        self.store.oplog_version = version;
        self.store.ops = ops;
        self.store.writes += 1;
        self.metrics.saves += 1;
        if let Some(session) = self.sessions.get_mut(key) {
            session.dirty = false;
            session.save_count += 1;
        }
    }

    pub fn flush_all(&mut self) {
        let keys: Vec<String> = self
            .sessions
            .iter()
            .filter(|(_, session)| session.dirty)
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            self.persist(&key);
        }
    }

    pub fn save(&mut self, user: &str, id: &str, name: Option<&str>) -> Value {
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        if let Some(name) = name {
            if !name.is_empty() {
                if let Some(session) = self.sessions.get_mut(&key) {
                    if let Some(object) = session.workbook.as_object_mut() {
                        object.insert("name".to_string(), Value::String(name.to_string()));
                    }
                }
            }
        }
        self.persist(&key);
        let session = self.sessions.get(&key).expect("session");
        json!({
            "id": session.workbook.get("id").cloned().unwrap_or(Value::Null),
            "success": true,
            "name": session.workbook.get("name").cloned().unwrap_or(Value::Null),
            "fidelity": "written",
        })
    }

    pub fn close_during_save(&mut self, id: &str) -> Value {
        let key = Self::session_key("", id);
        let key = if self.sessions.contains_key(id) {
            id.to_string()
        } else {
            key
        };
        if !self.sessions.contains_key(&key) {
            return json!({"skipped": true});
        }
        if let Some(session) = self.sessions.get_mut(&key) {
            session.dirty = true;
            session.deleted = true;
        }
        self.persist(&key);
        json!({"skipped": true, "persisted": false, "id": id})
    }

    pub fn dump(&mut self, user: &str, id: &str) -> Value {
        let key = self
            .ensure_open(user, id)
            .expect("dump session opens");
        self.sessions.get(&key).expect("session").workbook.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{require_text, suite};

    #[test]
    fn model_formulae_and_lww_register_match_the_js_fixture() {
        let source = suite("tests/issue_3705_five_editor_model.js");
        for marker in [
            "createCellState",
            "evalFormula",
            "createServer",
            "mergeReplay",
            "undoStep",
            "closeDuringSave",
        ] {
            require_text(&source, marker, "model fixture exports");
        }
        assert_eq!(col_index("A"), 0);
        assert_eq!(col_index("AA"), 26);
        let worksheet = json!({
            "data": {
                "0,0": {"value": "10"},
                "0,1": {"value": "20"},
                "1,0": {"value": "20"}
            }
        });
        assert_eq!(eval_formula("=A1*2", &worksheet), "20");
        assert_eq!(eval_formula("=A1+A2", &worksheet), "30");
        assert_eq!(eval_formula("=C1", &worksheet), "#VALUE!");

        let mut state = CellState::default();
        let low = CellOp {
            id: "alice:1".to_string(),
            actor: "alice".to_string(),
            clock: 1,
            cell: "0:0:0".to_string(),
            value: Some("low".to_string()),
        };
        assert!(state.apply(low.clone()));
        assert!(!state.apply(low.clone()), "equal rank does not dominate");
        let high = CellOp {
            id: "bob:2".to_string(),
            actor: "bob".to_string(),
            clock: 2,
            cell: "0:0:0".to_string(),
            value: Some("high".to_string()),
        };
        assert!(state.apply(high));
        assert_eq!(state.op("0:0:0").map(|op| op.value), Some(Some("high".to_string())));
        assert_eq!(state.max_clock(), 2);
    }
}
