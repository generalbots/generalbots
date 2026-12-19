//! Anchor registry half of the collab-undo model (port of collab-anchors.js).

use super::undo_engine::{Anchor, AnchorPoint, Engine};
use serde_json::{json, Map, Value};

impl Engine {
    pub fn create_anchor(&mut self, space: i64, row: i64, col: i64) -> u64 {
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

    pub fn anchor_at(&mut self, space: i64, row: i64, col: i64) -> u64 {
        let found = self
            .anchors
            .values()
            .find(|anchor| {
                anchor.status == "live"
                    && anchor.space == space
                    && anchor.row == row
                    && anchor.col == col
            })
            .map(|anchor| anchor.id);
        if let Some(id) = found {
            return id;
        }
        self.create_anchor(space, row, col)
    }

    pub fn resolve_anchor(&self, id: u64) -> Option<AnchorPoint> {
        let anchor = self.anchors.get(&id)?;
        if anchor.status != "live" {
            return None;
        }
        Some(AnchorPoint {
            space: anchor.space,
            row: anchor.row,
            col: anchor.col,
        })
    }

    pub fn anchor_status(&self, id: u64) -> Option<&str> {
        self.anchors.get(&id).map(|anchor| anchor.status.as_str())
    }

    pub fn insert_rows(&mut self, space: i64, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        for anchor in self.anchors.values_mut() {
            if anchor.space == space && anchor.status == "live" && anchor.row >= at {
                anchor.row += count;
            }
        }
    }

    pub fn insert_columns(&mut self, space: i64, at: i64, count: i64) {
        if count == 0 {
            return;
        }
        for anchor in self.anchors.values_mut() {
            if anchor.space == space && anchor.status == "live" && anchor.col >= at {
                anchor.col += count;
            }
        }
    }

    pub fn delete_rows(&mut self, space: i64, at: i64, count: i64) {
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

    pub fn delete_columns(&mut self, space: i64, at: i64, count: i64) {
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

    pub fn insert_space(&mut self, at: i64) {
        for anchor in self.anchors.values_mut() {
            if anchor.status != "live" || anchor.space < at {
                continue;
            }
            anchor.space += 1;
        }
    }

    pub fn delete_space(&mut self, at: i64) {
        for anchor in self.anchors.values_mut() {
            if anchor.status != "live" {
                continue;
            }
            if anchor.space == at {
                anchor.status = "orphaned".to_string();
            } else if anchor.space > at {
                anchor.space -= 1;
            }
        }
    }

    pub fn anchor_snapshot(&self) -> Value {
        let mut anchors = Map::new();
        for (id, anchor) in &self.anchors {
            anchors.insert(
                id.to_string(),
                json!({
                    "id": anchor.id,
                    "space": anchor.space,
                    "row": anchor.row,
                    "col": anchor.col,
                    "status": anchor.status,
                }),
            );
        }
        json!({ "next": self.next_anchor, "anchors": Value::Object(anchors) })
    }

    pub fn restore_anchors(&mut self, snapshot: &Value) {
        let anchors = match snapshot.get("anchors").and_then(Value::as_object) {
            Some(map) => map,
            None => return,
        };
        self.anchors.clear();
        for (id_text, entry) in anchors {
            let id = match entry.get("id").and_then(Value::as_u64) {
                Some(value) => value,
                None => match id_text.parse::<u64>() {
                    Ok(value) => value,
                    Err(_) => continue,
                },
            };
            let int_of = |name: &str| -> i64 {
                match entry.get(name).and_then(Value::as_i64) {
                    Some(value) => value,
                    None => 0,
                }
            };
            let status = match entry.get("status").and_then(Value::as_str) {
                Some(text) => text.to_string(),
                None => "live".to_string(),
            };
            self.anchors.insert(
                id,
                Anchor {
                    id,
                    space: int_of("space"),
                    row: int_of("row"),
                    col: int_of("col"),
                    status,
                },
            );
        }
        self.next_anchor = match snapshot.get("next").and_then(Value::as_u64) {
            Some(value) => value,
            None => 1,
        };
    }

    pub fn save_anchors(&mut self, doc_id: &str) -> bool {
        if doc_id.is_empty() {
            return false;
        }
        let snapshot = self.anchor_snapshot();
        let text = match serde_json::to_string(&snapshot) {
            Ok(text) => text,
            Err(_) => return false,
        };
        self.storage
            .insert(format!("gb-undo-anchors:{doc_id}"), text);
        true
    }

    pub fn load_anchors(&mut self, doc_id: &str) -> bool {
        if doc_id.is_empty() {
            return false;
        }
        let key = format!("gb-undo-anchors:{doc_id}");
        let raw = match self.storage.get(&key) {
            Some(raw) => raw.clone(),
            None => return false,
        };
        let value: Value = match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(_) => return false,
        };
        self.restore_anchors(&value);
        true
    }
}
