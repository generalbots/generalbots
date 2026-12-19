use super::*;

impl World {
    pub(super) fn deliver_message(&mut self, client_id: &str, msg: Value) {
        let Some(msg_type) = msg.get("msg_type").and_then(Value::as_str).map(str::to_string)
        else {
            return;
        };
        match msg_type.as_str() {
            "join" | "leave" | "presence" | "pong" => {
                let user_id = msg.get("user_id").and_then(Value::as_str).map(str::to_string);
                if let Some(user_id) = user_id {
                    if user_id.as_str() != client_id {
                        let client = self.client_mut(client_id);
                        if msg_type == "leave" {
                            client.known_users.remove(&user_id);
                        } else {
                            client.known_users.insert(user_id, msg.clone());
                        }
                    }
                }
            }
            "edit" | "cell_update" | "slide_update" | "plan_update" => {
                let seq = msg.get("seq").filter(|value| value.is_number()).map(numeric);
                let doc_id = self.client(client_id).doc_id.clone();
                let client = self.client_mut(client_id);
                if let Some(seq) = seq {
                    if seq > client.last_seq {
                        client.last_seq = seq;
                    }
                }
                if let Some(doc_id) = doc_id {
                    client.apply_remote(&doc_id, &msg);
                }
            }
            "cell_conflict" => {
                let doc_id = self.client(client_id).doc_id.clone();
                if let Some(doc_id) = doc_id {
                    self.client_mut(client_id).apply_remote(&doc_id, &msg);
                }
            }
            _ => {}
        }
    }

    pub(super) fn is_terminal_close(code: i64, reason: &str) -> bool {
        if code == 1008 {
            return true;
        }
        if code == 1006 {
            let pattern = r"(?i)(?:policy|forbidden|unauthori[sz]ed|not found|denied|reject|\b(?:401|403|404|405)\b)";
            return Regex::new(pattern).map(|re| re.is_match(reason)).unwrap_or(false);
        }
        false
    }

    pub(super) fn schedule_reconnect(&mut self, client_id: &str) {
        let client = self.client_mut(client_id);
        if client.reconnect_timer.is_some() || client.terminal || client.manual_close {
            return;
        }
        if client.reconnect_attempts >= 5 {
            client.terminal = true;
            return;
        }
        let wait = (2000i64 * (1i64 << client.reconnect_attempts)).min(30000);
        client.reconnect_attempts += 1;
        client.reconnect_timer = Some(client.now + wait);
    }

    pub(super) fn close_client(&mut self, client_id: &str, conn_id: Option<usize>, code: i64, reason: &str) {
        let (terminal, manual) = {
            let client = self.client_mut(client_id);
            if let Some(expected) = conn_id {
                if client.conn != Some(expected) {
                    return;
                }
            }
            client.conn = None;
            client.connected = false;
            client.known_users.clear();
            let doc_id = client.doc_id.clone();
            if let Some(doc_id) = doc_id {
                client.version.mark_stale(&doc_id);
            }
            client.engine.set_online(false);
            (
                Self::is_terminal_close(code, reason),
                client.manual_close,
            )
        };
        if manual {
            return;
        }
        if terminal {
            self.client_mut(client_id).terminal = true;
            return;
        }
        self.schedule_reconnect(client_id);
    }

    pub fn disconnect_client(&mut self, client_id: &str) {
        let (conn, doc_id) = {
            let client = self.client_mut(client_id);
            client.manual_close = true;
            client.terminal = false;
            client.reconnect_timer = None;
            let conn = client.conn.take();
            client.connected = false;
            client.known_users.clear();
            let doc_id = client.doc_id.clone();
            if let Some(doc_id) = doc_id.as_deref() {
                client.version.mark_stale(doc_id);
            }
            client.engine.set_online(false);
            (conn, doc_id)
        };
        let _ = doc_id;
        if let Some(conn_id) = conn {
            self.hub.detach(conn_id);
        }
    }

    pub fn block_client(&mut self, client_id: &str, flag: bool) {
        self.hub.block(client_id, flag);
    }

    pub fn drop_client(&mut self, client_id: &str, code: i64, reason: &str) {
        let deliveries = self.hub.drop_client(client_id, Some(code), Some(reason));
        self.process_deliveries(deliveries);
    }

    pub fn advance(&mut self, client_id: &str, ms: i64) {
        let target = self.client(client_id).now + ms;
        loop {
            let next = self.client(client_id).reconnect_timer;
            match next {
                Some(at) if at <= target => {
                    {
                        let client = self.client_mut(client_id);
                        client.now = at;
                        client.reconnect_timer = None;
                    }
                    self.attempt_reconnect(client_id);
                }
                _ => break,
            }
        }
        self.client_mut(client_id).now = target;
    }

    pub(super) fn attempt_reconnect(&mut self, client_id: &str) {
        let (doc_id, url) = {
            let client = self.client(client_id);
            let doc_id = client.doc_id_str();
            (doc_id.clone(), Self::socket_url(client, &doc_id))
        };
        self.client_mut(client_id).last_socket_url = url;
        match self.hub.attach(client_id, &doc_id) {
            Ok(conn_id) => {
                {
                    let client = self.client_mut(client_id);
                    client.conn = Some(conn_id);
                    client.connected = true;
                    client.reconnect_attempts = 0;
                    client.terminal = false;
                }
                let msg = json!({
                    "msg_type": "hello",
                    "user_id": client_id,
                    "user_name": self.client(client_id).name.clone(),
                    "user_color": "#4ECDC4",
                    "doc_id": doc_id.clone(),
                });
                let deliveries = self.hub.receive(conn_id, msg, &mut self.server);
                self.process_deliveries(deliveries);
                self.on_connected(client_id);
            }
            Err((code, reason)) => {
                self.close_client(client_id, None, code, &reason);
            }
        }
    }

    pub fn restart(&mut self) {
        let deliveries = self.hub.drop_all();
        self.process_deliveries(deliveries);
        let store = self.server.store.clone();
        self.server = Server::new(store);
    }

    pub fn reload(&mut self, client_id: &str) -> Value {
        let doc_id = self.client(client_id).doc_id_str();
        self.server.load(client_id, &doc_id)
    }

    pub fn write(
        &mut self,
        client_id: &str,
        row: i64,
        col: i64,
        value: Option<String>,
        no_undo: bool,
    ) -> Value {
        let doc_id = self.client(client_id).doc_id_str();
        let ws = self.client(client_id).grid.worksheet_index;
        let key = format!("{row},{col}");
        let before = self.client(client_id).cell_text(row, col);
        let (has_cursor, cursor) = {
            let version = &self.client(client_id).version;
            (
                version.has_cursor(&doc_id),
                version.cursor(&doc_id),
            )
        };
        let result = self.server.update_cell(
            client_id,
            &doc_id,
            ws,
            row,
            col,
            value.clone(),
            if has_cursor { Some(cursor) } else { None },
            false,
        );
        if result.get("ok").and_then(Value::as_bool) == Some(true) {
            let seq = result.get("seq").filter(|item| item.is_number()).map(numeric);
            {
                let client = self.client_mut(client_id);
                client.grid.apply_key(&key, value.as_ref());
                if let Some(seq) = seq {
                    client.version.observe(&doc_id, seq);
                    client.version.mark_applied(&doc_id, &key, seq);
                }
                if !no_undo {
                    client
                        .engine
                        .note_local(&key, Some(before), value.clone());
                }
            }
            let event = result.get("event").cloned().unwrap_or_else(|| json!({}));
            let mut deliveries = Vec::new();
            self.hub.broadcast(event, None, &mut deliveries);
            self.process_deliveries(deliveries);
            return result;
        }
        if result.get("code").and_then(Value::as_str) == Some("sheet_write_stale") {
            if let Some(conflict) = result.get("conflict").cloned() {
                let wrapped = json!({
                    "ok": false,
                    "stale": true,
                    "code": "sheet_write_stale",
                    "conflict": conflict.clone(),
                });
                self.client_mut(client_id).conflict = Some(Conflict {
                    key,
                    mine: value,
                    conflict,
                });
                return wrapped;
            }
        }
        result
    }

    pub fn click_conflict(&mut self, client_id: &str, label: &str) -> Option<ConflictOutcome> {
        if !matches!(label, "Take theirs" | "Keep mine" | "Merge both") {
            return None;
        }
        let conflict = self.client(client_id).conflict.clone()?;
        let doc_id = self.client(client_id).doc_id_str();
        let key = conflict.key.clone();
        let mut parts = key.split(',');
        let row = parts.next().and_then(|value| value.parse::<i64>().ok())?;
        let col = parts.next().and_then(|value| value.parse::<i64>().ok())?;
        if let Some(seq) = conflict.conflict.get("current_seq").filter(|value| value.is_number()).map(numeric) {
            let client = self.client_mut(client_id);
            client.version.mark_applied(&doc_id, &key, seq);
            client.version.observe(&doc_id, seq);
        }
        self.client_mut(client_id).conflict = None;
        let theirs = conflict
            .conflict
            .get("current_value")
            .and_then(|value| match value {
                Value::Null => None,
                Value::String(text) => Some(text.clone()),
                other => Some(other.to_string()),
            })
            .unwrap_or_default();
        let mine = conflict.mine.unwrap_or_default();
        if label == "Take theirs" {
            let taken = theirs.clone();
            self.client_mut(client_id)
                .grid
                .apply_key(&key, Some(&taken));
            return Some(ConflictOutcome {
                kind: "take".to_string(),
                value: Some(theirs),
                result: None,
            });
        }
        let merged = if label == "Merge both" {
            if !mine.is_empty() && !theirs.is_empty() {
                format!("{mine}\n{theirs}")
            } else if !mine.is_empty() {
                mine.clone()
            } else {
                theirs.clone()
            }
        } else {
            mine.clone()
        };
        self.client_mut(client_id)
            .grid
            .apply_key(&key, Some(&merged));
        let result = self.write(client_id, row, col, Some(merged.clone()), false);
        Some(ConflictOutcome {
            kind: if label == "Merge both" {
                "merge".to_string()
            } else {
                "keep".to_string()
            },
            value: Some(merged),
            result: Some(result),
        })
    }

    pub fn undo(&mut self, client_id: &str) -> Value {
        let connected = self.client(client_id).connected;
        let conn_id = self.client(client_id).conn;
        if !connected || conn_id.is_none() {
            return json!({"ok": false, "reason": "empty"});
        }
        let Some(conn_id) = conn_id else {
            return json!({"ok": false, "reason": "empty"});
        };
        let msg = json!({
            "msg_type": "undo",
            "user_id": client_id,
            "user_name": client_id,
        });
        let deliveries = self.hub.receive(conn_id, msg, &mut self.server);
        let mut result_message: Option<Value> = None;
        let mut rest = Vec::new();
        for delivery in deliveries {
            match &delivery {
                Delivery::Message { conn_id: to, msg, .. }
                    if *to == conn_id
                        && matches!(
                            msg.get("msg_type").and_then(Value::as_str),
                            Some("undo_ack") | Some("undo_refused")
                        ) =>
                {
                    result_message = Some(msg.clone());
                }
                _ => rest.push(delivery),
            }
        }
        if let Some(message) = &result_message {
            let ack = message.get("msg_type").and_then(Value::as_str) == Some("undo_ack");
            if ack {
                let doc_id = self.client(client_id).doc_id_str();
                let applied = message
                    .get("applied")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for cell in applied {
                    let synthetic = json!({
                        "row": cell.get("row").cloned().unwrap_or(Value::Null),
                        "col": cell.get("col").cloned().unwrap_or(Value::Null),
                        "worksheet_index": cell.get("worksheet_index").cloned().unwrap_or(Value::Null),
                        "value": cell.get("value").cloned().unwrap_or(Value::Null),
                        "seq": cell.get("seq").cloned().unwrap_or(Value::Null),
                        "user_id": client_id,
                    });
                    self.client_mut(client_id)
                        .apply_remote(&doc_id, &synthetic);
                }
            }
            self.client_mut(client_id).engine.history_pop(client_id, ack);
        }
        self.process_deliveries(rest);
        result_message.unwrap_or_else(|| json!({"ok": false, "reason": "offline"}))
    }

    pub fn offline_edit(&mut self, client_id: &str, row: i64, col: i64, value: &str) {
        let key = format!("{row},{col}");
        let client = self.client_mut(client_id);
        let before = client.cell_text(row, col);
        client.grid.apply_key(&key, Some(&value.to_string()));
        client.engine.set_online(false);
        client
            .engine
            .note_local(&key, Some(before), Some(value.to_string()));
    }
}
