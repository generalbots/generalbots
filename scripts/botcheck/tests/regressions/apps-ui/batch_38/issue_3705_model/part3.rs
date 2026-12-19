use super::*;
use super::part2::{skipped_coords, write_cell};

impl Server {
    pub fn merge_replay(&mut self, user: &str, id: &str, cursor: i64, ops: &[Value]) -> Value {
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let session_id = self.session(&key).id.clone();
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
                let session = self.session_mut(&key);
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
        let version = self.session(&key).version;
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
        let session_id = self.session(&key).id.clone();
        self.ensure_collab(&session_id, &key);
        let outcome = {
            let state = self.collab_mut(&session_id);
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
        let version = self.session(&key).version;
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
        let session = self.session(&key);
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
        let version = self.session(&key).version;
        json!({"version": version})
    }

    pub fn load(&mut self, user: &str, id: &str) -> Value {
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => return json!({"error": error}),
        };
        self.metrics.loads += 1;
        self.session(&key).workbook.clone()
    }

    pub fn scratch(&mut self, user: &str) -> Value {
        let key = match self.ensure_open(user, "current") {
            Ok(key) => key,
            Err(error) => {
                assert!(false, "scratch session opens: {error}");
                return Value::Null;
            }
        };
        self.session(&key).workbook.clone()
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
        let session = self.session(&key);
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
        let key = match self.ensure_open(user, id) {
            Ok(key) => key,
            Err(error) => {
                assert!(false, "dump session opens: {error}");
                return Value::Null;
            }
        };
        self.session(&key).workbook.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    #[test]
    fn model_formulae_and_lww_register_match_the_js_fixture() {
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
