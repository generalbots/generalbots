use super::five_editor_client::{
    Client, Conflict, ConflictOutcome, ReplayItem,
};
use super::five_editor_hub::{Delivery, Hub};
use super::five_editor_model::{
    numeric, opt_to_value, Server, Store,
};
use regex::Regex;
use serde_json::{json, Value};

pub struct World {
    pub server: Server,
    pub hub: Hub,
    pub clients: std::collections::BTreeMap<String, Client>,
}

impl World {
    pub fn new(seed: Value) -> Self {
        let store = Store {
            workbook: seed,
            oplog_version: 0,
            ops: Vec::new(),
            writes: 0,
        };
        Self {
            server: Server::new(store),
            hub: Hub::new(),
            clients: std::collections::BTreeMap::new(),
        }
    }

    pub fn add_client(&mut self, id: &str, name: &str, cookie_session: bool) {
        self.clients
            .insert(id.to_string(), Client::new(id, name, cookie_session));
    }

    pub fn client(&self, id: &str) -> &Client {
        match self.clients.get(id) {
            Some(client) => client,
            None => {
                assert!(false, "client exists: {id}");
                loop {}
            }
        }
    }

    pub fn client_mut(&mut self, id: &str) -> &mut Client {
        match self.clients.get_mut(id) {
            Some(client) => client,
            None => {
                assert!(false, "client exists: {id}");
                loop {}
            }
        }
    }

    fn socket_url(client: &Client, sheet_id: &str) -> String {
        if client.cookie_session {
            format!("ws://suite.test/ws/sheet/{sheet_id}")
        } else {
            format!("ws://suite.test/ws/sheet/{sheet_id}?token=test-token")
        }
    }

    pub fn init_client(&mut self, id: &str, saved_id: &str) {
        {
            let client = self.client_mut(id);
            client.doc_id = Some(saved_id.to_string());
            client.grid.sheet_id = Some(saved_id.to_string());
            client.grid.loaded_sheet_id = Some(saved_id.to_string());
        }
        let version = self.server.version(saved_id, Some(id));
        let seq = version.get("version").map(numeric).unwrap_or(0);
        self.client_mut(id).version.reset(saved_id, seq);
        self.connect_client(id);
    }

    fn connect_client(&mut self, id: &str) {
        let (doc_id, url) = {
            let client = self.client_mut(id);
            client.manual_close = false;
            client.terminal = false;
            client.reconnect_attempts = 0;
            let doc_id = client.doc_id_str();
            let url = Self::socket_url(client, &doc_id);
            (doc_id, url)
        };
        self.client_mut(id).last_socket_url = url;
        match self.hub.attach(id, &doc_id) {
            Ok(conn_id) => {
                {
                    let client = self.client_mut(id);
                    client.conn = Some(conn_id);
                    client.connected = true;
                    client.reconnect_attempts = 0;
                    client.terminal = false;
                }
                let msg = json!({
                    "msg_type": "hello",
                    "user_id": id,
                    "user_name": self.client(id).name.clone(),
                    "user_color": "#4ECDC4",
                    "doc_id": doc_id.clone(),
                });
                let deliveries = self.hub.receive(conn_id, msg, &mut self.server);
                self.process_deliveries(deliveries);
                self.on_connected(id);
            }
            Err((code, reason)) => {
                self.close_client(id, None, code, &reason);
            }
        }
    }

    fn on_connected(&mut self, id: &str) {
        let Some(doc_id) = self.client(id).doc_id.clone() else {
            return;
        };
        if self.client(id).version.is_stale(&doc_id) {
            let since = self.client(id).version.cursor(&doc_id);
            let data = self.server.ops_since(id, &doc_id, since);
            if data.get("truncated").and_then(Value::as_bool) == Some(true) {
                let seq = data.get("version").map(numeric).unwrap_or(0);
                self.client_mut(id).version.reset(&doc_id, seq);
            } else {
                let ops = data
                    .get("ops")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for op in &ops {
                    if op.get("kind").and_then(Value::as_str) != Some("cell_update") {
                        let seq = data.get("version").map(numeric).unwrap_or(0);
                        self.client_mut(id).version.reset(&doc_id, seq);
                        break;
                    }
                    let payload = op.get("payload").cloned().unwrap_or_else(|| json!({}));
                    let msg = json!({
                        "row": payload.get("row").cloned().unwrap_or(Value::Null),
                        "col": payload.get("col").cloned().unwrap_or(Value::Null),
                        "worksheet_index": payload.get("worksheet_index").cloned().unwrap_or(Value::Null),
                        "value": payload.get("value").cloned().unwrap_or(Value::Null),
                        "seq": op.get("seq").cloned().unwrap_or(Value::Null),
                        "user_id": op.get("user_id").cloned().unwrap_or(Value::Null),
                    });
                    self.client_mut(id).apply_remote(&doc_id, &msg);
                }
                let version = data.get("version").map(numeric).unwrap_or(0);
                self.client_mut(id).version.observe(&doc_id, version);
                self.client_mut(id).version.clear_stale(&doc_id);
            }
        } else if !self.client(id).version.has_cursor(&doc_id) {
            let version = self.server.version(&doc_id, Some(id));
            let seq = version.get("version").map(numeric).unwrap_or(0);
            self.client_mut(id).version.reset(&doc_id, seq);
        }
        self.client_mut(id).engine.set_online(true);
        self.flush_offline(id);
    }

    fn flush_offline(&mut self, id: &str) {
        let (pending, dropped) = {
            let engine = &self.client(id).engine;
            engine.reconcile()
        };
        if pending.is_empty() && dropped == 0 {
            return;
        }
        let doc_id = self.client(id).doc_id_str();
        let sheet_index = self.client(id).grid.worksheet_index;
        {
            let client = self.client_mut(id);
            client.engine.queue.clear();
            client.engine.superseded = 0;
        }
        for item in &pending {
            let value = item.value.clone();
            self.client_mut(id)
                .grid
                .apply_key(&item.key, value.as_ref());
        }
        let ops: Vec<Value> = pending
            .iter()
            .filter_map(|item: &ReplayItem| {
                let mut parts = item.key.split(',');
                let row = parts.next()?.parse::<i64>().ok()?;
                let col = parts.next()?.parse::<i64>().ok()?;
                Some(json!({
                    "worksheet_index": sheet_index,
                    "row": row,
                    "col": col,
                    "value": opt_to_value(item.value.clone()),
                    "clock": item.clock,
                }))
            })
            .collect();
        if ops.is_empty() {
            return;
        }
        let Some(conn_id) = self.client(id).conn else {
            return;
        };
        let since = self.client(id).version.cursor(&doc_id);
        let msg = json!({
            "msg_type": "offline_replay",
            "since": since,
            "ops": ops,
        });
        let deliveries = self.hub.receive(conn_id, msg, &mut self.server);
        let mut merged: Option<Value> = None;
        let mut rest = Vec::new();
        for delivery in deliveries {
            match &delivery {
                Delivery::Message { conn_id: to, msg, .. }
                    if *to == conn_id && msg.get("msg_type").and_then(Value::as_str) == Some("offline_merged") =>
                {
                    merged = Some(msg.clone());
                }
                _ => rest.push(delivery),
            }
        }
        if let Some(merged) = merged {
            let applied = merged
                .get("applied")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for cell in applied {
                let msg = json!({
                    "row": cell.get("row").cloned().unwrap_or(Value::Null),
                    "col": cell.get("col").cloned().unwrap_or(Value::Null),
                    "worksheet_index": cell.get("worksheet_index").cloned().unwrap_or(Value::Null),
                    "value": cell.get("value").cloned().unwrap_or(Value::Null),
                    "seq": cell.get("seq").cloned().unwrap_or(Value::Null),
                });
                self.client_mut(id).apply_remote(&doc_id, &msg);
            }
            if merged.get("lost").map(numeric).unwrap_or(0) > 0 {
                let version = self.server.version(&doc_id, Some(id));
                let seq = version.get("version").map(numeric).unwrap_or(0);
                self.client_mut(id).version.reset(&doc_id, seq);
            }
        }
        self.process_deliveries(rest);
    }

    fn process_deliveries(&mut self, deliveries: Vec<Delivery>) {
        for delivery in deliveries {
            match delivery {
                Delivery::Message { conn_id, client_id, msg } => {
                    if self.client(&client_id).conn == Some(conn_id) {
                        self.deliver_message(&client_id, msg);
                    }
                }
                Delivery::Close { conn_id, client_id, code, reason } => {
                    let matches = match self.clients.get(&client_id) {
                        Some(client) => client.conn == Some(conn_id),
                        None => false,
                    };
                    if matches {
                        self.close_client(&client_id, Some(conn_id), code, &reason);
                    }
                }
            }
        }
    }
}

#[path = "five_editor_world/part2.rs"]
mod part2;
