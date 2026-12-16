use super::issue_3705_model::{numeric, value_to_opt, Server};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Connection {
    pub id: usize,
    pub client_id: String,
    pub sheet_id: String,
    pub ready: bool,
}

#[derive(Clone, Debug, Default)]
pub struct HubMetrics {
    pub joins: usize,
    pub edits: usize,
    pub conflicts: usize,
    pub replays: usize,
    pub undos: usize,
}

#[derive(Clone, Debug)]
pub enum Delivery {
    Message {
        conn_id: usize,
        client_id: String,
        msg: Value,
    },
    Close {
        conn_id: usize,
        client_id: String,
        code: i64,
        reason: String,
    },
}

pub struct Hub {
    pub connections: BTreeMap<usize, Connection>,
    pub blocked: BTreeSet<String>,
    pub metrics: HubMetrics,
    pub next_id: usize,
}

impl Hub {
    pub fn new() -> Self {
        Self {
            connections: BTreeMap::new(),
            blocked: BTreeSet::new(),
            metrics: HubMetrics::default(),
            next_id: 1,
        }
    }

    pub fn block(&mut self, client_id: &str, flag: bool) {
        if flag {
            self.blocked.insert(client_id.to_string());
        } else {
            self.blocked.remove(client_id);
        }
    }

    pub fn attach(&mut self, client_id: &str, sheet_id: &str) -> Result<usize, (i64, String)> {
        if self.blocked.contains(client_id) {
            return Err((1006, "server restart".to_string()));
        }
        let id = self.next_id;
        self.next_id += 1;
        self.connections.insert(
            id,
            Connection {
                id,
                client_id: client_id.to_string(),
                sheet_id: sheet_id.to_string(),
                ready: true,
            },
        );
        Ok(id)
    }

    pub fn detach(&mut self, conn_id: usize) {
        self.connections.remove(&conn_id);
    }

    pub fn connections_for(&self, client_id: &str) -> Vec<usize> {
        self.connections
            .values()
            .filter(|conn| conn.client_id == client_id)
            .map(|conn| conn.id)
            .collect()
    }

    fn send_to(&self, conn_id: usize, msg: Value, out: &mut Vec<Delivery>) {
        if let Some(target) = self.connections.get(&conn_id) {
            out.push(Delivery::Message {
                conn_id: target.id,
                client_id: target.client_id.clone(),
                msg,
            });
        }
    }

    pub fn broadcast(&self, msg: Value, except: Option<usize>, out: &mut Vec<Delivery>) {
        let sheet_id = msg.get("sheet_id").and_then(Value::as_str).unwrap_or("");
        for conn in self.connections.values() {
            if Some(conn.id) == except || !conn.ready || conn.sheet_id != sheet_id {
                continue;
            }
            out.push(Delivery::Message {
                conn_id: conn.id,
                client_id: conn.client_id.clone(),
                msg: msg.clone(),
            });
        }
    }

    pub fn receive(&mut self, conn_id: usize, mut msg: Value, server: &mut Server) -> Vec<Delivery> {
        let Some(conn) = self.connections.get(&conn_id).cloned() else {
            return Vec::new();
        };
        if !msg.is_object() {
            return Vec::new();
        }
        let Some(msg_type) = msg.get("msg_type").and_then(Value::as_str).map(str::to_string)
        else {
            return Vec::new();
        };
        if let Some(object) = msg.as_object_mut() {
            object.insert("user_id".to_string(), Value::String(conn.client_id.clone()));
            object.insert(
                "user_name".to_string(),
                Value::String(conn.client_id.clone()),
            );
        }
        let id = conn.sheet_id.clone();
        let client_id = conn.client_id.clone();
        let mut out = Vec::new();
        match msg_type.as_str() {
            "hello" => {
                self.metrics.joins += 1;
                let peer = json!({
                    "msg_type": "join",
                    "sheet_id": id,
                    "user_id": client_id,
                    "user_name": client_id,
                    "user_color": "#4ECDC4",
                });
                let others: Vec<Connection> = self.connections.values().cloned().collect();
                for other in others {
                    if other.id == conn_id || !other.ready || other.sheet_id != id {
                        continue;
                    }
                    self.send_to(other.id, peer.clone(), &mut out);
                    self.send_to(
                        conn_id,
                        json!({
                            "msg_type": "join",
                            "sheet_id": id,
                            "user_id": other.client_id,
                            "user_name": other.client_id,
                            "user_color": "#45B7D1",
                        }),
                        &mut out,
                    );
                }
                self.send_to(conn_id, json!({"msg_type": "pong"}), &mut out);
            }
            "ping" => {
                self.send_to(conn_id, json!({"msg_type": "pong"}), &mut out);
            }
            "cursor" | "selection" | "typing_start" | "typing_stop" => {
                if let Some(object) = msg.as_object_mut() {
                    object.insert("sheet_id".to_string(), Value::String(id));
                }
                self.broadcast(msg, Some(conn_id), &mut out);
            }
            "edit" => {
                self.metrics.edits += 1;
                let ws = msg.get("worksheet_index").map(numeric).unwrap_or(0) as usize;
                let row = msg.get("row").map(numeric).unwrap_or(0);
                let col = msg.get("col").map(numeric).unwrap_or(0);
                let value = value_to_opt(msg.get("value"));
                let base = msg.get("seq").filter(|value| !value.is_null()).map(numeric);
                let result = server.update_cell(
                    &client_id,
                    &id,
                    ws,
                    row,
                    col,
                    value,
                    base,
                    false,
                );
                if result.get("ok").and_then(Value::as_bool) == Some(true) {
                    let mut event = result.get("event").cloned().unwrap_or_else(|| json!({}));
                    if let Some(object) = event.as_object_mut() {
                        object.insert("sheet_id".to_string(), Value::String(id.clone()));
                    }
                    self.broadcast(event, None, &mut out);
                } else if let Some(conflict) = result.get("conflict") {
                    self.metrics.conflicts += 1;
                    self.send_to(
                        conn_id,
                        json!({
                            "msg_type": "cell_conflict",
                            "sheet_id": id,
                            "row": msg.get("row").cloned().unwrap_or(Value::Null),
                            "col": msg.get("col").cloned().unwrap_or(Value::Null),
                            "value": conflict.get("current_value").cloned().unwrap_or(Value::Null),
                            "seq": conflict.get("current_seq").cloned().unwrap_or(Value::Null),
                            "user_id": client_id,
                        }),
                        &mut out,
                    );
                }
            }
            "undo" | "redo" => {
                self.metrics.undos += 1;
                let result = server.undo_step(&client_id, &id, &msg_type);
                if result.get("ok").and_then(Value::as_bool) == Some(true) {
                    let applied = result
                        .get("applied")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let skipped_len = result
                        .get("skipped")
                        .and_then(Value::as_array)
                        .map(|items| items.len())
                        .unwrap_or(0);
                    self.send_to(
                        conn_id,
                        json!({
                            "msg_type": "undo_ack",
                            "applied": applied,
                            "skipped": skipped_len,
                            "remaining": result.get("remaining").cloned().unwrap_or(Value::Null),
                            "version": result.get("version").cloned().unwrap_or(Value::Null),
                        }),
                        &mut out,
                    );
                    for cell in &applied {
                        self.broadcast(
                            json!({
                                "msg_type": "cell_update",
                                "sheet_id": id,
                                "user_id": client_id,
                                "row": cell.get("row").cloned().unwrap_or(Value::Null),
                                "col": cell.get("col").cloned().unwrap_or(Value::Null),
                                "worksheet_index": cell.get("worksheet_index").cloned().unwrap_or(Value::Null),
                                "value": cell.get("value").cloned().unwrap_or(Value::Null),
                                "seq": cell.get("seq").cloned().unwrap_or(Value::Null),
                            }),
                            None,
                            &mut out,
                        );
                    }
                } else {
                    self.send_to(
                        conn_id,
                        json!({
                            "msg_type": "undo_refused",
                            "reason": result.get("reason").cloned().unwrap_or(Value::Null),
                            "applied": [],
                        }),
                        &mut out,
                    );
                }
            }
            "offline_replay" => {
                self.metrics.replays += 1;
                let since = msg.get("since").map(numeric).unwrap_or(0);
                let ops = msg
                    .get("ops")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let result = server.merge_replay(&client_id, &id, since, &ops);
                let applied = result
                    .get("applied")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                self.send_to(
                    conn_id,
                    json!({
                        "msg_type": "offline_merged",
                        "applied": applied,
                        "lost": result.get("lost").cloned().unwrap_or(Value::Null),
                        "superseded": result.get("superseded").cloned().unwrap_or(Value::Null),
                        "version": result.get("version").cloned().unwrap_or(Value::Null),
                    }),
                    &mut out,
                );
                for cell in &applied {
                    self.broadcast(
                        json!({
                            "msg_type": "cell_update",
                            "sheet_id": id,
                            "user_id": client_id,
                            "row": cell.get("row").cloned().unwrap_or(Value::Null),
                            "col": cell.get("col").cloned().unwrap_or(Value::Null),
                            "worksheet_index": cell.get("worksheet_index").cloned().unwrap_or(Value::Null),
                            "value": cell.get("value").cloned().unwrap_or(Value::Null),
                            "seq": cell.get("seq").cloned().unwrap_or(Value::Null),
                        }),
                        None,
                        &mut out,
                    );
                }
            }
            _ => {}
        }
        out
    }

    pub fn drop_client(&mut self, client_id: &str, code: Option<i64>, reason: Option<&str>) -> Vec<Delivery> {
        let ids: Vec<usize> = self
            .connections
            .values()
            .filter(|conn| conn.client_id == client_id)
            .map(|conn| conn.id)
            .collect();
        let mut out = Vec::new();
        for id in ids {
            if let Some(mut conn) = self.connections.remove(&id) {
                conn.ready = false;
                out.push(Delivery::Close {
                    conn_id: id,
                    client_id: conn.client_id,
                    code: code.unwrap_or(1006),
                    reason: reason.unwrap_or("").to_string(),
                });
            }
        }
        out
    }

    pub fn drop_all(&mut self) -> Vec<Delivery> {
        let mut out = Vec::new();
        let keys: Vec<usize> = self.connections.keys().copied().collect();
        for id in keys {
            if let Some(mut conn) = self.connections.remove(&id) {
                conn.ready = false;
                out.push(Delivery::Close {
                    conn_id: id,
                    client_id: conn.client_id,
                    code: 1006,
                    reason: "server restart".to_string(),
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::issue_3705_harness::fixture;
    use crate::issue_3705_model::{Server, Store};
    use crate::support::require_text;

    #[test]
    fn hub_routes_hello_presence_edits_and_blocked_attach() {
        let source = crate::support::suite("tests/issue_3705_five_editor_hub.js");
        for marker in ["createHub", "createEnvironment", "/api/sheet/cell", "offline_replay", "dropAll"] {
            require_text(&source, marker, "hub exports and routes");
        }
        let store = Store {
            workbook: fixture(),
            oplog_version: 0,
            ops: Vec::new(),
            writes: 0,
        };
        let mut server = Server::new(store);
        let mut hub = Hub::new();
        let a = hub.attach("alice-3705", "wb-3705-five-editors").expect("attach alice");
        let b = hub.attach("bob-3705", "wb-3705-five-editors").expect("attach bob");
        let out = hub.receive(a, json!({"msg_type": "hello"}), &mut server);
        assert!(out.iter().any(|item| matches!(item, Delivery::Message { msg, .. } if msg["msg_type"] == "pong")));
        let out = hub.receive(b, json!({"msg_type": "hello"}), &mut server);
        let joins: Vec<Value> = out
            .iter()
            .filter_map(|item| match item {
                Delivery::Message { msg, .. } if msg["msg_type"] == "join" => Some(msg.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(joins.len(), 2, "bob joins and sees alice");
        assert_eq!(hub.metrics.joins, 2);

        let out = hub.receive(
            a,
            json!({
                "msg_type": "edit",
                "worksheet_index": 0,
                "row": 0,
                "col": 0,
                "value": "7"
            }),
            &mut server,
        );
        let updates: Vec<&Delivery> = out
            .iter()
            .filter(|item| matches!(item, Delivery::Message { msg, .. } if msg["msg_type"] == "cell_update"))
            .collect();
        assert_eq!(updates.len(), 2, "edit broadcasts to both connections");
        hub.block("erin-3705", true);
        assert_eq!(
            hub.attach("erin-3705", "wb-3705-five-editors"),
            Err((1006, "server restart".to_string()))
        );
        let closed = hub.drop_all();
        assert_eq!(closed.len(), 2);
    }
}
