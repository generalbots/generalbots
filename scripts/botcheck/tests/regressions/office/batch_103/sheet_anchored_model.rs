use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorStatus {
    Live,
    Orphaned,
}

#[derive(Clone, Debug)]
pub struct Anchor {
    pub id: u32,
    pub space: i32,
    pub row: i32,
    pub col: i32,
    pub status: AnchorStatus,
}

#[derive(Clone, Debug)]
pub struct Registry {
    pub anchors: BTreeMap<u32, Anchor>,
    pub next: u32,
}

impl Registry {
    pub fn new() -> Self {
        Self {
            anchors: BTreeMap::new(),
            next: 1,
        }
    }

    pub fn create_anchor(&mut self, space: i32, row: i32, col: i32) -> u32 {
        let id = self.next;
        self.next += 1;
        self.anchors.insert(
            id,
            Anchor {
                id,
                space,
                row,
                col,
                status: AnchorStatus::Live,
            },
        );
        id
    }

    pub fn anchor_at(&mut self, space: i32, row: i32, col: i32) -> u32 {
        for (id, anchor) in &self.anchors {
            if anchor.status == AnchorStatus::Live
                && anchor.space == space
                && anchor.row == row
                && anchor.col == col
            {
                return *id;
            }
        }
        self.create_anchor(space, row, col)
    }

    pub fn lookup(&self, space: i32, row: i32, col: i32) -> Option<u32> {
        for (id, anchor) in &self.anchors {
            if anchor.status == AnchorStatus::Live
                && anchor.space == space
                && anchor.row == row
                && anchor.col == col
            {
                return Some(*id);
            }
        }
        None
    }

    pub fn resolve_anchor(&self, id: u32) -> Option<(i32, i32, i32)> {
        match self.anchors.get(&id) {
            Some(anchor) if anchor.status == AnchorStatus::Live => {
                Some((anchor.space, anchor.row, anchor.col))
            }
            _ => None,
        }
    }

    pub fn insert_space(&mut self, at: i32) {
        for anchor in self.anchors.values_mut() {
            if anchor.status == AnchorStatus::Live && anchor.space >= at {
                anchor.space += 1;
            }
        }
    }

    pub fn delete_space(&mut self, at: i32) {
        for anchor in self.anchors.values_mut() {
            if anchor.status != AnchorStatus::Live {
                continue;
            }
            if anchor.space == at {
                anchor.status = AnchorStatus::Orphaned;
            } else if anchor.space > at {
                anchor.space -= 1;
            }
        }
    }

    pub fn restore_empty(&mut self) {
        self.anchors.clear();
        self.next = 1;
    }
}

#[derive(Clone, Debug)]
pub struct Write {
    pub doc: String,
    pub worksheet: i32,
    pub reference: String,
    pub value: String,
}

#[derive(Clone, Debug)]
struct Known {
    actor: String,
    clock: u64,
    value: String,
}

#[derive(Clone, Debug)]
struct Entry {
    anchor: u32,
    before: String,
    after: String,
    author: String,
}

pub struct SheetModel {
    pub doc: String,
    pub ws: i32,
    pub cells: BTreeMap<(i32, i32), String>,
    pub registry: Registry,
    pub bound_doc: Option<String>,
    known: BTreeMap<u32, Known>,
    clock: u64,
    undo_stack: Vec<Entry>,
    redo_stack: Vec<Entry>,
    pub writes: Vec<Write>,
    pub stored: BTreeMap<String, String>,
    pub toasts: Vec<String>,
    actor: String,
}

fn col_name(index: i32) -> String {
    let mut n = index + 1;
    let mut out = String::new();
    while n > 0 {
        let r = ((n - 1) % 26) as u8;
        out.insert(0, (b'A' + r) as char);
        n = (n - 1) / 26;
    }
    out
}

fn parse_ref(reference: &str) -> Option<(i32, i32)> {
    let mut col = 0i32;
    let mut row = 0i32;
    let mut seen_letter = false;
    let mut seen_digit = false;
    for ch in reference.chars() {
        if ch.is_ascii_uppercase() {
            if seen_digit {
                return None;
            }
            seen_letter = true;
            col = col * 26 + (ch as i32 - 64);
        } else if ch.is_ascii_digit() {
            seen_digit = true;
            row = row * 10 + (ch as i32 - 48);
        } else {
            return None;
        }
    }
    if !seen_letter || !seen_digit || col < 1 || row < 1 {
        return None;
    }
    Some((row - 1, col - 1))
}

impl SheetModel {
    pub fn boot(doc: &str, ws: i32) -> Self {
        Self {
            doc: doc.to_string(),
            ws,
            cells: BTreeMap::new(),
            registry: Registry::new(),
            bound_doc: None,
            known: BTreeMap::new(),
            clock: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            writes: Vec::new(),
            stored: BTreeMap::new(),
            toasts: Vec::new(),
            actor: "alice".to_string(),
        }
    }

    pub fn doc_id(&self) -> String {
        if self.doc.is_empty() {
            "current".to_string()
        } else {
            self.doc.clone()
        }
    }

    pub fn set_cell(&mut self, row: i32, col: i32, value: &str) {
        self.cells.insert((row, col), value.to_string());
    }

    pub fn cell(&self, row: i32, col: i32) -> String {
        match self.cells.get(&(row, col)) {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }

    pub fn bind_document(&mut self) -> bool {
        let doc = self.doc_id();
        if self.bound_doc.as_deref() == Some(doc.as_str()) {
            return false;
        }
        self.bound_doc = Some(doc);
        self.registry.restore_empty();
        self.undo_stack.clear();
        self.redo_stack.clear();
        true
    }

    fn key_for(&mut self, row: i32, col: i32) -> u32 {
        self.registry.anchor_at(self.ws, row, col)
    }

    pub fn push_entry(&mut self, label: &str, before: &str, after: &str) {
        self.push_entry_at(1, 1, label, before, after);
    }

    pub fn push_entry_at(&mut self, row: i32, col: i32, label: &str, before: &str, after: &str) {
        if label.is_empty() {
            return;
        }
        self.bind_document();
        let anchor = self.key_for(row, col);
        self.clock += 1;
        self.known.insert(
            anchor,
            Known {
                actor: self.actor.clone(),
                clock: self.clock,
                value: after.to_string(),
            },
        );
        self.undo_stack.push(Entry {
            anchor,
            before: before.to_string(),
            after: after.to_string(),
            author: self.actor.clone(),
        });
        self.redo_stack.clear();
    }

    pub fn edit_b2(&mut self, value: &str) {
        self.set_cell(1, 1, value);
        self.push_entry("Edit", "", value);
    }

    pub fn record_api_update(&mut self, reference: &str, value: &str) {
        let (row, col) = match parse_ref(reference) {
            Some(point) => point,
            None => return,
        };
        let before = self.cell(row, col);
        self.writes.push(Write {
            doc: self.doc.clone(),
            worksheet: self.ws,
            reference: reference.to_string(),
            value: value.to_string(),
        });
        self.push_entry_at(row, col, "Edit", &before, value);
    }

    pub fn lookup(&self, row: i32, col: i32) -> Option<u32> {
        self.registry.lookup(self.ws, row, col)
    }

    fn status_of(&self, anchor: u32) -> &'static str {
        match self.registry.resolve_anchor(anchor) {
            None => "orphaned",
            Some((space, _, _)) => {
                if space == self.ws {
                    "live"
                } else {
                    "other"
                }
            }
        }
    }

    pub fn observe_remote(&mut self, anchor: u32, actor: &str, clock: u64, value: &str) {
        if clock > self.clock {
            self.clock = clock;
        }
        let incoming_id = format!("{actor}:{clock}");
        let incoming_rank = (clock, actor.to_string(), incoming_id);
        let dominates = match self.known.get(&anchor) {
            None => true,
            Some(current) => {
                let current_id = format!("{}:{}", current.actor, current.clock);
                let current_rank =
                    (current.clock, current.actor.clone(), current_id);
                incoming_rank > current_rank
            }
        };
        if dominates {
            self.known.insert(
                anchor,
                Known {
                    actor: actor.to_string(),
                    clock,
                    value: value.to_string(),
                },
            );
        }
    }

    pub fn undo(&mut self) -> bool {
        self.bind_document();
        let entry = match self.undo_stack.pop() {
            Some(entry) => entry,
            None => return false,
        };
        let reason = self.status_of(entry.anchor);
        if reason == "other" || reason == "orphaned" {
            self.toasts.push(if reason == "orphaned" {
                "That cell is no longer on the sheet — nothing was undone.".to_string()
            } else {
                "That change is on another worksheet — switch to it to undo.".to_string()
            });
            self.undo_stack.push(entry);
            return false;
        }
        let point = match self.registry.resolve_anchor(entry.anchor) {
            Some(point) => point,
            None => {
                self.undo_stack.push(entry);
                return false;
            }
        };
        let owns = match self.known.get(&entry.anchor) {
            Some(current) => current.actor == self.actor && current.value == entry.after,
            None => false,
        };
        let visible = self.cell(point.1, point.2);
        if !owns || visible != entry.after {
            self.toasts.push(
                "A collaborator changed this cell — nothing was undone.".to_string(),
            );
            return false;
        }
        self.clock += 1;
        self.known.insert(
            entry.anchor,
            Known {
                actor: self.actor.clone(),
                clock: self.clock,
                value: entry.before.clone(),
            },
        );
        self.set_cell(point.1, point.2, &entry.before);
        let reference = format!("{}{}", col_name(point.2), point.1 + 1);
        self.writes.push(Write {
            doc: self.doc.clone(),
            worksheet: self.ws,
            reference,
            value: entry.before.clone(),
        });
        self.redo_stack.push(entry);
        true
    }

    pub fn can_undo(&self) -> bool {
        self.undo_stack
            .iter()
            .any(|entry| entry.author.is_empty() || entry.author == self.actor)
    }

    pub fn shift(&mut self, kind: &str, at: i32) -> bool {
        match kind {
            "insertSpace" => self.registry.insert_space(at),
            "deleteSpace" => self.registry.delete_space(at),
            _ => return false,
        }
        self.persist();
        true
    }

    pub fn persist(&mut self) -> bool {
        let doc = match &self.bound_doc {
            Some(bound) => bound.clone(),
            None => self.doc_id(),
        };
        let snapshot = format!(
            "{{\"next\":{},\"anchors\":{{}}}}",
            self.registry.next
        );
        self.stored.insert(format!("gb-undo-anchors:{doc}"), snapshot);
        true
    }
}
