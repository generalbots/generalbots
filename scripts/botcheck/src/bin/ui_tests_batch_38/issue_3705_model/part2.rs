use super::*;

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

pub(super) fn write_cell(workbook: &mut Value, ws: usize, row: i64, col: i64, value: Option<String>) {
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
    let Some(worksheet) = worksheet.as_object_mut() else {
        return;
    };
    let data = worksheet
        .entry("data".to_string())
        .or_insert_with(|| json!({}));
    let Some(map) = data.as_object_mut() else {
        return;
    };
    let entry = map.entry(key).or_insert_with(|| json!({}));
    let Some(cell) = entry.as_object_mut() else {
        return;
    };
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

pub(super) fn can_edit(workbook: &Value, user: &str) -> bool {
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

pub(super) fn stale_result(winner: Option<&CellOp>, base: i64) -> Value {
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

pub(super) fn skipped_coords(skipped: &[String]) -> Vec<Value> {
    skipped
        .iter()
        .map(|cell| {
            let (ws, row, col) = coord_of(cell);
            json!({"ws": ws, "row": row, "col": col})
        })
        .collect()
}

impl Server {
    pub(super) fn session(&self, key: &str) -> &Session {
        match self.sessions.get(key) {
            Some(session) => session,
            None => {
                assert!(false, "session {key} exists");
                loop {}
            }
        }
    }

    pub(super) fn session_mut(&mut self, key: &str) -> &mut Session {
        match self.sessions.get_mut(key) {
            Some(session) => session,
            None => {
                assert!(false, "session {key} exists");
                loop {}
            }
        }
    }

    pub(super) fn collab_mut(&mut self, session_id: &str) -> &mut Collab {
        match self.collab.get_mut(session_id) {
            Some(state) => state,
            None => {
                assert!(false, "collab {session_id} exists");
                loop {}
            }
        }
    }

    pub fn new(store: Store) -> Self {
        Self {
            store,
            metrics: Metrics::default(),
            sessions: BTreeMap::new(),
            collab: BTreeMap::new(),
        }
    }

    pub(super) fn session_key(user: &str, id: &str) -> String {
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

    pub(super) fn ensure_collab(&mut self, session_id: &str, session_key: &str) {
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

    pub(super) fn log_op(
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
            let session = self.session(&key);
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
            let session = self.session_mut(&key);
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
}
