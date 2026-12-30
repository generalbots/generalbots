use super::support::{require_absent, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Style {
    font_weight: String,
    font_style: String,
    font_size: String,
}

impl Style {
    fn read_value(&self, key: &str) -> String {
        match key {
            "font_weight" => {
                if self.font_weight.is_empty() {
                    "normal".to_string()
                } else {
                    self.font_weight.clone()
                }
            }
            "font_style" => {
                if self.font_style.is_empty() {
                    "normal".to_string()
                } else {
                    self.font_style.clone()
                }
            }
            "font_size" => {
                let trimmed = self.font_size.trim().trim_end_matches("px");
                match trimmed.parse::<f64>() {
                    Ok(value) if value.is_finite() => format!("{value}"),
                    _ => String::new(),
                }
            }
            _ => String::new(),
        }
    }

    fn apply(&mut self, style: &BTreeMap<String, String>) {
        if let Some(value) = style.get("font_weight") {
            self.font_weight = value.clone();
        }
        if let Some(value) = style.get("font_style") {
            self.font_style = value.clone();
        }
        if let Some(value) = style.get("font_size") {
            if value.is_empty() {
                self.font_size.clear();
            } else if value.ends_with("px") {
                self.font_size = value.clone();
            } else {
                self.font_size = format!("{value}px");
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Action {
    element_id: String,
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
struct Write {
    url: String,
    style: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug)]
struct Depth {
    undo: usize,
    redo: usize,
}

struct PressEvent {
    default_prevented: bool,
}

struct UndoWorld {
    element_id: String,
    style: Style,
    undo_stack: Vec<Action>,
    redo_stack: Vec<Action>,
    writes: Vec<Write>,
    applying: bool,
}

impl UndoWorld {
    fn boot(initial_font_size: Option<&str>) -> Self {
        let mut style = Style::default();
        if let Some(value) = initial_font_size {
            style.apply(&BTreeMap::from([("font_size".to_string(), value.to_string())]));
        }
        Self {
            element_id: "e1".to_string(),
            style,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            writes: Vec::new(),
            applying: false,
        }
    }

    fn read_current_style(&self, keys: &[String]) -> BTreeMap<String, String> {
        let mut before = BTreeMap::new();
        for key in keys {
            before.insert(key.clone(), self.style.read_value(key));
        }
        before
    }

    fn apply_local(&mut self, style: &BTreeMap<String, String>) {
        self.style.apply(style);
    }

    fn record_style_change(
        &mut self,
        before: &BTreeMap<String, String>,
        after: &BTreeMap<String, String>,
    ) {
        let mut clean_before = BTreeMap::new();
        let mut clean_after = BTreeMap::new();
        let mut changed = false;
        for (key, after_value) in after {
            let before_value = before.get(key).cloned().unwrap_or_default();
            if &before_value != after_value {
                clean_before.insert(key.clone(), before_value);
                clean_after.insert(key.clone(), after_value.clone());
                changed = true;
            }
        }
        if !changed {
            return;
        }
        let action = Action {
            element_id: self.element_id.clone(),
            before: clean_before,
            after: clean_after,
        };
        self.undo_stack.push(action);
        if self.undo_stack.len() > 100 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn persist(&mut self, style: BTreeMap<String, String>) {
        let keys = style.keys().cloned().collect::<Vec<_>>();
        let before = self.read_current_style(&keys);
        self.apply_local(&style);
        self.record_style_change(&before, &style);
        self.writes.push(Write {
            url: "/api/slides/element/update".to_string(),
            style,
        });
    }

    fn toggle(&mut self, key: &str, on: &str) {
        let current = self.style.read_value(key);
        let active = match key {
            "font_style" => current.eq_ignore_ascii_case("italic"),
            _ => current.eq_ignore_ascii_case("bold"),
        };
        let value = if active { "normal" } else { on };
        let mut style = BTreeMap::new();
        style.insert(key.to_string(), value.to_string());
        self.persist(style);
    }

    fn click_bold(&mut self) {
        self.toggle("font_weight", "bold");
    }

    fn click_italic(&mut self) {
        self.toggle("font_style", "italic");
    }

    fn click_size(&mut self) {
        let mut style = BTreeMap::new();
        style.insert("font_size".to_string(), "48".to_string());
        self.persist(style);
    }

    fn still_mine(&self, expected: &BTreeMap<String, String>) -> bool {
        for (key, expected_value) in expected {
            if &self.style.read_value(key) != expected_value {
                return false;
            }
        }
        true
    }

    fn apply_style_action(
        &mut self,
        style: &BTreeMap<String, String>,
        expected: &BTreeMap<String, String>,
    ) -> bool {
        if !self.still_mine(expected) {
            return false;
        }
        self.apply_local(style);
        self.writes.push(Write {
            url: "/api/slides/element/update".to_string(),
            style: style.clone(),
        });
        true
    }

    fn do_undo(&mut self) -> bool {
        if self.applying {
            return false;
        }
        let Some(action) = self.undo_stack.pop() else {
            return false;
        };
        self.applying = true;
        let applied = self.apply_style_action(&action.before, &action.after);
        self.applying = false;
        if applied {
            self.redo_stack.push(action);
        }
        applied
    }

    fn do_redo(&mut self) -> bool {
        if self.applying {
            return false;
        }
        let Some(action) = self.redo_stack.pop() else {
            return false;
        };
        self.applying = true;
        let applied = self.apply_style_action(&action.after, &action.before);
        self.applying = false;
        if applied {
            self.undo_stack.push(action);
        }
        applied
    }

    fn press(
        &mut self,
        key: &str,
        ctrl: bool,
        meta: bool,
        shift: bool,
        target_input: bool,
    ) -> PressEvent {
        if target_input {
            return PressEvent {
                default_prevented: false,
            };
        }
        let mut event = PressEvent {
            default_prevented: false,
        };
        let lower = key.to_lowercase();
        if (ctrl || meta) && lower == "z" {
            event.default_prevented = true;
            if shift {
                self.do_redo();
            } else {
                self.do_undo();
            }
        } else if (ctrl || meta) && lower == "y" {
            event.default_prevented = true;
            self.do_redo();
        }
        event
    }

    fn depth(&self) -> Depth {
        Depth {
            undo: self.undo_stack.len(),
            redo: self.redo_stack.len(),
        }
    }

    fn style_state(&self) -> String {
        format!(
            "{}|{}|{}",
            self.style.font_weight, self.style.font_style, self.style.font_size
        )
    }
}


#[path = "slides_undo_one_step.rs"]
mod slides_undo_one_step;
