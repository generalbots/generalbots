use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::support::{require_text, suite};

#[derive(Clone, Debug)]
struct Cell {
    value: String,
}

#[derive(Clone, Debug)]
struct InstanceMeta {
    window_id: String,
    sheet_id: String,
    connected: bool,
    worksheet_index: usize,
}

#[derive(Clone, Debug)]
struct Owner {
    instance_id: String,
    window_id: String,
    sheet_id: String,
    worksheet_index: usize,
}

pub struct ReplaceRequest {
    pub ref_name: String,
    pub value: String,
    pub context: String,
}

#[derive(Clone, Debug)]
struct Change {
    key: String,
    after: String,
}

pub struct UndoState {
    pub before: u32,
    pub recorded: u32,
    pub cancelled: u32,
}

impl UndoState {
    fn new() -> Self {
        Self {
            before: 0,
            recorded: 0,
            cancelled: 0,
        }
    }
}

pub struct SheetEnv {
    active: String,
    instances: BTreeMap<String, InstanceMeta>,
    registry: BTreeMap<String, String>,
    grids: BTreeMap<String, BTreeMap<String, Cell>>,
    query: String,
    replacement: String,
    owner: Option<Owner>,
    changes: Vec<Change>,
    resolutions: Vec<Option<bool>>,
    pub requests: Vec<ReplaceRequest>,
    pub undo: UndoState,
    last_result: Option<bool>,
}

fn parse_key(key: &str) -> Option<(usize, usize)> {
    let mut parts = key.split(',');
    let row = parts.next()?.parse::<usize>().ok()?;
    let col = parts.next()?.parse::<usize>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((row, col))
}

fn ref_of(row: usize, col: usize) -> String {
    let mut n = col + 1;
    let mut letters = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        if let Some(ch) = char::from_u32(65 + rem as u32) {
            letters.insert(0, ch);
        }
        n = (n - 1) / 26;
    }
    format!("{letters}{}", row + 1)
}

impl SheetEnv {
    fn boot(a_cells: &[(&str, &str)], b_cells: &[(&str, &str)]) -> Self {
        let mut grids = BTreeMap::new();
        let mut grid_a = BTreeMap::new();
        for (key, value) in a_cells {
            grid_a.insert((*key).to_string(), Cell { value: (*value).to_string() });
        }
        let mut grid_b = BTreeMap::new();
        for (key, value) in b_cells {
            grid_b.insert((*key).to_string(), Cell { value: (*value).to_string() });
        }
        grids.insert("sheet-a".to_string(), grid_a);
        grids.insert("sheet-b".to_string(), grid_b);
        let mut instances = BTreeMap::new();
        instances.insert(
            "sheet-a".to_string(),
            InstanceMeta {
                window_id: "sheet-a".to_string(),
                sheet_id: "sheet-a".to_string(),
                connected: true,
                worksheet_index: 0,
            },
        );
        instances.insert(
            "sheet-b".to_string(),
            InstanceMeta {
                window_id: "sheet-b".to_string(),
                sheet_id: "sheet-b".to_string(),
                connected: true,
                worksheet_index: 0,
            },
        );
        let mut registry = BTreeMap::new();
        registry.insert("sheet-a".to_string(), "sheet-a".to_string());
        registry.insert("sheet-b".to_string(), "sheet-b".to_string());
        Self {
            active: "sheet-a".to_string(),
            instances,
            registry,
            grids,
            query: "Blue".to_string(),
            replacement: "Green".to_string(),
            owner: None,
            changes: Vec::new(),
            resolutions: Vec::new(),
            requests: Vec::new(),
            undo: UndoState::new(),
            last_result: None,
        }
    }

    fn capture_owner(&self) -> Option<Owner> {
        let active = self.active.clone();
        let meta = self.instances.get(&active)?;
        Some(Owner {
            instance_id: active,
            window_id: meta.window_id.clone(),
            sheet_id: meta.sheet_id.clone(),
            worksheet_index: meta.worksheet_index,
        })
    }

    fn owner_live(&self, owner: &Owner) -> bool {
        if let Some(registered) = self.registry.get(&owner.window_id) {
            if registered != &owner.instance_id {
                return false;
            }
        }
        let meta = match self.instances.get(&owner.instance_id) {
            Some(value) => value,
            None => return false,
        };
        if !meta.connected {
            return false;
        }
        if meta.window_id != owner.window_id
            || meta.sheet_id != owner.sheet_id
            || meta.worksheet_index != owner.worksheet_index
        {
            return false;
        }
        self.grids.contains_key(&owner.instance_id)
    }

    fn collect(&self, owner: &Owner) -> Vec<(String, String, String)> {
        let grid = match self.grids.get(&owner.instance_id) {
            Some(value) => value,
            None => return Vec::new(),
        };
        let query_lower = self.query.to_lowercase();
        let mut keys: Vec<(usize, usize, String)> = grid
            .keys()
            .filter_map(|key| parse_key(key).map(|(row, col)| (row, col, key.clone())))
            .collect();
        keys.sort();
        let mut matches = Vec::new();
        for (row, col, key) in keys {
            let cell = match grid.get(&key) {
                Some(value) => value,
                None => continue,
            };
            let text = cell.value.clone();
            if text.is_empty() || !text.to_lowercase().contains(&query_lower) {
                continue;
            }
            let after = text.replace(&self.query, &self.replacement);
            matches.push((key, ref_of(row, col), after));
        }
        matches
    }

    pub fn replace_all(&mut self) {
        self.requests.clear();
        self.resolutions.clear();
        self.changes.clear();
        self.last_result = None;
        let owner = match self.capture_owner() {
            Some(value) => value,
            None => {
                self.last_result = Some(false);
                return;
            }
        };
        let matches = self.collect(&owner);
        if matches.is_empty() {
            self.last_result = Some(false);
            return;
        }
        self.undo.before += 1;
        for (key, ref_name, after) in &matches {
            self.changes.push(Change {
                key: key.clone(),
                after: after.clone(),
            });
            self.requests.push(ReplaceRequest {
                ref_name: ref_name.clone(),
                value: self.replacement.clone(),
                context: owner.instance_id.clone(),
            });
            self.resolutions.push(None);
        }
        self.owner = Some(owner);
    }

    fn apply_local(&mut self, change: &Change, owner: &Owner) {
        if !self.owner_live(owner) {
            return;
        }
        if let Some(grid) = self.grids.get_mut(&owner.instance_id) {
            let entry = grid
                .entry(change.key.clone())
                .or_insert_with(|| Cell {
                    value: String::new(),
                });
            entry.value = change.after.clone();
        }
    }

    fn all_resolved(&self) -> bool {
        !self.resolutions.is_empty() && self.resolutions.iter().all(|item| item.is_some())
    }

    fn finalize(&mut self) {
        let owner = match self.owner.clone() {
            Some(value) => value,
            None => return,
        };
        let changes = self.changes.clone();
        let resolutions = self.resolutions.clone();
        let mut committed = 0usize;
        let mut rejected = 0usize;
        let mut pending = 0usize;
        for (index, change) in changes.iter().enumerate() {
            match resolutions.get(index).copied().flatten() {
                Some(true) => {
                    self.apply_local(change, &owner);
                    committed += 1;
                }
                Some(false) => rejected += 1,
                None => pending += 1,
            }
        }
        let still_owner = self.active == owner.instance_id && self.owner_live(&owner);
        if still_owner && committed > 0 {
            self.undo.recorded += 1;
        } else {
            self.undo.cancelled += 1;
        }
        self.last_result = Some(committed > 0 && rejected == 0 && pending == 0);
    }

    pub fn resolve_all(&mut self) {
        for index in 0..self.resolutions.len() {
            if let Some(slot) = self.resolutions.get_mut(index) {
                *slot = Some(true);
            }
        }
        if self.all_resolved() {
            self.finalize();
        }
    }

    pub fn resolve_index(&mut self, index: usize, success: bool) {
        if let Some(slot) = self.resolutions.get_mut(index) {
            *slot = Some(success);
        }
        if self.all_resolved() {
            self.finalize();
        }
    }

    pub fn switch_to_b(&mut self) {
        self.active = "sheet-b".to_string();
    }

    pub fn close_a(&mut self) {
        if let Some(meta) = self.instances.get_mut("sheet-a") {
            meta.connected = false;
        }
        self.registry.remove("sheet-a");
        self.active = "sheet-b".to_string();
    }

    pub fn cell_value(&self, grid_id: &str, key: &str) -> Option<&str> {
        self.grids
            .get(grid_id)
            .and_then(|grid| grid.get(key))
            .map(|cell| cell.value.as_str())
    }

    fn bytes(&self, grid_id: &str) -> String {
        let mut out: BTreeMap<String, Value> = BTreeMap::new();
        if let Some(grid) = self.grids.get(grid_id) {
            for (key, cell) in grid {
                out.insert(key.clone(), json!({ "value": cell.value.clone() }));
            }
        }
        match serde_json::to_string(&out) {
            Ok(text) => text,
            Err(_) => {
                assert!(false, "grid bytes could not be serialized");
                String::new()
            }
        }
    }

    pub fn bytes_a(&self) -> String {
        self.bytes("sheet-a")
    }

    pub fn bytes_b(&self) -> String {
        self.bytes("sheet-b")
    }

    pub fn result(&self) -> Option<bool> {
        self.last_result
    }
}

#[test]
fn replace_all_owner_static_contract() {
    let core = suite("sheet/js/modules-sheet-advanced/20a_find_replace_core.js");
    require_text(&core, "function captureOwner() {", "owner captured before request");
    require_text(&core, "function ownerLive(owner) {", "owner liveness checked");
    require_text(&core, "function applyLocal(change, owner) {", "local apply uses owner");
    require_text(&core, "function writeChange(change, owner) {", "writes bound to owner");
    require_text(&core, "var bound = owner || captureOwner();", "write keeps captured owner");
    require_text(
        &core,
        "api.updateCell(change.ref, change.after, bound.instance)",
        "updateCell receives captured instance",
    );
    require_text(
        &core,
        "var owner = captureOwner(), matches = collect(owner ? owner.instance : activeInstance());",
        "replaceAll captures one owner",
    );
    require_text(
        &core,
        "var stillOwner = !!owner && activeInstance() === owner.instance && ownerLive(owner);",
        "undo recording checks captured owner",
    );
    require_text(
        &core,
        "if (stillOwner && summary.committed) undo.recordBulk();",
        "bulk undo only for active owner",
    );
    require_text(
        &core,
        "else if (typeof undo.cancelBulk === \"function\") undo.cancelBulk();",
        "stale bulk undo is cancelled",
    );
}

#[test]
fn replace_all_stays_bound_to_a_when_switching_to_b() {
    let mut app = SheetEnv::boot(&[("0,0", "Blue")], &[("0,0", "Orange")]);
    let before_b = app.bytes_b();
    app.replace_all();
    assert_eq!(app.requests.len(), 1, "one cell written");
    assert_eq!(app.requests[0].context, "sheet-a", "request carries workbook A");
    assert_eq!(app.requests[0].ref_name, "A1", "targets A1");
    assert_eq!(app.requests[0].value, "Green", "replacement value");
    assert_eq!(app.undo.before, 1, "bulk undo opened while A active");
    app.switch_to_b();
    app.resolve_all();
    assert_eq!(app.cell_value("sheet-a", "0,0"), Some("Green"), "A receives replacement");
    assert_eq!(app.cell_value("sheet-b", "0,0"), Some("Orange"), "B keeps unrelated value");
    assert_eq!(app.bytes_b(), before_b, "B cache byte-for-byte unchanged");
    assert!(app.requests.iter().all(|request| request.context == "sheet-a"), "none rebound to B");
    assert_eq!(app.undo.recorded, 0, "undo not recorded from B");
    assert_eq!(app.undo.cancelled, 1, "bulk undo cancelled");
    assert_eq!(app.result(), Some(true), "operation reports success");
}

#[test]
fn multi_cell_replace_all_out_of_order_keeps_a_and_b_apart() {
    let mut app = SheetEnv::boot(
        &[("0,0", "Blue"), ("1,0", "Blue")],
        &[("0,0", "Orange")],
    );
    let before_b = app.bytes_b();
    app.replace_all();
    assert_eq!(app.requests.len(), 2, "both matching cells written");
    assert!(app.requests.iter().all(|request| request.context == "sheet-a"), "all bound to A");
    app.switch_to_b();
    app.resolve_index(1, true);
    app.resolve_index(0, true);
    assert_eq!(app.cell_value("sheet-a", "0,0"), Some("Green"), "A1 in A replaced");
    assert_eq!(app.cell_value("sheet-a", "1,0"), Some("Green"), "A2 in A replaced");
    assert_eq!(app.cell_value("sheet-b", "0,0"), Some("Orange"), "B untouched");
    assert_eq!(app.bytes_b(), before_b, "B cache byte-for-byte unchanged");
    assert_eq!(app.undo.recorded, 0, "bulk undo dropped not captured from B");
    assert_eq!(app.undo.cancelled, 1, "bulk undo cancelled");
    assert_eq!(app.result(), Some(true), "operation reports success");
}

#[test]
fn reply_for_closed_a_is_discarded_instead_of_landing_on_b() {
    let mut app = SheetEnv::boot(&[("0,0", "Blue")], &[("0,0", "Orange")]);
    let before_a = app.bytes_a();
    let before_b = app.bytes_b();
    app.replace_all();
    assert_eq!(app.requests.len(), 1, "request started while A active");
    app.close_a();
    app.resolve_all();
    assert_eq!(app.bytes_a(), before_a, "closed workbook detached cache left alone");
    assert_eq!(app.bytes_b(), before_b, "newly active workbook receives nothing");
    assert_eq!(app.cell_value("sheet-b", "0,0"), Some("Orange"), "B still holds Orange");
    assert_eq!(app.undo.recorded, 0, "no undo entry captured from B");
    assert_eq!(app.result(), Some(true), "request completed and discarded safely");
}
