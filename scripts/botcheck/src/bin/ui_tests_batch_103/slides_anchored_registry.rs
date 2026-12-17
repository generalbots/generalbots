use serde_json::Value;
use std::collections::BTreeMap;

pub type Style = BTreeMap<String, String>;

#[derive(Clone, Debug)]
pub struct SlideAnchor {
    pub id: u32,
    pub space: i32,
    pub row: i32,
    pub col: i32,
    pub live: bool,
    pub reference: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Registry {
    pub anchors: BTreeMap<u32, SlideAnchor>,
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
            SlideAnchor {
                id,
                space,
                row,
                col,
                live: true,
                reference: None,
            },
        );
        id
    }

    pub fn anchor_at(&mut self, space: i32, row: i32, col: i32) -> u32 {
        for (id, anchor) in &self.anchors {
            if anchor.live && anchor.space == space && anchor.row == row && anchor.col == col {
                return *id;
            }
        }
        self.create_anchor(space, row, col)
    }

    pub fn resolve_anchor(&self, id: u32) -> Option<(i32, i32, i32)> {
        match self.anchors.get(&id) {
            Some(anchor) if anchor.live => Some((anchor.space, anchor.row, anchor.col)),
            _ => None,
        }
    }

    pub fn find_by_ref(&self, element_id: &str) -> Option<&SlideAnchor> {
        for anchor in self.anchors.values() {
            if let Some(reference) = &anchor.reference {
                if reference == element_id {
                    return Some(anchor);
                }
            }
        }
        None
    }

    pub fn insert_space(&mut self, at: i32) {
        for anchor in self.anchors.values_mut() {
            if anchor.live && anchor.space >= at {
                anchor.space += 1;
            }
        }
    }

    pub fn delete_space(&mut self, at: i32) {
        for anchor in self.anchors.values_mut() {
            if !anchor.live {
                continue;
            }
            if anchor.space == at {
                anchor.live = false;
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

pub fn slot_of(element_id: &str) -> i32 {
    let mut hash: u32 = 2166136261;
    for ch in element_id.chars() {
        hash ^= ch as u32;
        hash = hash.wrapping_mul(16777619);
    }
    (hash % 4096) as i32
}

pub fn json_i64(value: &Value, key: &str, fallback: i64) -> i64 {
    match value.get(key).and_then(|entry| entry.as_i64()) {
        Some(found) => found,
        None => fallback,
    }
}
