use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct SheetCall {
    pub url: String,
    pub body: Value,
}

#[derive(Clone, Debug)]
struct PendingWrite {
    url: String,
    body: Value,
    acknowledged: bool,
}

pub struct SheetsHarness {
    pub calls: Vec<SheetCall>,
    pending_writes: HashMap<String, Vec<PendingWrite>>,
    revisions: HashSet<String>,
    pub sheet_name: String,
    pub title_modified: bool,
    pub initial_id: String,
    pub notified: Vec<(String, bool)>,
    pub saves: usize,
}

impl SheetsHarness {
    pub fn new() -> Self {
        Self {
            calls: Vec::new(),
            pending_writes: HashMap::new(),
            revisions: HashSet::new(),
            sheet_name: "Budget".to_string(),
            title_modified: false,
            initial_id: "budget".to_string(),
            notified: Vec::new(),
            saves: 0,
        }
    }
    pub fn format(&mut self, body: Value) {
        let sheet_id = match body.get("sheet_id").and_then(Value::as_str) {
            Some(sheet_id) => sheet_id.to_string(),
            None => return,
        };
        self.pending_writes
            .entry(sheet_id)
            .or_default()
            .push(PendingWrite {
                url: "/api/sheet/format".to_string(),
                body,
                acknowledged: true,
            });
    }
    pub fn pending_writes_for(&self, id: &str) -> usize {
        self.pending_writes.get(id).map(Vec::len).unwrap_or(0)
    }
    fn flush_writes(&mut self, id: &str) -> bool {
        while let Some(pending) = self.pending_writes.remove(id) {
            let mut all_acknowledged = true;
            for write in pending {
                self.calls.push(SheetCall {
                    url: write.url,
                    body: write.body,
                });
                if write.acknowledged {
                    self.revisions.insert(id.to_string());
                } else {
                    all_acknowledged = false;
                }
            }
            if !all_acknowledged {
                return false;
            }
        }
        true
    }
    fn live_sheet_id(&self) -> String {
        if self.initial_id.is_empty() || self.initial_id == "current" {
            String::new()
        } else {
            self.initial_id.clone()
        }
    }
    pub fn save_sheet(&mut self) -> bool {
        let id = self.live_sheet_id();
        if id.is_empty() {
            self.notified
                .push(("Not saved: missing document id".to_string(), true));
            return false;
        }
        if !self.flush_writes(&id) {
            self.notified.push((
                "An edit was not saved. Review the affected cells.".to_string(),
                true,
            ));
            return false;
        }
        let payload = json!({
            "name": self.sheet_name,
            "action": "save",
            "id": id,
        });
        self.calls.push(SheetCall {
            url: "/api/sheet/save".to_string(),
            body: payload,
        });
        self.saves += 1;
        self.revisions.remove(&id);
        self.title_modified = false;
        true
    }
    pub fn gb_before_close(&mut self) -> bool {
        let id = self.live_sheet_id();
        let has_pending = self.pending_writes_for(&id) > 0;
        let has_revisions = self.revisions.contains(&id);
        if !has_pending && !has_revisions && !self.title_modified {
            return true;
        }
        match self.save_sheet() {
            true => true,
            false => false,
        }
    }
    pub fn call_urls(&self) -> Vec<String> {
        self.calls.iter().map(|call| call.url.clone()).collect()
    }
}

impl Default for SheetsHarness {
    fn default() -> Self {
        Self::new()
    }
}
