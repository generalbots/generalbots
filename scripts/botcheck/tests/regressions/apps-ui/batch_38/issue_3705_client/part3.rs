use super::*;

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
    use crate::apps_ui::batch_38::folder_root::issue_3705_harness::fixture;

    #[test]
    fn client_grid_formula_and_anchor_primitives_work() {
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
