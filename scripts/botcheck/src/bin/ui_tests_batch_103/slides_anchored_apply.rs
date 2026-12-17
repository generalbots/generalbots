use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::slides_anchored_model::{
    action_anchor, action_deck, action_element, action_is_style, SlideAction, SlideModel,
    SlideWrite,
};
use super::slides_anchored_registry::Style;

impl SlideModel {
    fn target_slide(&self, action: &SlideAction) -> i32 {
        if let Some(id) = action_anchor(action) {
            if self.registry.anchors.contains_key(&id) {
                if let Some(point) = self.registry.resolve_anchor(id) {
                    return point.0;
                }
            }
        }
        self.slide_index
    }

    fn status_of(&mut self, anchor: Option<u32>) -> &'static str {
        let id = match anchor {
            Some(value) => value,
            None => return "unknown",
        };
        self.ensure_live(id);
        if !self.registry.anchors.contains_key(&id) {
            return "unknown";
        }
        match self.registry.resolve_anchor(id) {
            None => "orphaned",
            Some((space, _, _)) => {
                if space == self.slide_index {
                    "live"
                } else {
                    "other"
                }
            }
        }
    }

    fn blocked_reason(&mut self, action: &SlideAction) -> Option<&'static str> {
        let deck = action_deck(action);
        if !deck.is_empty() && deck.as_str() != self.deck.as_str() {
            return Some("foreign");
        }
        let state = self.status_of(action_anchor(action));
        if state == "other" || state == "orphaned" {
            return Some(state);
        }
        let element_id = action_element(action);
        if action_is_style(action) && !self.elements.contains_key(&element_id) {
            return Some("orphaned");
        }
        None
    }

    fn toast_reason(&mut self, reason: &str) {
        let message = match reason {
            "orphaned" => "That element is gone from the slide — nothing was undone.",
            "foreign" => "That change belongs to another deck — open it to undo.",
            _ => "That change is on another slide — open it to undo.",
        };
        self.toasts.push(message.to_string());
    }

    fn read_style_value(element: &BTreeMap<String, String>, key: &str) -> String {
        let (css_key, fallback) = match key {
            "font_weight" => ("fontWeight", "normal"),
            "font_style" => ("fontStyle", "normal"),
            "text_align" => ("textAlign", "left"),
            "color" => ("color", ""),
            "fill" => ("background", ""),
            "font_family" => ("fontFamily", ""),
            _ => return String::new(),
        };
        match element.get(css_key) {
            Some(value) if !value.is_empty() => value.clone(),
            _ => fallback.to_string(),
        }
    }

    fn norm(value: &str) -> String {
        value.trim().to_lowercase()
    }

    fn still_mine(&self, element_id: &str, expected: &Style) -> bool {
        let element = match self.elements.get(element_id) {
            Some(found) => found,
            None => return false,
        };
        for (key, expected_value) in expected {
            let actual = Self::read_style_value(element, key);
            if Self::norm(&actual) != Self::norm(expected_value) {
                return false;
            }
        }
        true
    }

    fn apply_local_style(&mut self, element_id: &str, style: &Style) {
        let element = match self.elements.get_mut(element_id) {
            Some(found) => found,
            None => return,
        };
        for (key, value) in style {
            let css_key = match key.as_str() {
                "font_weight" => "fontWeight",
                "font_style" => "fontStyle",
                "text_align" => "textAlign",
                "color" => "color",
                "fill" => "background",
                "font_size" => "fontSize",
                "font_family" => "fontFamily",
                _ => continue,
            };
            let stored = if key == "font_size" && !value.is_empty() {
                format!("{value}px")
            } else {
                value.clone()
            };
            element.insert(css_key.to_string(), stored);
        }
    }

    fn persist_style(&mut self, action: &SlideAction, element_id: &str, style: &Style) {
        let deck = action_deck(action);
        let presentation = if deck.is_empty() {
            self.deck.clone()
        } else {
            deck
        };
        let slide = self.target_slide(action);
        let mut style_object = serde_json::Map::new();
        for (key, value) in style {
            style_object.insert(key.clone(), Value::String(value.clone()));
        }
        let body = json!({
            "presentation_id": presentation,
            "slide_index": slide,
            "element_id": element_id,
            "style": Value::Object(style_object)
        });
        self.writes.push(SlideWrite {
            url: "/api/slides/element/update".to_string(),
            body,
        });
    }

    fn apply_style_action(
        &mut self,
        action: &SlideAction,
        style: &Style,
        expected: Option<&Style>,
    ) -> bool {
        let element_id = action_element(action);
        if !self.elements.contains_key(&element_id) {
            return false;
        }
        if let Some(expected_style) = expected {
            if !self.still_mine(&element_id, expected_style) {
                self.toasts.push(
                    "A collaborator changed this element — nothing was undone.".to_string(),
                );
                return false;
            }
        }
        self.apply_local_style(&element_id, style);
        self.persist_style(action, &element_id, style);
        true
    }

    fn apply_restore_action(&mut self, action: &SlideAction) -> bool {
        let element_id = action_element(action);
        if self.elements.contains_key(&element_id) {
            return true;
        }
        let payload = match action {
            SlideAction::Delete { payload, .. } => payload.clone(),
            _ => return false,
        };
        let slide = self.target_slide(action);
        let deck = action_deck(action);
        let presentation = if deck.is_empty() {
            self.deck.clone()
        } else {
            deck
        };
        if let Value::Object(mut map) = payload {
            map.insert(
                "presentation_id".to_string(),
                Value::String(presentation),
            );
            map.insert("slide_index".to_string(), json!(slide));
            let body = Value::Object(map);
            let id = match body.get("element_id").and_then(|entry| entry.as_str()) {
                Some(found) => found.to_string(),
                None => element_id.clone(),
            };
            let weight_value = body
                .get("style")
                .and_then(|style| style.get("font_weight"))
                .and_then(|entry| entry.as_str());
            let weight = match weight_value {
                Some(found) => found.to_string(),
                None => String::new(),
            };
            let mut style = BTreeMap::new();
            style.insert("fontWeight".to_string(), weight);
            self.elements.insert(id, style);
            self.writes.push(SlideWrite {
                url: "/api/slides/element/add".to_string(),
                body: body.clone(),
            });
        }
        true
    }

    fn apply_delete_action(&mut self, action: &SlideAction) -> bool {
        let element_id = action_element(action);
        if !self.elements.contains_key(&element_id) {
            return true;
        }
        self.elements.remove(&element_id);
        let slide = self.target_slide(action);
        let deck = action_deck(action);
        let presentation = if deck.is_empty() {
            self.deck.clone()
        } else {
            deck
        };
        let body = json!({
            "presentation_id": presentation,
            "slide_index": slide,
            "element_id": element_id
        });
        self.writes.push(SlideWrite {
            url: "/api/slides/element/delete".to_string(),
            body,
        });
        true
    }

    pub fn undo(&mut self) -> bool {
        if self.applying {
            return false;
        }
        self.bind_deck();
        let action = match self.undo_stack.pop() {
            Some(found) => found,
            None => return false,
        };
        if let Some(reason) = self.blocked_reason(&action) {
            self.undo_stack.push(action);
            self.toast_reason(reason);
            return false;
        }
        self.applying = true;
        let applied = match &action {
            SlideAction::Style { before, after, .. } => {
                self.apply_style_action(&action, before, Some(after))
            }
            SlideAction::Delete { .. } => self.apply_restore_action(&action),
        };
        self.applying = false;
        if applied {
            self.redo_stack.push(action);
        }
        applied
    }

    pub fn redo(&mut self) -> bool {
        if self.applying {
            return false;
        }
        self.bind_deck();
        let action = match self.redo_stack.pop() {
            Some(found) => found,
            None => return false,
        };
        if let Some(reason) = self.blocked_reason(&action) {
            self.redo_stack.push(action);
            self.toast_reason(reason);
            return false;
        }
        self.applying = true;
        let applied = match &action {
            SlideAction::Style { before, after, .. } => {
                self.apply_style_action(&action, after, Some(before))
            }
            SlideAction::Delete { .. } => self.apply_delete_action(&action),
        };
        self.applying = false;
        if applied {
            self.undo_stack.push(action);
        }
        applied
    }
}
