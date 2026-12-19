use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

use super::slides_anchored_registry::{json_i64, slot_of, Registry, SlideAnchor, Style};

#[derive(Clone, Debug)]
pub(crate) enum SlideAction {
    Style {
        element_id: String,
        deck: String,
        anchor: Option<u32>,
        before: Style,
        after: Style,
    },
    Delete {
        element_id: String,
        deck: String,
        anchor: Option<u32>,
        payload: Value,
    },
}

pub(crate) fn action_deck(action: &SlideAction) -> String {
    match action {
        SlideAction::Style { deck, .. } => deck.clone(),
        SlideAction::Delete { deck, .. } => deck.clone(),
    }
}

pub(crate) fn action_element(action: &SlideAction) -> String {
    match action {
        SlideAction::Style { element_id, .. } => element_id.clone(),
        SlideAction::Delete { element_id, .. } => element_id.clone(),
    }
}

pub(crate) fn action_anchor(action: &SlideAction) -> Option<u32> {
    match action {
        SlideAction::Style { anchor, .. } => *anchor,
        SlideAction::Delete { anchor, .. } => *anchor,
    }
}

pub(crate) fn action_is_style(action: &SlideAction) -> bool {
    matches!(action, SlideAction::Style { .. })
}

#[derive(Clone, Debug)]
pub struct SlideWrite {
    pub url: String,
    pub body: Value,
}

pub struct SlideModel {
    pub deck: String,
    pub slide_index: i32,
    pub elements: BTreeMap<String, BTreeMap<String, String>>,
    pub registry: Registry,
    pub bound_deck: Option<String>,
    pub(crate) cached: BTreeMap<String, Value>,
    pub stored: BTreeMap<String, String>,
    pub(crate) undo_stack: Vec<SlideAction>,
    pub(crate) redo_stack: Vec<SlideAction>,
    pub writes: Vec<SlideWrite>,
    pub toasts: Vec<String>,
    pub(crate) applying: bool,
}

impl SlideModel {
    pub fn boot(deck: &str, slide: i32, visible: &[(&str, &str)]) -> Self {
        let mut elements = BTreeMap::new();
        for (id, weight) in visible {
            let mut style = BTreeMap::new();
            style.insert("fontWeight".to_string(), (*weight).to_string());
            elements.insert((*id).to_string(), style);
        }
        Self {
            deck: deck.to_string(),
            slide_index: slide,
            elements,
            registry: Registry::new(),
            bound_deck: None,
            cached: BTreeMap::new(),
            stored: BTreeMap::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            writes: Vec::new(),
            toasts: Vec::new(),
            applying: false,
        }
    }

    pub fn style(pairs: &[(&str, &str)]) -> Style {
        let mut out = BTreeMap::new();
        for (key, value) in pairs {
            out.insert((*key).to_string(), (*value).to_string());
        }
        out
    }

    pub fn style_edit(&mut self, element_id: &str, before: &Style, after: &Style) {
        if let Some(style) = self.elements.get_mut(element_id) {
            if let Some(value) = after.get("font_weight") {
                style.insert("fontWeight".to_string(), value.clone());
            }
        }
        self.record_style_change(element_id, before, after);
    }

    pub fn show(&mut self, deck: &str, slide: i32, visible: Option<&[(&str, &str)]>) {
        self.deck = deck.to_string();
        self.slide_index = slide;
        if let Some(entries) = visible {
            self.elements.clear();
            for (id, weight) in entries {
                let mut style = BTreeMap::new();
                style.insert("fontWeight".to_string(), (*weight).to_string());
                self.elements.insert((*id).to_string(), style);
            }
        }
    }

    pub fn remove_element(&mut self, element_id: &str) {
        self.elements.remove(element_id);
    }

    pub fn element_style(&self, element_id: &str) -> Option<String> {
        let element = self.elements.get(element_id)?;
        element.get("fontWeight").cloned()
    }

    fn own_snapshot(&self) -> Value {
        let mut anchors = Map::new();
        for (id, anchor) in &self.registry.anchors {
            if let Some(reference) = &anchor.reference {
                anchors.insert(
                    id.to_string(),
                    json!({
                        "id": anchor.id,
                        "space": anchor.space,
                        "row": anchor.row,
                        "col": anchor.col,
                        "status": if anchor.live { "live" } else { "orphaned" },
                        "ref": reference
                    }),
                );
            }
        }
        json!({
            "next": self.registry.next,
            "anchors": Value::Object(anchors)
        })
    }

    fn remember(&mut self, deck: &str) {
        if deck.is_empty() {
            return;
        }
        let snapshot = self.own_snapshot();
        self.cached.insert(deck.to_string(), snapshot);
    }

    fn stored_snapshot(&self, deck: &str) -> Option<Value> {
        if deck.is_empty() {
            return None;
        }
        let key = format!("gb-undo-anchors:slides:{deck}");
        let raw = self.stored.get(&key)?;
        match serde_json::from_str::<Value>(raw) {
            Ok(value) => Some(value),
            Err(_) => None,
        }
    }

    pub(crate) fn merge(&mut self, snapshot: Option<Value>) {
        let value = match snapshot {
            Some(value) => value,
            None => return,
        };
        if let Some(object) = value.get("anchors").and_then(|entry| entry.as_object()) {
            for (id_text, anchor_value) in object {
                let id = match id_text.parse::<u32>() {
                    Ok(parsed) => parsed,
                    Err(_) => continue,
                };
                if self.registry.anchors.contains_key(&id) {
                    continue;
                }
                let live = match anchor_value.get("status").and_then(|entry| entry.as_str()) {
                    Some("live") => true,
                    _ => false,
                };
                let reference = anchor_value
                    .get("ref")
                    .and_then(|entry| entry.as_str())
                    .map(|entry| entry.to_string());
                self.registry.anchors.insert(
                    id,
                    SlideAnchor {
                        id,
                        space: json_i64(anchor_value, "space", 0) as i32,
                        row: json_i64(anchor_value, "row", 0) as i32,
                        col: json_i64(anchor_value, "col", 0) as i32,
                        live,
                        reference,
                    },
                );
            }
        }
        if let Some(next) = value.get("next").and_then(|entry| entry.as_u64()) {
            if next as u32 > self.registry.next {
                self.registry.next = next as u32;
            }
        }
    }

    pub fn ensure(&mut self) -> bool {
        let deck = self.deck.clone();
        if self.bound_deck.as_deref() == Some(deck.as_str()) {
            return false;
        }
        if let Some(old) = self.bound_deck.clone() {
            self.remember(&old);
        }
        self.bound_deck = Some(deck.clone());
        let snapshot = match self.cached.get(&deck) {
            Some(value) => Some(value.clone()),
            None => self.stored_snapshot(&deck),
        };
        self.merge(snapshot);
        true
    }

    pub fn bind_deck(&mut self) -> bool {
        if !self.ensure() {
            return false;
        }
        self.undo_stack.clear();
        self.redo_stack.clear();
        true
    }

    pub(crate) fn ensure_live(&mut self, anchor_id: u32) {
        let bound = match &self.bound_deck {
            Some(deck) => deck.clone(),
            None => return,
        };
        if self.registry.anchors.contains_key(&anchor_id) {
            return;
        }
        let snapshot = match self.cached.get(&bound) {
            Some(value) => Some(value.clone()),
            None => self.stored_snapshot(&bound),
        };
        self.merge(snapshot);
    }

    fn ensure_deck_live(&mut self) {
        let bound = match &self.bound_deck {
            Some(deck) => deck.clone(),
            None => return,
        };
        if self
            .registry
            .anchors
            .values()
            .any(|anchor| anchor.reference.is_some())
        {
            return;
        }
        let snapshot = match self.cached.get(&bound) {
            Some(value) => Some(value.clone()),
            None => self.stored_snapshot(&bound),
        };
        self.merge(snapshot);
    }

    fn key_for(&mut self, element_id: &str, slide: i32) -> Option<u32> {
        if element_id.is_empty() {
            return None;
        }
        self.ensure_deck_live();
        if let Some(existing) = self.registry.find_by_ref(element_id) {
            return Some(existing.id);
        }
        let id = self
            .registry
            .create_anchor(slide, -1, slot_of(element_id));
        if let Some(anchor) = self.registry.anchors.get_mut(&id) {
            anchor.reference = Some(element_id.to_string());
        }
        Some(id)
    }

    fn push_action(&mut self, action: SlideAction) {
        if self.applying {
            return;
        }
        self.bind_deck();
        self.undo_stack.push(action);
        if self.undo_stack.len() > 100 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn record_style_change(&mut self, element_id: &str, before: &Style, after: &Style) {
        if element_id.is_empty() || before.is_empty() || after.is_empty() {
            return;
        }
        let mut clean_before = Style::new();
        let mut clean_after = Style::new();
        let mut changed = false;
        for (key, value) in after {
            let previous = match before.get(key) {
                Some(found) => found.clone(),
                None => String::new(),
            };
            if previous.as_str() != value.as_str() {
                clean_before.insert(key.clone(), previous);
                clean_after.insert(key.clone(), value.clone());
                changed = true;
            }
        }
        if !changed {
            return;
        }
        self.bind_deck();
        let slide = self.slide_index;
        let anchor = self.key_for(element_id, slide);
        let deck = self.deck.clone();
        self.push_action(SlideAction::Style {
            element_id: element_id.to_string(),
            deck,
            anchor,
            before: clean_before,
            after: clean_after,
        });
    }

    fn build_payload(&self, element_id: &str, slide_index: i32) -> Value {
        let mut style = Map::new();
        let weight = match self.element_style(element_id) {
            Some(value) => value,
            None => String::new(),
        };
        style.insert("font_weight".to_string(), Value::String(weight));
        json!({
            "presentation_id": self.deck,
            "slide_index": slide_index,
            "element_id": element_id,
            "element_type": "text",
            "style": Value::Object(style)
        })
    }

    pub fn record_delete(&mut self, element_id: &str, slide_index: i32) {
        if element_id.is_empty() || !self.elements.contains_key(element_id) {
            return;
        }
        self.bind_deck();
        let payload = self.build_payload(element_id, slide_index);
        let anchor = self.key_for(element_id, slide_index);
        let deck = self.deck.clone();
        self.push_action(SlideAction::Delete {
            element_id: element_id.to_string(),
            deck,
            anchor,
            payload,
        });
    }

    pub fn depth(&self) -> (usize, usize) {
        (self.undo_stack.len(), self.redo_stack.len())
    }

    pub fn bound_deck(&self) -> Option<String> {
        self.bound_deck.clone()
    }

    pub fn persist(&mut self) -> bool {
        let deck = match &self.bound_deck {
            Some(bound) => bound.clone(),
            None => self.deck.clone(),
        };
        self.remember(&deck);
        let snapshot = match self.cached.get(&deck) {
            Some(value) => value.clone(),
            None => self.own_snapshot(),
        };
        let serialized = match serde_json::to_string(&snapshot) {
            Ok(text) => text,
            Err(_) => String::from("{}"),
        };
        self.stored
            .insert(format!("gb-undo-anchors:slides:{deck}"), serialized);
        true
    }

    pub fn restore_anchors_empty(&mut self) {
        self.registry.restore_empty();
    }

    pub fn create_foreign_anchor(&mut self, space: i32, row: i32, col: i32) -> u32 {
        self.registry.create_anchor(space, row, col)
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
}
