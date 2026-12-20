//! Pure-Rust model of the shipped slides delivery custom shows and sections.
//! Mirrors botui/ui/suite/slides/modules/53_delivery_shows.js and
//! 54_delivery_sections.js.

use super::delivery_core_model::{blank, js_string, slide_key};
use serde_json::{json, Value};

pub fn slide_index_key(key: &str, slide_count: usize) -> i64 {
    if let Some(rest) = key.strip_prefix("s:") {
        if let Ok(number) = rest.parse::<usize>() {
            if number < slide_count {
                return number as i64;
            }
        }
    }
    -1
}

pub struct Model {
    pub slide_count: usize,
    pub current: usize,
    pub jumps: Vec<usize>,
    pub statuses: Vec<String>,
    pub render_calls: usize,
    pub data: Value,
    pub active: Option<Value>,
    pub uid: usize,
}

impl Model {
    pub fn new() -> Self {
        let data = blank();
        Self {
            slide_count: 12,
            current: 0,
            jumps: Vec::new(),
            statuses: Vec::new(),
            render_calls: 0,
            data,
            active: None,
            uid: 0,
        }
    }

    pub fn next_uid(&mut self, prefix: &str) -> String {
        self.uid += 1;
        format!("{prefix}_{}", self.uid)
    }

    pub fn jump(&mut self, index: usize) -> bool {
        self.jumps.push(index);
        self.current = index;
        true
    }

    pub fn status(&mut self, key: &str) {
        self.statuses.push(key.to_string());
    }

    pub fn last_key(&self) -> Option<&str> {
        self.statuses.last().map(|s| s.as_str())
    }

    pub fn create_show(&mut self, name: &str, order: &[usize]) -> Value {
        let id = self.next_uid("show");
        let order_keys: Vec<String> = order.iter().map(|index| slide_key(*index as i64)).collect();
        let show = json!({
            "id": id,
            "name": name,
            "order": order,
            "orderKeys": order_keys
        });
        if let Some(shows) = self.data.get_mut("shows").and_then(|v| v.as_array_mut()) {
            shows.push(show.clone());
        }
        show
    }

    pub fn list_shows(&self) -> Vec<Value> {
        self.data
            .get("shows")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
    }

    pub fn find_show(&self, id: &str) -> Option<Value> {
        self.list_shows()
            .into_iter()
            .find(|show| show.get("id").and_then(|v| v.as_str()) == Some(id))
    }

    pub fn remove_show(&mut self, id: &str) {
        let kept: Vec<Value> = self
            .list_shows()
            .into_iter()
            .filter(|show| show.get("id").and_then(|v| v.as_str()) != Some(id))
            .collect();
        if let Some(map) = self.data.as_object_mut() {
            map.insert("shows".to_string(), Value::Array(kept));
        }
        if self.active.as_ref().and_then(|a| a.get("id")).and_then(|v| v.as_str()) == Some(id) {
            self.active = None;
        }
    }

    pub fn resolved_order(&self, show: &Value) -> Vec<usize> {
        let order: Vec<usize> = show
            .get("order")
            .and_then(|v| v.as_array())
            .map(|items| items.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect())
            .unwrap_or_default();
        let keys = match show.get("orderKeys").and_then(|v| v.as_array()) {
            Some(keys) => keys,
            None => return order,
        };
        let mut mapped = Vec::new();
        for key in keys {
            let text = key.as_str().unwrap_or("");
            let index = slide_index_key(text, self.slide_count);
            if index < 0 {
                return order;
            }
            mapped.push(index as usize);
        }
        if mapped.is_empty() { order } else { mapped }
    }

    pub fn start_show(&mut self, id: &str) -> Option<Value> {
        let show = self.find_show(id)?;
        let order = self.resolved_order(&show);
        if order.is_empty() {
            return None;
        }
        let order_keys = show.get("orderKeys").cloned().unwrap_or_else(|| json!([]));
        let active = json!({
            "id": show.get("id").cloned().unwrap_or(Value::Null),
            "name": show.get("name").cloned().unwrap_or(Value::Null),
            "order": order,
            "orderKeys": order_keys,
            "returnTo": self.current,
            "returnToKey": slide_key(self.current as i64)
        });
        self.active = Some(active.clone());
        let first = active["order"][0].as_u64().unwrap_or(0) as usize;
        self.jump(first);
        self.status("slides-delivery-shows-started");
        self.render_calls += 1;
        Some(active)
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn active(&self) -> Option<&Value> {
        self.active.as_ref()
    }

    pub fn active_order(&self) -> Vec<usize> {
        self.active
            .as_ref()
            .and_then(|a| a.get("order"))
            .and_then(|v| v.as_array())
            .map(|items| items.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect())
            .unwrap_or_default()
    }

    pub fn next_index(&self, current: usize) -> usize {
        match &self.active {
            None => self.slide_count.saturating_sub(1),
            Some(active) => {
                let order = self.active_order();
                let at = order.iter().position(|index| *index == current);
                match at {
                    None => order.first().copied().unwrap_or(0),
                    Some(position) if position < order.len() - 1 => order[position + 1],
                    Some(_) => active["returnTo"].as_u64().unwrap_or(0) as usize,
                }
            }
        }
    }

    pub fn prev_index(&self, current: usize) -> usize {
        match &self.active {
            None => 0,
            Some(_) => {
                let order = self.active_order();
                let at = order.iter().position(|index| *index == current);
                match at {
                    None => order.first().copied().unwrap_or(0),
                    Some(position) if position == 0 => order.first().copied().unwrap_or(0),
                    Some(position) => order[position - 1],
                }
            }
        }
    }

    pub fn advance(&mut self) {
        if self.active.is_none() {
            return;
        }
        let order = self.active_order();
        let at = order.iter().position(|index| *index == self.current);
        match at {
            None => {
                if let Some(first) = order.first().copied() {
                    self.jump(first);
                }
            }
            Some(position) if position + 1 >= order.len() => self.finish_show(),
            Some(position) => {
                self.jump(order[position + 1]);
                self.status("slides-delivery-shows-progress");
            }
        }
    }

    pub fn finish_show(&mut self) {
        let active = match self.active.clone() {
            Some(active) => active,
            None => return,
        };
        let mut return_to = active["returnTo"].as_u64().unwrap_or(0) as usize;
        if let Some(key) = active["returnToKey"].as_str() {
            let mapped = slide_index_key(key, self.slide_count);
            if mapped >= 0 {
                return_to = mapped as usize;
            }
        }
        self.active = None;
        self.jump(return_to);
        self.status("slides-delivery-shows-finished");
        self.render_calls += 1;
    }

    pub fn create_section(&mut self, name: &str, start: usize) -> Value {
        let id = self.next_uid("sec");
        let section = json!({
            "id": id,
            "name": name,
            "start": start,
            "startKey": slide_key(start as i64)
        });
        if let Some(sections) = self.data.get_mut("sections").and_then(|v| v.as_array_mut()) {
            sections.push(section.clone());
        }
        section
    }

    pub fn resolved_start(&self, section: &Value) -> usize {
        if let Some(key) = section.get("startKey").and_then(|v| v.as_str()) {
            let mapped = slide_index_key(key, self.slide_count);
            if mapped >= 0 {
                return mapped as usize;
            }
        }
        section.get("start").and_then(|v| v.as_u64()).unwrap_or(0) as usize
    }

    pub fn ordered_sections(&self) -> Vec<Value> {
        let mut all = self
            .data
            .get("sections")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        all.sort_by_key(|section| self.resolved_start(section));
        all
    }

    pub fn section_owner(&self, index: usize) -> Option<Value> {
        let all = self.ordered_sections();
        let mut found = all.first().cloned();
        for section in &all {
            if self.resolved_start(section) <= index {
                found = Some(section.clone());
            }
        }
        found
    }

    pub fn section_bounds(&self, section: &Value) -> (usize, usize) {
        let all = self.ordered_sections();
        let id = section.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let position = all
            .iter()
            .position(|item| item.get("id").and_then(|v| v.as_str()) == Some(id));
        let next = position.and_then(|pos| all.get(pos + 1));
        let from = self.resolved_start(section);
        let to = match next {
            Some(next_section) => self.resolved_start(next_section).saturating_sub(1),
            None => from.max(self.slide_count.saturating_sub(1)),
        };
        (from, to)
    }

    pub fn neighbours(&self, current: usize) -> (Option<Value>, Option<Value>) {
        let all = self.ordered_sections();
        let current_section = self.section_owner(current);
        let at = current_section.and_then(|section| {
            let id = section.get("id").and_then(|v| v.as_str()).unwrap_or("");
            all.iter().position(|item| item.get("id").and_then(|v| v.as_str()) == Some(id))
        });
        match at {
            None => (None, None),
            Some(pos) => {
                let previous = if pos > 0 { all.get(pos - 1).cloned() } else { None };
                let next = if pos + 1 < all.len() { all.get(pos + 1).cloned() } else { None };
                (previous, next)
            }
        }
    }

    pub fn jump_next(&mut self) -> bool {
        let target = self.neighbours(self.current).1;
        match target {
            None => {
                self.status("slides-delivery-sections-none-next");
                false
            }
            Some(section) => self.jump_to_section(&section),
        }
    }

    pub fn jump_prev(&mut self) -> bool {
        let target = self.neighbours(self.current).0;
        match target {
            None => {
                self.status("slides-delivery-sections-none-prev");
                false
            }
            Some(section) => self.jump_to_section(&section),
        }
    }

    pub fn jump_to_section(&mut self, section: &Value) -> bool {
        let index = self.resolved_start(section);
        self.jump(index);
        self.status("slides-delivery-sections-jumped");
        self.render_calls += 1;
        true
    }

    pub fn remove_section(&mut self, id: &str) -> bool {
        if id == "default" {
            return false;
        }
        let kept: Vec<Value> = self
            .ordered_sections()
            .into_iter()
            .filter(|section| section.get("id").and_then(|v| v.as_str()) != Some(id))
            .collect();
        if let Some(map) = self.data.as_object_mut() {
            map.insert("sections".to_string(), Value::Array(kept));
        }
        true
    }
}

pub fn parse_order(text: &str, slide_count: usize) -> (Vec<usize>, bool) {
    let parts: Vec<&str> = text
        .split(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';')
        .filter(|part| !part.is_empty())
        .collect();
    let mut order: Vec<usize> = Vec::new();
    for part in parts {
        if !part.chars().all(|ch| ch.is_ascii_digit()) {
            return (Vec::new(), true);
        }
        let number = match part.parse::<usize>() {
            Ok(number) => number,
            Err(_) => return (Vec::new(), true),
        };
        if number < 1 || number > slide_count {
            return (Vec::new(), true);
        }
        let index = number - 1;
        if order.contains(&index) {
            return (Vec::new(), true);
        }
        order.push(index);
    }
    let invalid = order.is_empty();
    (order, invalid)
}

pub fn active_show(model: &mut Model, order: &[usize], current: usize) -> Value {
    model.current = current;
    let show = model.create_show("Demo", order);
    let id = js_string(show.get("id"));
    model.start_show(&id);
    show
}

pub fn section_deck() -> Model {
    let mut model = Model::new();
    model.slide_count = 10;
    model.create_section("A", 0);
    model.create_section("C", 7);
    model.create_section("B", 3);
    model
}

