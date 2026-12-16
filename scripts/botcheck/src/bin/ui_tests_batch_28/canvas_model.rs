use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Point {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Element {
    pub(crate) id: String,
    pub(crate) kind: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) rotation: f64,
    pub(crate) group: Option<String>,
    pub(crate) locked: bool,
    pub(crate) layer: Option<String>,
    pub(crate) points: Option<Vec<Point>>,
}

impl Element {
    pub(crate) fn simple(id: &str, kind: &str, x: f64, y: f64, width: f64, height: f64, layer: &str) -> Self {
        Self {
            id: id.to_string(),
            kind: kind.to_string(),
            x,
            y,
            width,
            height,
            rotation: 0.0,
            group: None,
            locked: false,
            layer: Some(layer.to_string()),
            points: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layer {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) hidden: bool,
    pub(crate) locked: bool,
}

impl Layer {
    pub(crate) fn new(id: &str, name: &str, hidden: bool, locked: bool) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            hidden,
            locked,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BoxGeom {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    pub(crate) el_id: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
    pub(crate) bx: f64,
    pub(crate) by: f64,
    pub(crate) bw: f64,
    pub(crate) bh: f64,
    pub(crate) points: Option<Vec<Point>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Guide {
    pub(crate) axis: String,
    pub(crate) at: f64,
    pub(crate) canvas: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct LayerRow {
    pub(crate) tag: String,
    pub(crate) classes: Vec<String>,
    pub(crate) attrs: BTreeMap<String, String>,
    pub(crate) text: String,
}

#[derive(Clone, Debug)]
struct FocusState {
    element_id: Option<String>,
    layer: Option<String>,
    act: Option<String>,
}

pub(crate) struct Canvas {
    pub(crate) elements: Vec<Element>,
    pub(crate) layers: Vec<Layer>,
    pub(crate) active_layer_id: String,
    pub(crate) selected_ids: Vec<String>,
    pub(crate) primary_id: Option<String>,
    pub(crate) drag_snapshot: Option<Vec<Snapshot>>,
    pub(crate) drag_cancelled: bool,
    pub(crate) snap_guides: Vec<Guide>,
    pub(crate) gap_hints: Vec<Value>,
    history: Vec<Vec<Element>>,
    history_index: i64,
    pub(crate) zoom: f64,
    pub(crate) pan_x: f64,
    pub(crate) pan_y: f64,
    pub(crate) note_hidden: bool,
    pub(crate) note_text: String,
    pub(crate) layer_rows: Vec<LayerRow>,
    pub(crate) document_active: Option<BTreeMap<String, String>>,
}

impl Canvas {
    pub(crate) fn new() -> Self {
        let layers = vec![Layer::new("layer_1", "Layer 1", false, false)];
        Self {
            elements: Vec::new(),
            active_layer_id: layers[0].id.clone(),
            layers,
            selected_ids: Vec::new(),
            primary_id: None,
            drag_snapshot: None,
            drag_cancelled: false,
            snap_guides: Vec::new(),
            gap_hints: Vec::new(),
            history: Vec::new(),
            history_index: -1,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            note_hidden: true,
            note_text: String::new(),
            layer_rows: Vec::new(),
            document_active: None,
        }
    }

    pub(crate) fn reset_scene(&mut self, layers: Option<Vec<Layer>>) {
        self.elements.clear();
        self.selected_ids.clear();
        self.primary_id = None;
        self.drag_snapshot = None;
        self.drag_cancelled = false;
        self.snap_guides.clear();
        self.gap_hints.clear();
        self.history.clear();
        self.history_index = -1;
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.layers = layers.unwrap_or_else(|| {
            vec![Layer::new("layer_1", "Layer 1", false, false)]
        });
        self.active_layer_id = self
            .layers
            .first()
            .map(|layer| layer.id.clone())
            .unwrap_or_default();
        self.note_hidden = true;
        self.note_text.clear();
    }

    pub(crate) fn elem(&self, id: &str) -> Option<&Element> {
        self.elements.iter().find(|el| el.id == id)
    }

    pub(crate) fn element_box(&self, el: &Element) -> BoxGeom {
        let width = el.width;
        let height = el.height;
        BoxGeom {
            x: if width < 0.0 { el.x + width } else { el.x },
            y: if height < 0.0 { el.y + height } else { el.y },
            w: width.abs(),
            h: height.abs(),
        }
    }

    pub(crate) fn layer_for(&self, el: &Element) -> Option<&Layer> {
        match &el.layer {
            Some(wanted) => self.layers.iter().find(|layer| &layer.id == wanted),
            None => self.layers.first(),
        }
    }

    pub(crate) fn is_visible(&self, el: &Element) -> bool {
        match self.layer_for(el) {
            Some(layer) => !layer.hidden,
            None => true,
        }
    }

    pub(crate) fn is_locked(&self, el: &Element) -> bool {
        if el.locked {
            return true;
        }
        matches!(self.layer_for(el), Some(layer) if layer.locked)
    }

    fn union_bounds(&self, boxes: &[BoxGeom]) -> Option<BoxGeom> {
        if boxes.is_empty() {
            return None;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for b in boxes {
            min_x = min_x.min(b.x);
            min_y = min_y.min(b.y);
            max_x = max_x.max(b.x + b.w);
            max_y = max_y.max(b.y + b.h);
        }
        Some(BoxGeom {
            x: min_x,
            y: min_y,
            w: max_x - min_x,
            h: max_y - min_y,
        })
    }

    pub(crate) fn screen_px(&self, pixels: f64) -> f64 {
        let zoom = if self.zoom > 0.0 { self.zoom } else { 1.0 };
        pixels / zoom
    }

    pub(crate) fn visible_world_rect(&self) -> BoxGeom {
        let zoom = if self.zoom > 0.0 { self.zoom } else { 1.0 };
        BoxGeom {
            x: -(self.pan_x) / zoom,
            y: -(self.pan_y) / zoom,
            w: 800.0 / zoom,
            h: 600.0 / zoom,
        }
    }

    pub(crate) fn select_elements(&mut self, ids: &[&str]) {
        self.selected_ids = ids.iter().map(|id| (*id).to_string()).collect();
        self.primary_id = ids.first().map(|id| (*id).to_string());
        let mut snapshot = Vec::new();
        for id in ids {
            if let Some(el) = self.elem(id).cloned() {
                let bx = self.element_box(&el);
                snapshot.push(Snapshot {
                    el_id: el.id.clone(),
                    x: el.x,
                    y: el.y,
                    w: el.width,
                    h: el.height,
                    bx: bx.x,
                    by: bx.y,
                    bw: bx.w,
                    bh: bx.h,
                    points: el.points.clone(),
                });
            }
        }
        self.drag_snapshot = Some(snapshot);
    }

    pub(crate) fn compute_snap(&mut self, dx: f64, dy: f64) -> (f64, f64) {
        let mut moving_boxes = Vec::new();
        if let Some(snaps) = self.drag_snapshot.clone() {
            for snap in &snaps {
                let locked = self
                    .elem(&snap.el_id)
                    .map(|el| self.is_locked(el))
                    .unwrap_or(false);
                if locked {
                    continue;
                }
                moving_boxes.push(BoxGeom {
                    x: snap.bx + dx,
                    y: snap.by + dy,
                    w: snap.bw,
                    h: snap.bh,
                });
            }
        }
        let Some(moving) = self.union_bounds(&moving_boxes) else {
            self.snap_guides.clear();
            self.gap_hints.clear();
            return (dx, dy);
        };
        let view = self.visible_world_rect();
        let mut targets = vec![(view, true)];
        for el in self.elements.clone() {
            if self.selected_ids.contains(&el.id) {
                continue;
            }
            if !self.is_visible(&el) {
                continue;
            }
            targets.push((self.element_box(&el), false));
        }
        let threshold = self.screen_px(6.0);
        let edges_x = [
            moving.x,
            moving.x + moving.w / 2.0,
            moving.x + moving.w,
        ];
        let edges_y = [
            moving.y,
            moving.y + moving.h / 2.0,
            moving.y + moving.h,
        ];
        let mut best_x: Option<(f64, f64, bool)> = None;
        let mut best_y: Option<(f64, f64, bool)> = None;
        for (target, is_canvas) in &targets {
            for line in [
                target.x,
                target.x + target.w / 2.0,
                target.x + target.w,
            ] {
                for edge in edges_x {
                    let delta = line - edge;
                    if best_x.map(|b| delta.abs() < b.0.abs()).unwrap_or(true) {
                        best_x = Some((delta, line, *is_canvas));
                    }
                }
            }
            for line in [
                target.y,
                target.y + target.h / 2.0,
                target.y + target.h,
            ] {
                for edge in edges_y {
                    let delta = line - edge;
                    if best_y.map(|b| delta.abs() < b.0.abs()).unwrap_or(true) {
                        best_y = Some((delta, line, *is_canvas));
                    }
                }
            }
        }
        let snap_x = match best_x {
            Some((delta, _, _)) if delta.abs() <= threshold => delta,
            _ => 0.0,
        };
        let snap_y = match best_y {
            Some((delta, _, _)) if delta.abs() <= threshold => delta,
            _ => 0.0,
        };
        self.snap_guides.clear();
        if let Some((delta, at, canvas)) = best_x {
            if delta.abs() <= threshold {
                self.snap_guides.push(Guide {
                    axis: "x".to_string(),
                    at,
                    canvas,
                });
            }
        }
        if let Some((delta, at, canvas)) = best_y {
            if delta.abs() <= threshold {
                self.snap_guides.push(Guide {
                    axis: "y".to_string(),
                    at,
                    canvas,
                });
            }
        }
        self.gap_hints.clear();
        (dx + snap_x, dy + snap_y)
    }

    pub(crate) fn find_element_at(&self, x: f64, y: f64) -> Option<String> {
        let pad = 5.0 / if self.zoom > 0.0 { self.zoom } else { 1.0 };
        for el in self.elements.iter().rev() {
            if !self.is_visible(el) {
                continue;
            }
            let b = self.element_box(el);
            if x >= b.x - pad
                && x <= b.x + b.w + pad
                && y >= b.y - pad
                && y <= b.y + b.h + pad
            {
                return Some(el.id.clone());
            }
        }
        None
    }

    pub(crate) fn apply_selection_move(&mut self, dx: f64, dy: f64) {
        let snaps = self.drag_snapshot.clone().unwrap_or_default();
        for snap in snaps {
            let locked = self
                .elem(&snap.el_id)
                .map(|el| self.is_locked(el))
                .unwrap_or(true);
            if locked {
                continue;
            }
            if let Some(el) = self.elements.iter_mut().find(|el| el.id == snap.el_id) {
                el.x = snap.x + dx;
                el.y = snap.y + dy;
                if let (Some(base), true) = (snap.points.clone(), el.points.is_some()) {
                    el.points = Some(
                        base.into_iter()
                            .map(|p| Point {
                                x: p.x + dx,
                                y: p.y + dy,
                            })
                            .collect(),
                    );
                }
            }
        }
    }

    fn set_selection_note(&mut self, text: &str) {
        self.note_text = text.to_string();
        self.note_hidden = text.is_empty();
    }

    fn locked_note(&mut self) {
        self.set_selection_note("The layer or element is locked. Unlock it to move or delete.");
    }

    pub(crate) fn cancel_selection_move(&mut self) {
        let snaps = self.drag_snapshot.clone().unwrap_or_default();
        for snap in snaps {
            if let Some(el) = self.elements.iter_mut().find(|el| el.id == snap.el_id) {
                el.x = snap.x;
                el.y = snap.y;
                if let Some(points) = snap.points.clone() {
                    el.points = Some(points);
                }
            }
        }
        self.drag_snapshot = None;
        self.drag_cancelled = true;
        self.snap_guides.clear();
        self.gap_hints.clear();
        self.set_selection_note("Move cancelled");
    }

    pub(crate) fn delete_selected(&mut self) {
        let editable: Vec<String> = self
            .selected_ids
            .iter()
            .filter(|id| {
                self.elem(id)
                    .map(|el| !self.is_locked(el))
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if editable.is_empty() {
            if !self.selected_ids.is_empty() {
                self.locked_note();
            }
            return;
        }
        self.elements.retain(|el| !editable.contains(&el.id));
        self.selected_ids.clear();
        self.primary_id = None;
        self.set_selection_note("");
        self.save_history();
    }

    pub(crate) fn selected_list(&self) -> Vec<&Element> {
        self.selected_ids
            .iter()
            .filter_map(|id| self.elem(id))
            .collect()
    }

    pub(crate) fn save_history(&mut self) {
        let keep = if self.history_index < 0 {
            0
        } else {
            (self.history_index + 1) as usize
        };
        let keep = keep.min(self.history.len());
        self.history.truncate(keep);
        self.history.push(self.elements.clone());
        self.history_index = self.history.len() as i64 - 1;
    }

    fn restore_history(&mut self, index: i64) {
        if index < 0 || index as usize >= self.history.len() {
            return;
        }
        let selected_ids = self.selected_ids.clone();
        let primary = self.primary_id.clone();
        self.history_index = index;
        self.elements = self.history[index as usize].clone();
        self.ensure_element_layers();
        self.selected_ids = selected_ids
            .into_iter()
            .filter(|id| self.elem(id).is_some())
            .collect();
        let next_primary = primary
            .filter(|id| self.elem(id).is_some())
            .or_else(|| self.selected_ids.first().cloned());
        self.primary_id = next_primary;
        self.drag_snapshot = None;
        self.drag_cancelled = false;
        self.snap_guides.clear();
        self.gap_hints.clear();
    }

    pub(crate) fn undo(&mut self) {
        if self.history_index > 0 {
            self.restore_history(self.history_index - 1);
        }
    }

    pub(crate) fn redo(&mut self) {
        if self.history_index < self.history.len() as i64 - 1 {
            self.restore_history(self.history_index + 1);
        }
    }

    pub(crate) fn set_document_layers(&mut self, layers: &[Layer], active_layer_id: Option<&str>) {
        let normalized = Self::normalize_layers(layers);
        self.layers = normalized;
        let wanted = active_layer_id.unwrap_or("");
        let active = self
            .layers
            .iter()
            .find(|layer| layer.id == wanted)
            .map(|layer| layer.id.clone());
        self.active_layer_id = active.unwrap_or_else(|| self.layers[0].id.clone());
        self.ensure_element_layers();
    }

    fn normalize_layers(layers: &[Layer]) -> Vec<Layer> {
        let mut seen = HashSet::new();
        let mut next = Vec::new();
        for (index, layer) in layers.iter().enumerate() {
            let id = if layer.id.is_empty() {
                format!("layer_{}", index + 1)
            } else {
                layer.id.clone()
            };
            if !seen.insert(id.clone()) {
                continue;
            }
            next.push(Layer {
                id: id.clone(),
                name: if layer.name.is_empty() { id } else { layer.name.clone() },
                hidden: layer.hidden,
                locked: layer.locked,
            });
        }
        if next.is_empty() {
            next.push(Layer::new("layer_1", "Layer 1", false, false));
        }
        next
    }

    pub(crate) fn ensure_element_layers(&mut self) {
        self.layers = Self::normalize_layers(&self.layers);
        let mut seen: HashSet<String> = self.layers.iter().map(|l| l.id.clone()).collect();
        for el in &self.elements {
            if let Some(layer) = &el.layer {
                if !seen.insert(layer.clone()) {
                    continue;
                }
                self.layers.push(Layer::new(layer, layer, false, false));
            }
        }
    }

    pub(crate) fn set_canvas_elements(&mut self, elements: Vec<Element>) {
        self.elements = elements;
        self.ensure_element_layers();
        self.save_history();
    }

    fn focus_state(&self) -> Option<FocusState> {
        let attrs = self.document_active.as_ref()?;
        let element_id = attrs.get("data-element-id").cloned();
        let layer = attrs.get("data-layer-id").cloned();
        let act = attrs.get("data-act").cloned();
        if element_id.is_none() && layer.is_none() {
            return None;
        }
        Some(FocusState {
            element_id,
            layer,
            act,
        })
    }

    fn restore_focus(&mut self, state: Option<FocusState>) {
        let Some(state) = state else {
            return;
        };
        let matching = self.layer_rows.iter().find(|row| {
            if row.tag != "button" {
                return false;
            }
            match &state.element_id {
                Some(id) => {
                    row.attrs.get("data-element-id") == Some(id)
                        && row.attrs.get("data-act") == state.act.as_ref()
                }
                None => {
                    row.attrs.get("data-layer-id") == state.layer.as_ref()
                        && row.attrs.get("data-act") == state.act.as_ref()
                }
            }
        });
        if let Some(row) = matching {
            self.document_active = Some(row.attrs.clone());
        }
    }

    pub(crate) fn render_layers(&mut self) {
        let focus = self.focus_state();
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for layer in &self.layers {
            groups.insert(layer.id.clone(), Vec::new());
        }
        let first_id = self
            .layers
            .first()
            .map(|layer| layer.id.clone())
            .unwrap_or_default();
        for el in &self.elements {
            let layer_id = self
                .layer_for(el)
                .map(|layer| layer.id.clone())
                .unwrap_or_else(|| first_id.clone());
            groups.entry(layer_id).or_default().push(el.id.clone());
        }
        let layers = self.layers.clone();
        let elements = self.elements.clone();
        let selected = self.selected_ids.clone();
        let active_layer = self.active_layer_id.clone();
        let mut rows = Vec::new();
        for layer in layers.iter().rev() {
            let mut attrs = BTreeMap::new();
            attrs.insert("data-layer-id".to_string(), layer.id.clone());
            let mut classes = vec!["layer-item".to_string()];
            if layer.id == active_layer {
                classes.push("active".to_string());
            }
            rows.push(LayerRow {
                tag: "div".to_string(),
                classes,
                attrs,
                text: layer.name.clone(),
            });
            for (class, act, text) in [
                ("layer-visibility", "vis", if layer.hidden { "◌" } else { "◉" }),
                ("layer-lock", "lock", if layer.locked { "🔒" } else { "🔓" }),
            ] {
                let mut attrs = BTreeMap::new();
                attrs.insert("data-act".to_string(), act.to_string());
                attrs.insert("data-layer-id".to_string(), layer.id.clone());
                rows.push(LayerRow {
                    tag: "button".to_string(),
                    classes: vec![class.to_string()],
                    attrs,
                    text: text.to_string(),
                });
            }
            if let Some(ids) = groups.get(&layer.id) {
                for id in ids.iter().rev() {
                    if let Some(el) = elements.iter().find(|el| &el.id == id) {
                        let index = elements
                            .iter()
                            .position(|entry| entry.id == el.id)
                            .unwrap_or(0);
                        let mut attrs = BTreeMap::new();
                        attrs.insert("data-element-index".to_string(), index.to_string());
                        attrs.insert("data-element-id".to_string(), el.id.clone());
                        attrs.insert("data-layer-id".to_string(), layer.id.clone());
                        let mut classes = vec!["layer-element".to_string()];
                        if selected.contains(&el.id) {
                            classes.push("active".to_string());
                        }
                        rows.push(LayerRow {
                            tag: "button".to_string(),
                            classes,
                            attrs,
                            text: format!("{}", el.kind),
                        });
                    }
                }
            }
        }
        self.layer_rows = rows;
        self.restore_focus(focus);
    }

    pub(crate) fn click_layer_element(&mut self, element_id: &str, additive: bool) {
        let Some(el) = self.elem(element_id).cloned() else {
            return;
        };
        if let Some(layer_id) = self.layer_for(&el).map(|layer| layer.id.clone()) {
            if let Some(layer) = self.layers.iter_mut().find(|layer| layer.id == layer_id) {
                if layer.hidden {
                    layer.hidden = false;
                }
            }
        }
        self.select_element(&el.id, additive);
    }

    pub(crate) fn select_element(&mut self, element_id: &str, additive: bool) {
        self.set_selection_note("");
        let Some(el) = self.elem(element_id).cloned() else {
            return;
        };
        let group = el.group.clone();
        if additive {
            let candidates: Vec<String> = match &group {
                Some(group_id) => self
                    .elements
                    .iter()
                    .filter(|item| item.group.as_deref() == Some(group_id.as_str()))
                    .map(|item| item.id.clone())
                    .collect(),
                None => vec![el.id.clone()],
            };
            let all_in = candidates
                .iter()
                .all(|id| self.selected_ids.contains(id));
            for id in candidates {
                if all_in {
                    self.selected_ids.retain(|entry| entry != &id);
                } else if !self.selected_ids.contains(&id) {
                    self.selected_ids.push(id);
                }
            }
        } else {
            self.selected_ids.clear();
            match &group {
                Some(group_id) => {
                    for item in &self.elements {
                        if item.group.as_deref() == Some(group_id.as_str()) {
                            self.selected_ids.push(item.id.clone());
                        }
                    }
                }
                None => self.selected_ids.push(el.id.clone()),
            }
        }
        self.primary_id = if self.selected_ids.contains(&el.id) {
            Some(el.id.clone())
        } else {
            self.selected_ids.first().cloned()
        };
        if let Some(primary) = self.primary_id.clone() {
            if let Some(current) = self.elem(&primary).cloned() {
                if self.is_locked(&current) {
                    self.locked_note();
                }
            }
        }
        self.render_layers();
    }
}

fn type_code(kind: &str) -> Option<u64> {
    match kind {
        "rectangle" => Some(1),
        "ellipse" => Some(2),
        "line" => Some(3),
        "arrow" => Some(4),
        "connector" => Some(5),
        "text" => Some(6),
        "image" => Some(7),
        "sticky" => Some(8),
        "frame" => Some(9),
        "pencil" => Some(10),
        "brush" => Some(11),
        "eraser" => Some(12),
        "freehand_path" => Some(13),
        _ => None,
    }
}

fn code_type(code: u64) -> Option<&'static str> {
    match code {
        1 => Some("rectangle"),
        2 => Some("ellipse"),
        3 => Some("line"),
        4 => Some("arrow"),
        5 => Some("connector"),
        6 => Some("text"),
        7 => Some("image"),
        8 => Some("sticky"),
        9 => Some("frame"),
        10 => Some("pencil"),
        11 => Some("brush"),
        12 => Some("eraser"),
        13 => Some("freehand_path"),
        _ => None,
    }
}

fn short_for(long: &str) -> Option<&'static str> {
    match long {
        "id" => Some("i"),
        "type" => Some("t"),
        "x" => Some("x"),
        "y" => Some("y"),
        "x1" => Some("a"),
        "y1" => Some("b"),
        "x2" => Some("c"),
        "y2" => Some("d"),
        "width" => Some("w"),
        "height" => Some("h"),
        "stroke" => Some("s"),
        "fill" => Some("f"),
        "strokeWidth" => Some("k"),
        "rotation" => Some("r"),
        "opacity" => Some("o"),
        "fontSize" => Some("z"),
        "text" => Some("e"),
        "points" => Some("p"),
        "imgSrc" => Some("m"),
        "layer" => Some("l"),
        _ => None,
    }
}

fn long_for(short: &str) -> Option<&'static str> {
    match short {
        "i" => Some("id"),
        "t" => Some("type"),
        "x" => Some("x"),
        "y" => Some("y"),
        "a" => Some("x1"),
        "b" => Some("y1"),
        "c" => Some("x2"),
        "d" => Some("y2"),
        "w" => Some("width"),
        "h" => Some("height"),
        "s" => Some("stroke"),
        "f" => Some("fill"),
        "k" => Some("strokeWidth"),
        "r" => Some("rotation"),
        "o" => Some("opacity"),
        "z" => Some("fontSize"),
        "e" => Some("text"),
        "p" => Some("points"),
        "m" => Some("imgSrc"),
        "l" => Some("layer"),
        _ => None,
    }
}

fn is_number_field(name: &str) -> bool {
    matches!(
        name,
        "x" | "y"
            | "x1"
            | "y1"
            | "x2"
            | "y2"
            | "width"
            | "height"
            | "strokeWidth"
            | "rotation"
            | "opacity"
            | "fontSize"
    )
}

fn encode_number(value: &Value) -> Value {
    if let Some(number) = value.as_f64() {
        if number.is_nan() {
            return json!("~nan");
        }
        if number.is_infinite() && number.is_sign_positive() {
            return json!("~inf");
        }
        if number.is_infinite() && number.is_sign_negative() {
            return json!("~-inf");
        }
    }
    value.clone()
}

fn decode_number(value: &Value) -> Value {
    if let Some(text) = value.as_str() {
        match text {
            "~-0" => return json!(-0.0),
            "~nan" => return json!("~nan"),
            "~inf" => return json!("~inf"),
            "~-inf" => return json!("~-inf"),
            _ => {}
        }
    }
    value.clone()
}

fn encode_points(points: &Value) -> Value {
    let Some(items) = points.as_array() else {
        return points.clone();
    };
    if items.first().map(|item| item.is_object()).unwrap_or(false) {
        let mut flat = Vec::new();
        for point in items {
            flat.push(encode_number(point.get("x").unwrap_or(&Value::Null)));
            flat.push(encode_number(point.get("y").unwrap_or(&Value::Null)));
        }
        Value::Array(flat)
    } else {
        Value::Array(items.iter().map(encode_number).collect())
    }
}

fn decode_points(points: &Value) -> Value {
    let Some(items) = points.as_array() else {
        return points.clone();
    };
    if items.is_empty() || items.first().map(|item| item.is_object()).unwrap_or(false) {
        return Value::Array(
            items
                .iter()
                .map(|point| {
                    if point.is_object() {
                        json!({
                            "x": decode_number(point.get("x").unwrap_or(&Value::Null)),
                            "y": decode_number(point.get("y").unwrap_or(&Value::Null)),
                        })
                    } else {
                        decode_number(point)
                    }
                })
                .collect(),
        );
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < items.len() {
        out.push(json!({
            "x": decode_number(&items[i]),
            "y": decode_number(items.get(i + 1).unwrap_or(&Value::Null)),
        }));
        i += 2;
    }
    Value::Array(out)
}

fn encode_element(element: &Value) -> Value {
    let Some(source) = element.as_object() else {
        return json!({});
    };
    let mut target = Map::new();
    let mut handled: HashSet<String> = HashSet::new();
    for long in [
        "id", "type", "x", "y", "x1", "y1", "x2", "y2", "width", "height", "stroke",
        "fill", "strokeWidth", "rotation", "opacity", "fontSize", "text", "points",
        "imgSrc", "layer",
    ] {
        handled.insert(long.to_string());
        if long == "type" {
            let value = source.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match type_code(value) {
                Some(code) => {
                    target.insert("t".to_string(), json!(code));
                }
                None => {
                    target.insert("t".to_string(), json!(0));
                    if source.contains_key("type") {
                        target.insert("$t".to_string(), json!(value));
                    }
                }
            }
            continue;
        }
        if long == "points" {
            if let Some(points) = source.get("points") {
                target.insert("p".to_string(), encode_points(points));
            }
            continue;
        }
        let Some(value) = source.get(long) else {
            continue;
        };
        if long == "imgSrc" {
            target.insert("m".to_string(), value.clone());
        } else if let Some(short) = short_for(long) {
            let encoded = if is_number_field(long) {
                encode_number(value)
            } else {
                value.clone()
            };
            target.insert(short.to_string(), encoded);
        }
    }
    let mut extras = Map::new();
    for (key, value) in source {
        if handled.contains(key) || key == "img" || key == "$x" {
            continue;
        }
        extras.insert(key.clone(), value.clone());
    }
    if !extras.is_empty() {
        target.insert("$x".to_string(), Value::Object(extras));
    }
    Value::Object(target)
}

fn decode_element(element: &Value) -> Value {
    let Some(source) = element.as_object() else {
        return json!({});
    };
    let compact = source.get("t").map(|v| v.is_number()).unwrap_or(false)
        && !source.contains_key("type");
    if !compact {
        return Value::Object(source.clone());
    }
    let mut target = Map::new();
    for (short, value) in source {
        if short == "$x" {
            continue;
        }
        if short == "t" {
            let kind = value
                .as_u64()
                .and_then(code_type)
                .map(|s| s.to_string())
                .or_else(|| source.get("$t").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| "rectangle".to_string());
            target.insert("type".to_string(), json!(kind));
            continue;
        }
        if short == "$t" {
            continue;
        }
        let Some(long) = long_for(short) else {
            continue;
        };
        if long == "points" {
            target.insert("points".to_string(), decode_points(value));
        } else if is_number_field(long) {
            target.insert(long.to_string(), decode_number(value));
        } else {
            target.insert(long.to_string(), value.clone());
        }
    }
    if let Some(extras) = source.get("$x").and_then(|v| v.as_object()) {
        for (key, value) in extras {
            target.insert(key.clone(), value.clone());
        }
    }
    Value::Object(target)
}

const DOCUMENT_KEYS: [&str; 8] = [
    "kind",
    "version",
    "title",
    "elements",
    "layers",
    "activeLayerId",
    "connectors",
    "generated",
];

pub(crate) fn encode_document(document: &Value) -> Value {
    let source = document.as_object();
    let mut out = Map::new();
    let kind = source
        .and_then(|s| s.get("kind"))
        .cloned()
        .unwrap_or_else(|| json!("canvas-draw"));
    out.insert("kind".to_string(), kind);
    out.insert("version".to_string(), json!(3));
    let elements = source
        .and_then(|s| s.get("elements"))
        .and_then(|v| v.as_array())
        .map(|items| items.iter().map(encode_element).collect::<Vec<_>>())
        .unwrap_or_default();
    out.insert("elements".to_string(), Value::Array(elements));
    if let Some(map) = source {
        for key in ["title", "layers", "activeLayerId", "connectors", "generated"] {
            if let Some(value) = map.get(key) {
                out.insert(key.to_string(), value.clone());
            }
        }
        let mut extras = Map::new();
        for (key, value) in map {
            if DOCUMENT_KEYS.contains(&key.as_str()) || key == "$x" {
                continue;
            }
            extras.insert(key.clone(), value.clone());
        }
        if !extras.is_empty() {
            out.insert("$x".to_string(), Value::Object(extras));
        }
    }
    Value::Object(out)
}

pub(crate) fn decode_document(input: &str) -> Value {
    let parsed = serde_json::from_str::<Value>(input).unwrap_or(Value::Null);
    let mut source = match parsed {
        Value::Array(items) => {
            let mut map = Map::new();
            map.insert("elements".to_string(), Value::Array(items));
            map
        }
        Value::Object(map) => map,
        _ => return json!({}),
    };
    let mut out = Map::new();
    out.insert(
        "kind".to_string(),
        source
            .remove("kind")
            .unwrap_or_else(|| json!("canvas-draw")),
    );
    out.insert("version".to_string(), json!(3));
    let elements = source
        .get("elements")
        .and_then(|v| v.as_array())
        .map(|items| items.iter().map(decode_element).collect::<Vec<_>>())
        .unwrap_or_default();
    out.insert("elements".to_string(), Value::Array(elements));
    for key in ["title", "layers", "activeLayerId", "connectors", "generated"] {
        if let Some(value) = source.get(key) {
            out.insert(key.to_string(), value.clone());
        }
    }
    for (key, value) in &source {
        if DOCUMENT_KEYS.contains(&key.as_str()) || key == "$x" {
            continue;
        }
        out.insert(key.clone(), value.clone());
    }
    if let Some(extras) = source.remove("$x").and_then(|v| v.as_object().cloned()) {
        for (key, value) in extras {
            if DOCUMENT_KEYS.contains(&key.as_str()) {
                continue;
            }
            out.insert(key, value);
        }
    }
    Value::Object(out)
}
