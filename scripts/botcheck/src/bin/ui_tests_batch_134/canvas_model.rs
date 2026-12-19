use super::support::{
    element_box, element_number, element_string, has_endpoints, set_element_number,
    set_element_string,
};
use serde_json::{json, Value};

pub struct CanvasModel {
    pub elements: Vec<Value>,
    pub layers: Vec<Value>,
    pub active_layer: String,
    pub current_tool: String,
    pub selected_index: Option<usize>,
    pub fill_color: String,
    pub stroke_color: String,
    pub stroke_width: f64,
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub prompts: Vec<String>,
    pub background_svg: String,
    start_x: f64,
    start_y: f64,
    drag_snapshot: Option<(f64, f64)>,
    is_drawing: bool,
    pub collab_connected: bool,
    pub collab_edits: Vec<String>,
}

impl CanvasModel {
    pub fn new() -> Self {
        CanvasModel {
            elements: Vec::new(),
            layers: vec![json!({
                "id": "layer_1",
                "name": "Layer 1",
                "hidden": false,
                "locked": false
            })],
            active_layer: "layer_1".to_string(),
            current_tool: "select".to_string(),
            selected_index: None,
            fill_color: "#ffffff".to_string(),
            stroke_color: "#000000".to_string(),
            stroke_width: 2.0,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            prompts: Vec::new(),
            background_svg: String::new(),
            start_x: 0.0,
            start_y: 0.0,
            drag_snapshot: None,
            is_drawing: false,
            collab_connected: false,
            collab_edits: Vec::new(),
        }
    }

    pub fn with_prompts(prompts: &[&str]) -> Self {
        let mut model = Self::new();
        model.prompts = prompts.iter().map(|text| text.to_string()).collect();
        model
    }

    pub fn set_fill_color(&mut self, color: &str) {
        self.fill_color = color.to_string();
        if let Some(index) = self.selected_index {
            if let Some(el) = self.elements.get_mut(index) {
                set_element_string(el, "fill", color);
            }
        }
    }

    pub fn set_stroke_color(&mut self, color: &str) {
        self.stroke_color = color.to_string();
        if let Some(index) = self.selected_index {
            if let Some(el) = self.elements.get_mut(index) {
                set_element_string(el, "stroke", color);
            }
        }
    }

    pub fn add_layer(&mut self) {
        let next = self.layers.len() + 1;
        let new_id = format!("layer_{next}");
        self.layers.push(json!({
            "id": new_id,
            "name": format!("Layer {}", self.layers.len()),
            "hidden": false
        }));
        self.active_layer = new_id;
    }

    pub fn ensure_element_layers(&mut self) {
        let mut seen: Vec<String> = self
            .layers
            .iter()
            .map(|layer| element_string(layer, "id"))
            .collect();
        for el in &self.elements {
            let id = element_string(el, "layer");
            if id.is_empty() || seen.contains(&id) {
                continue;
            }
            seen.push(id.clone());
            self.layers.push(json!({
                "id": id,
                "name": id,
                "hidden": false,
                "locked": false
            }));
        }
    }

    pub fn set_canvas_elements(&mut self, elements: Vec<Value>) {
        self.elements = elements;
        self.ensure_element_layers();
    }

    pub fn draw(&mut self, tool: &str, from: (f64, f64), to: (f64, f64)) {
        self.current_tool = tool.to_string();
        self.start_x = from.0;
        self.start_y = from.1;
        if tool == "text" {
            let label = if self.prompts.is_empty() {
                "Text".to_string()
            } else {
                self.prompts.remove(0)
            };
            let text = label.trim().to_string();
            if text.is_empty() {
                return;
            }
            let font_size = 18.0;
            let glyphs = text.chars().count() as f64;
            let width = glyphs * font_size * 0.6;
            let height = font_size * 1.4;
            let el = json!({
                "type": "text",
                "text": text,
                "fontSize": font_size,
                "x": from.0,
                "y": from.1,
                "width": width,
                "height": height,
                "stroke": self.stroke_color.clone(),
                "fill": self.fill_color.clone(),
                "strokeWidth": self.stroke_width,
                "rotation": 0,
                "opacity": 1,
                "layer": self.active_layer.clone()
            });
            self.elements.push(el);
        } else {
            let mut el = json!({
                "type": tool,
                "stroke": self.stroke_color.clone(),
                "fill": self.fill_color.clone(),
                "strokeWidth": self.stroke_width,
                "rotation": 0,
                "opacity": 1,
                "layer": self.active_layer.clone()
            });
            let x = from.0.min(to.0);
            let y = from.1.min(to.1);
            let width = (to.0 - from.0).abs();
            let height = (to.1 - from.1).abs();
            if let Some(obj) = el.as_object_mut() {
                obj.insert("x".to_string(), json!(x));
                obj.insert("y".to_string(), json!(y));
                obj.insert("width".to_string(), json!(width));
                obj.insert("height".to_string(), json!(height));
                if matches!(tool, "line" | "arrow" | "connector") {
                    obj.insert("x1".to_string(), json!(from.0));
                    obj.insert("y1".to_string(), json!(from.1));
                    obj.insert("x2".to_string(), json!(to.0));
                    obj.insert("y2".to_string(), json!(to.1));
                }
            }
            self.elements.push(el);
        }
        if self.collab_connected {
            let content = match serde_json::to_string(&self.elements) {
                Ok(text) => text,
                Err(_) => String::new(),
            };
            self.collab_edits.push(content);
        }
    }

    pub fn select_tool(&mut self, tool: &str) {
        self.current_tool = tool.to_string();
    }

    pub fn find_element_at(&self, x: f64, y: f64) -> Option<usize> {
        let pad = 5.0 / if self.zoom > 0.0 { self.zoom } else { 1.0 };
        for index in (0..self.elements.len()).rev() {
            let (bx, by, bw, bh) = element_box(&self.elements[index]);
            if x >= bx - pad && x <= bx + bw + pad && y >= by - pad && y <= by + bh + pad {
                return Some(index);
            }
        }
        None
    }

    pub fn handle_mouse_down(&mut self, x: f64, y: f64) {
        self.start_x = x;
        self.start_y = y;
        self.is_drawing = true;
        if self.current_tool == "select" {
            if let Some(hit) = self.find_element_at(x, y) {
                self.selected_index = Some(hit);
                let snapshot = self
                    .elements
                    .get(hit)
                    .map(|el| (element_number(el, "x"), element_number(el, "y")));
                self.drag_snapshot = snapshot;
            } else {
                self.selected_index = None;
                self.drag_snapshot = None;
            }
        }
    }

    pub fn handle_mouse_move(&mut self, x: f64, y: f64) {
        if !self.is_drawing || self.current_tool != "select" {
            return;
        }
        if let (Some(index), Some((snap_x, snap_y))) = (self.selected_index, self.drag_snapshot) {
            let dx = x - self.start_x;
            let dy = y - self.start_y;
            if let Some(el) = self.elements.get_mut(index) {
                set_element_number(el, "x", snap_x + dx);
                set_element_number(el, "y", snap_y + dy);
            }
        }
    }

    pub fn handle_mouse_up(&mut self) {
        self.is_drawing = false;
        self.drag_snapshot = None;
    }

    pub fn selected_fill(&self) -> String {
        match self.selected_index.and_then(|index| self.elements.get(index)) {
            Some(el) => {
                let fill = element_string(el, "fill");
                if fill.is_empty() {
                    "var(--id-surface-solid)".to_string()
                } else {
                    fill
                }
            }
            None => String::new(),
        }
    }

    pub fn properties_visible(&self) -> bool {
        self.selected_index.is_some()
    }

    pub fn zoom_in(&mut self) {
        self.zoom = (self.zoom * 1.2).min(5.0);
    }

    pub fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
    }

    pub fn zoom_label(&self) -> String {
        format!("{}%", (self.zoom * 100.0).round() as i64)
    }

    pub fn update_element_property(&mut self, prop: &str, value: f64) {
        let index = match self.selected_index {
            Some(index) => index,
            None => return,
        };
        let el = match self.elements.get_mut(index) {
            Some(el) => el,
            None => return,
        };
        match prop {
            "x" | "y" => {
                let current = element_number(el, prop);
                let delta = value - current;
                set_element_number(el, prop, value);
                if has_endpoints(el) {
                    if prop == "x" {
                        let x1 = element_number(el, "x1");
                        let x2 = element_number(el, "x2");
                        set_element_number(el, "x1", x1 + delta);
                        set_element_number(el, "x2", x2 + delta);
                    } else {
                        let y1 = element_number(el, "y1");
                        let y2 = element_number(el, "y2");
                        set_element_number(el, "y1", y1 + delta);
                        set_element_number(el, "y2", y2 + delta);
                    }
                }
            }
            "width" | "height" => {
                if has_endpoints(el) {
                    let origin = if prop == "width" {
                        element_number(el, "x")
                    } else {
                        element_number(el, "y")
                    };
                    let old_size = element_number(el, prop);
                    let old_min = if old_size < 0.0 {
                        origin + old_size
                    } else {
                        origin
                    };
                    let old_span = old_size.abs();
                    let new_min = if value < 0.0 { origin + value } else { origin };
                    let new_span = value.abs();
                    let (first_key, second_key) = if prop == "width" {
                        ("x1", "x2")
                    } else {
                        ("y1", "y2")
                    };
                    let mut first = element_number(el, first_key);
                    let mut second = element_number(el, second_key);
                    if old_span > 0.0 {
                        first = new_min + ((first - old_min) / old_span) * new_span;
                        second = new_min + ((second - old_min) / old_span) * new_span;
                    } else {
                        first = new_min;
                        second = new_min + new_span;
                    }
                    set_element_number(el, first_key, first);
                    set_element_number(el, second_key, second);
                }
                set_element_number(el, prop, value);
            }
            _ => {}
        }
    }
}
