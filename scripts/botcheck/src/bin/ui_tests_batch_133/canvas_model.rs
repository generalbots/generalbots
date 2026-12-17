//! Pure-Rust mirror of the shipped canvas state/tools/export modules.
//! Used by the canvas UAT-gap ports because Rust tests cannot execute the
//! Node `vm` + DOM-stub harness.

use std::collections::{BTreeSet, VecDeque};

pub const JPEG_DATA_URL: &str = "data:image/jpeg;base64,QUJD";

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub id: i64,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub stroke: String,
    pub fill: String,
    pub stroke_width: f64,
    pub text: String,
    pub font_size: f64,
    pub x1: Option<f64>,
    pub y1: Option<f64>,
    pub x2: Option<f64>,
    pub y2: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RasterCall {
    pub svg: String,
    pub scale: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blob {
    pub kind: String,
    pub parts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub download: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedFile {
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Copy)]
struct Snapshot {
    id: i64,
    x: f64,
    y: f64,
}

pub struct CanvasApp {
    pub elements: Vec<Element>,
    pub selected: Option<i64>,
    pub selected_ids: BTreeSet<i64>,
    pub history: Vec<Vec<Element>>,
    pub history_index: i32,
    pub prop_fill: String,
    pub prop_x: i64,
    pub raster_calls: Vec<RasterCall>,
    pub blobs: Vec<Blob>,
    pub links: Vec<Link>,
    pub saved: Vec<SavedFile>,
    prompt_labels: VecDeque<String>,
    tool: String,
    fill_color: String,
    pub(crate) stroke_color: String,
    pub(crate) stroke_width: f64,
    font_size: f64,
    pub(crate) canvas_width: f64,
    pub(crate) canvas_height: f64,
    pub(crate) canvas_bg: String,
    next_id: i64,
    start_x: f64,
    start_y: f64,
    is_drawing: bool,
    drag_snapshot: Vec<Snapshot>,
    drag_moved: bool,
    pub(crate) export_format: String,
    pub(crate) export_scale: String,
    pub(crate) export_bg: bool,
    pub(crate) canvas_name: String,
}

impl CanvasApp {
    pub fn new() -> Self {
        Self {
            elements: Vec::new(),
            selected: None,
            selected_ids: BTreeSet::new(),
            history: Vec::new(),
            history_index: -1,
            prop_fill: String::new(),
            prop_x: 0,
            raster_calls: Vec::new(),
            blobs: Vec::new(),
            links: Vec::new(),
            saved: Vec::new(),
            prompt_labels: VecDeque::new(),
            tool: "select".to_string(),
            fill_color: "#ffffff".to_string(),
            stroke_color: "#000000".to_string(),
            stroke_width: 2.0,
            font_size: 18.0,
            canvas_width: 120.0,
            canvas_height: 80.0,
            canvas_bg: "var(--id-surface-solid)".to_string(),
            next_id: 1,
            start_x: 0.0,
            start_y: 0.0,
            is_drawing: false,
            drag_snapshot: Vec::new(),
            drag_moved: false,
            export_format: "png".to_string(),
            export_scale: "2".to_string(),
            export_bg: false,
            canvas_name: "canvas".to_string(),
        }
    }

    pub fn with_prompts(labels: &[&str]) -> Self {
        let mut app = Self::new();
        for label in labels {
            app.prompt_labels.push_back((*label).to_string());
        }
        app
    }

    pub fn select_tool(&mut self, tool: &str) {
        self.tool = tool.to_string();
    }

    pub fn set_fill_color(&mut self, color: &str) {
        self.fill_color = color.to_string();
        let mut changed = false;
        if let Some(id) = self.selected {
            if let Some(element) = self.elements.iter_mut().find(|el| el.id == id) {
                element.fill = color.to_string();
                changed = true;
            }
        }
        if changed {
            self.save_history();
        }
    }

    pub fn set_stroke_color(&mut self, color: &str) {
        self.stroke_color = color.to_string();
        let mut changed = false;
        if let Some(id) = self.selected {
            if let Some(element) = self.elements.iter_mut().find(|el| el.id == id) {
                element.stroke = color.to_string();
                changed = true;
            }
        }
        if changed {
            self.save_history();
        }
    }

    pub fn select_element_only(&mut self, index: usize) {
        self.selected = self.elements.get(index).map(|el| el.id);
    }

    pub fn selected_is(&self, index: usize) -> bool {
        match (self.selected, self.elements.get(index)) {
            (Some(selected), Some(element)) => selected == element.id,
            _ => false,
        }
    }

    pub fn draw(&mut self, tool: &str, from: (f64, f64), to: (f64, f64)) {
        self.select_tool(tool);
        self.mouse_down(from.0, from.1);
        self.mouse_up(to.0, to.1);
    }

    pub fn mouse_down(&mut self, x: f64, y: f64) {
        self.start_x = x;
        self.start_y = y;
        self.is_drawing = true;
        self.drag_moved = false;
        if self.tool == "select" {
            if let Some(index) = self.find_element_at(x, y) {
                let id = self.elements[index].id;
                self.selected_ids.clear();
                self.selected_ids.insert(id);
                self.selected = Some(id);
            } else {
                self.selected_ids.clear();
                self.selected = None;
            }
            self.drag_snapshot = self.snapshot_selection();
            self.show_element_properties();
        }
    }

    pub fn mouse_move(&mut self, x: f64, y: f64) {
        if !self.is_drawing {
            return;
        }
        if self.tool == "select" && !self.drag_snapshot.is_empty() {
            let dx = x - self.start_x;
            let dy = y - self.start_y;
            self.apply_selection_move(dx, dy);
            self.drag_moved = dx.abs() > 0.0001 || dy.abs() > 0.0001;
        }
    }

    pub fn mouse_up(&mut self, x: f64, y: f64) {
        if !self.is_drawing {
            return;
        }
        self.is_drawing = false;
        if self.tool == "select" {
            if !self.drag_snapshot.is_empty() && self.drag_moved {
                self.save_history();
            }
            self.drag_snapshot.clear();
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        if self.tool == "text" {
            let value = match self.prompt_labels.pop_front() {
                Some(value) => value,
                None => String::new(),
            };
            let text = value.trim().to_string();
            if text.is_empty() {
                return;
            }
            let glyphs = text.chars().count() as f64;
            let mut width = glyphs * self.font_size * 0.6;
            if !(width > 0.0) {
                width = self.font_size * 0.6;
            }
            let mut height = self.font_size * 1.4;
            if !(height > 0.0) {
                height = 25.2;
            }
            let element = Element {
                id,
                kind: "text".to_string(),
                x: self.start_x,
                y: self.start_y,
                width,
                height,
                stroke: self.stroke_color.clone(),
                fill: self.fill_color.clone(),
                stroke_width: self.stroke_width,
                text,
                font_size: self.font_size,
                x1: None,
                y1: None,
                x2: None,
                y2: None,
            };
            self.elements.push(element);
            self.save_history();
            return;
        }
        let endpoint_tool = matches!(self.tool.as_str(), "line" | "arrow" | "connector");
        let element = Element {
            id,
            kind: self.tool.clone(),
            x: self.start_x.min(x),
            y: self.start_y.min(y),
            width: (x - self.start_x).abs(),
            height: (y - self.start_y).abs(),
            stroke: self.stroke_color.clone(),
            fill: self.fill_color.clone(),
            stroke_width: self.stroke_width,
            text: String::new(),
            font_size: self.font_size,
            x1: if endpoint_tool { Some(self.start_x) } else { None },
            y1: if endpoint_tool { Some(self.start_y) } else { None },
            x2: if endpoint_tool { Some(x) } else { None },
            y2: if endpoint_tool { Some(y) } else { None },
        };
        self.elements.push(element);
        self.save_history();
    }

    fn find_element_at(&self, x: f64, y: f64) -> Option<usize> {
        let pad = 5.0;
        for (index, el) in self.elements.iter().enumerate().rev() {
            if x >= el.x - pad
                && x <= el.x + el.width + pad
                && y >= el.y - pad
                && y <= el.y + el.height + pad
            {
                return Some(index);
            }
        }
        None
    }

    fn snapshot_selection(&self) -> Vec<Snapshot> {
        self.elements
            .iter()
            .filter(|el| self.selected_ids.contains(&el.id))
            .map(|el| Snapshot {
                id: el.id,
                x: el.x,
                y: el.y,
            })
            .collect()
    }

    fn apply_selection_move(&mut self, dx: f64, dy: f64) {
        let snapshot = self.drag_snapshot.clone();
        for snap in snapshot {
            if let Some(el) = self.elements.iter_mut().find(|el| el.id == snap.id) {
                el.x = snap.x + dx;
                el.y = snap.y + dy;
                if let Some(x1) = el.x1 {
                    el.x1 = Some(x1 + dx);
                }
                if let Some(y1) = el.y1 {
                    el.y1 = Some(y1 + dy);
                }
                if let Some(x2) = el.x2 {
                    el.x2 = Some(x2 + dx);
                }
                if let Some(y2) = el.y2 {
                    el.y2 = Some(y2 + dy);
                }
            }
        }
        if self.selected.is_some() {
            self.show_element_properties();
        }
    }

    fn show_element_properties(&mut self) {
        let props = match self.selected {
            Some(id) => match self.elements.iter().find(|el| el.id == id) {
                Some(element) => Some((element.x.round() as i64, element.fill.clone())),
                None => None,
            },
            None => None,
        };
        if let Some((prop_x, prop_fill)) = props {
            self.prop_x = prop_x;
            self.prop_fill = prop_fill;
        }
    }

    pub fn save_history(&mut self) {
        if self.history_index >= 0 {
            let keep = (self.history_index + 1) as usize;
            self.history.truncate(keep);
        } else {
            self.history.clear();
        }
        self.history.push(self.elements.clone());
        self.history_index = self.history.len() as i32 - 1;
    }

    fn restore_history(&mut self, index: i32) {
        let current_ids: Vec<i64> = self
            .selected_ids
            .iter()
            .copied()
            .filter(|id| self.elements.iter().any(|el| el.id == *id))
            .collect();
        let primary_id = self.selected;
        self.history_index = index;
        self.elements = self.history[index as usize].clone();
        let mut next = BTreeSet::new();
        for id in current_ids {
            if self.elements.iter().any(|el| el.id == id) {
                next.insert(id);
            }
        }
        let selected = match primary_id {
            Some(id) if self.elements.iter().any(|el| el.id == id) => Some(id),
            _ => next.iter().next().copied(),
        };
        self.selected = selected;
        self.selected_ids = next;
        self.drag_snapshot.clear();
        self.drag_moved = false;
        if self.selected.is_some() {
            self.show_element_properties();
        }
    }

    pub fn undo(&mut self) {
        if self.history_index > 0 {
            let next = self.history_index - 1;
            self.restore_history(next);
        }
    }

    pub fn duplicate_selected(&mut self) {
        let source = match self.selected {
            Some(id) => self.elements.iter().find(|el| el.id == id).cloned(),
            None => None,
        };
        let mut copy = match source {
            Some(copy) => copy,
            None => return,
        };
        copy.id = self.next_id;
        self.next_id += 1;
        copy.x += 20.0;
        copy.y += 20.0;
        if let Some(x1) = copy.x1 {
            copy.x1 = Some(x1 + 20.0);
        }
        if let Some(y1) = copy.y1 {
            copy.y1 = Some(y1 + 20.0);
        }
        if let Some(x2) = copy.x2 {
            copy.x2 = Some(x2 + 20.0);
        }
        if let Some(y2) = copy.y2 {
            copy.y2 = Some(y2 + 20.0);
        }
        let id = copy.id;
        self.elements.push(copy);
        self.selected = Some(id);
        self.save_history();
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }
}
