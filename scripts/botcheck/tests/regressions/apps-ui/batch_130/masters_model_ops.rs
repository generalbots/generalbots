//! Rust mirror of layout, brand, template and history helpers from
//! `slides/modules/60_masters_state.js` and `61_masters_cascade.js`.

use serde_json::{json, Value};

pub fn add_layout(state: &mut Value, id: &str, name: &str) -> Value {
    let item = json!({
        "id": id, "name": name, "background": "", "footer": "", "number": false,
        "themeOverrides": {}, "placeholders": {}
    });
    if let Some(layouts) = state.get_mut("layouts").and_then(|l| l.as_array_mut()) {
        layouts.push(item.clone());
    }
    item
}

pub fn duplicate_layout(state: &mut Value, id: &str, new_id: &str) -> Option<Value> {
    let source = state
        .get("layouts")
        .and_then(|l| l.as_array())
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(|v| v.as_str()) == Some(id))
        })
        .cloned()?;
    let mut copy = source.clone();
    copy["id"] = json!(new_id);
    let name = source.get("name").and_then(|v| v.as_str()).unwrap_or("");
    copy["name"] = json!(format!("{name} copy"));
    if let Some(layouts) = state.get_mut("layouts").and_then(|l| l.as_array_mut()) {
        layouts.push(copy.clone());
    }
    Some(copy)
}

pub fn rename_layout(state: &mut Value, id: &str, name: &str) {
    if let Some(layouts) = state.get_mut("layouts").and_then(|l| l.as_array_mut()) {
        for layout in layouts {
            if layout.get("id").and_then(|v| v.as_str()) == Some(id) {
                layout["name"] = json!(name);
            }
        }
    }
}

pub fn delete_layout(state: &mut Value, id: &str) -> bool {
    let count = state
        .get("layouts")
        .and_then(|l| l.as_array())
        .map(|items| items.len())
        .unwrap_or(0);
    if count <= 1 {
        return false;
    }
    if let Some(layouts) = state.get_mut("layouts").and_then(|l| l.as_array_mut()) {
        layouts.retain(|layout| layout.get("id").and_then(|v| v.as_str()) != Some(id));
    }
    if let Some(slides) = state.get_mut("slides").and_then(|s| s.as_object_mut()) {
        for slide in slides.values_mut() {
            if slide.get("layoutId").and_then(|v| v.as_str()) == Some(id) {
                slide["layoutId"] = Value::Null;
            }
        }
    }
    true
}

pub fn set_layout_field(state: &mut Value, id: &str, field: &str, value: Value) {
    if let Some(layouts) = state.get_mut("layouts").and_then(|l| l.as_array_mut()) {
        for layout in layouts {
            if layout.get("id").and_then(|v| v.as_str()) == Some(id) {
                layout[field] = value.clone();
            }
        }
    }
}

pub fn set_placeholder(state: &mut Value, id: &str, role: &str, geometry: Value) {
    if let Some(layouts) = state.get_mut("layouts").and_then(|l| l.as_array_mut()) {
        for layout in layouts {
            if layout.get("id").and_then(|v| v.as_str()) == Some(id) {
                if let Some(placeholders) = layout.get_mut("placeholders").and_then(|p| p.as_object_mut()) {
                    placeholders.insert(role.to_string(), geometry.clone());
                }
            }
        }
    }
}

pub fn layout<'a>(state: &'a Value, id: &str) -> Option<&'a Value> {
    state
        .get("layouts")
        .and_then(|l| l.as_array())
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(|v| v.as_str()) == Some(id))
        })
}

pub fn theme<'a>(state: &'a Value, id: &str) -> Option<&'a Value> {
    state.get("themes").and_then(|themes| themes.get(id))
}

pub fn font_allowed(brand: &Value, font: &str) -> bool {
    if font.is_empty() {
        return true;
    }
    let needle = font.to_lowercase();
    brand
        .get("fonts")
        .and_then(|f| f.as_array())
        .map(|items| {
            items
                .iter()
                .any(|item| item.as_str().map(|s| s.to_lowercase() == needle).unwrap_or(false))
        })
        .unwrap_or(false)
}

pub fn color_allowed(brand: &Value, color: &str) -> bool {
    if color.is_empty() {
        return true;
    }
    let needle = color.to_lowercase();
    brand
        .get("palette")
        .and_then(|p| p.as_array())
        .map(|items| {
            items
                .iter()
                .any(|item| item.as_str().map(|s| s.to_lowercase() == needle).unwrap_or(false))
        })
        .unwrap_or(false)
}

pub fn check_insert(state: &Value, font: &str, color: &str) -> Value {
    let brand = state.get("brand").cloned().unwrap_or_else(|| json!({}));
    let locked = brand.get("locked").and_then(|v| v.as_bool()).unwrap_or(false);
    if !locked {
        return json!({"allowed": true, "mode": "none", "reasons": []});
    }
    let mut reasons = Vec::new();
    if !font.is_empty() && !font_allowed(&brand, font) {
        reasons.push(json!({"kind": "font", "value": font}));
    }
    if !color.is_empty() && !color_allowed(&brand, color) {
        reasons.push(json!({"kind": "color", "value": color}));
    }
    let mode = brand.get("mode").and_then(|v| v.as_str()).unwrap_or("warn");
    let allowed = reasons.is_empty() || mode != "block";
    json!({"allowed": allowed, "mode": mode, "reasons": reasons})
}

pub fn save_brand(state: &mut Value, brand: &Value) {
    state["brand"] = brand.clone();
}

pub fn save_template(state: &mut Value, name: &str, version_id: &str, saved_at: &str) -> Value {
    let snapshot = json!({
        "master": state.get("master").cloned().unwrap_or(Value::Null),
        "themes": state.get("themes").cloned().unwrap_or(Value::Null),
        "layouts": state.get("layouts").cloned().unwrap_or(Value::Null),
        "brand": state.get("brand").cloned().unwrap_or(Value::Null)
    });
    let entry = json!({
        "name": name, "savedAt": saved_at, "versionId": version_id, "snapshot": snapshot
    });
    if let Some(templates) = state.get_mut("templates").and_then(|t| t.as_array_mut()) {
        templates.push(entry.clone());
    }
    entry
}

pub fn delete_template(state: &mut Value, version_id: &str) {
    if let Some(templates) = state.get_mut("templates").and_then(|t| t.as_array_mut()) {
        templates.retain(|item| item.get("versionId").and_then(|v| v.as_str()) != Some(version_id));
    }
}

pub fn restore_template(state: &mut Value, version_id: &str) -> bool {
    let found = state
        .get("templates")
        .and_then(|t| t.as_array())
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("versionId").and_then(|v| v.as_str()) == Some(version_id))
        })
        .cloned();
    let entry = match found {
        Some(value) => value,
        None => return false,
    };
    let snapshot = match entry.get("snapshot").cloned() {
        Some(value) => value,
        None => return false,
    };
    for key in ["master", "themes", "layouts", "brand"] {
        if let Some(value) = snapshot.get(key) {
            state[key] = value.clone();
        }
    }
    true
}

pub fn has_key(value: &Value, key: &str) -> bool {
    value.get(key).is_some()
}

pub struct History {
    pub state: Value,
    pub undo_stack: Vec<Value>,
    pub redo_stack: Vec<Value>,
    pub limit: usize,
}

impl History {
    pub fn new(limit: usize) -> Self {
        History {
            state: super::masters_model::fresh(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            limit,
        }
    }

    pub fn checkpoint(&mut self) {
        self.undo_stack.push(self.state.clone());
        if self.undo_stack.len() > self.limit {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        let previous = match self.undo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        self.redo_stack.push(self.state.clone());
        self.state = previous;
        true
    }

    pub fn redo(&mut self) -> bool {
        let next = match self.redo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        self.undo_stack.push(self.state.clone());
        self.state = next;
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
}
