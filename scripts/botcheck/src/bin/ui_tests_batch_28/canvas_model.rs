use serde_json::Value;
use std::collections::BTreeMap;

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

}

#[path = "canvas_model_part2.rs"]
mod canvas_model_part2;
pub(crate) use canvas_model_part2::{decode_document, encode_document};
#[path = "canvas_model_part3.rs"]
mod canvas_model_part3;
