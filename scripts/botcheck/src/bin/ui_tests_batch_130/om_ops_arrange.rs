//! Rust mirror of alignment, distribution and sizing operations from
//! `slides/modules/47_om_ops.js`.

use super::om_model::{
    bounds, ensure_slide, fresh, move_objects, num, rect, update_connectors,
};
use super::om_ops_model::{scale_node, targets};
use super::om_state::Om;
use serde_json::{json, Value};

impl Om {
    pub fn align(&mut self, mode: &str, ids: Option<&[String]>) -> bool {
        let list = targets(self, ids);
        if list.is_empty() {
            return false;
        }
        let key = self.slide_key(None);
        let slide = self.slide(None).unwrap_or_else(fresh);
        let reference = if list.len() == 1 {
            let size = &slide["size"];
            json!({
                "x": 0.0, "y": 0.0,
                "w": num(size.get("w"), 960.0), "h": num(size.get("h"), 540.0)
            })
        } else {
            match bounds(&slide, &list) {
                Some(value) => value,
                None => return false,
            }
        };
        let mode_owned = mode.to_string();
        self.mutate("align objects", |state| {
            let s = ensure_slide(state, &key);
            for id in &list {
                let r = match rect(s, id) {
                    Some(value) => value,
                    None => continue,
                };
                let rx = num(r.get("x"), 0.0);
                let ry = num(r.get("y"), 0.0);
                let rw = num(r.get("w"), 0.0);
                let rh = num(r.get("h"), 0.0);
                let ref_x = num(reference.get("x"), 0.0);
                let ref_y = num(reference.get("y"), 0.0);
                let ref_w = num(reference.get("w"), 0.0);
                let ref_h = num(reference.get("h"), 0.0);
                let mut dx = 0.0;
                let mut dy = 0.0;
                match mode_owned.as_str() {
                    "left" => dx = ref_x - rx,
                    "hcenter" => dx = ref_x + (ref_w - rw) / 2.0 - rx,
                    "right" => dx = ref_x + ref_w - (rx + rw),
                    "top" => dy = ref_y - ry,
                    "vcenter" => dy = ref_y + (ref_h - rh) / 2.0 - ry,
                    "bottom" => dy = ref_y + ref_h - (ry + rh),
                    _ => {}
                }
                if dx != 0.0 || dy != 0.0 {
                    move_objects(s, &[id.clone()], dx, dy);
                }
            }
        });
        true
    }

    fn spacing(&mut self, axis: &str, list: &[String], include_edges: bool) -> bool {
        let key = self.slide_key(None);
        let slide = self.slide(None).unwrap_or_else(fresh);
        let size = &slide["size"];
        let horizontal = axis == "h";
        let limit = if horizontal {
            num(size.get("w"), 960.0)
        } else {
            num(size.get("h"), 540.0)
        };
        let lead = if horizontal { "x" } else { "y" };
        let span = if horizontal { "w" } else { "h" };
        let mut sorted: Vec<(String, Value)> = list
            .iter()
            .filter_map(|id| rect(&slide, id).map(|r| (id.clone(), r)))
            .collect();
        sorted.sort_by(|a, b| {
            let av = num(a.1.get(lead), 0.0);
            let bv = num(b.1.get(lead), 0.0);
            av.partial_cmp(&bv).unwrap_or(std::cmp::Ordering::Equal)
        });
        if sorted.len() < 2 {
            return false;
        }
        self.mutate("distribute objects", |state| {
            let s = ensure_slide(state, &key);
            let total: f64 = sorted.iter().map(|(_, r)| num(r.get(span), 0.0)).sum();
            let first = num(sorted.first().and_then(|(_, r)| r.get(lead)), 0.0);
            let last_pair = match sorted.last() {
                Some(pair) => pair,
                None => return,
            };
            let last = num(last_pair.1.get(lead), 0.0) + num(last_pair.1.get(span), 0.0);
            let available = if include_edges { limit } else { last - first };
            let gap = (available - total) / (sorted.len() as f64 - 1.0);
            let mut cursor = if include_edges {
                ((limit - total - gap * (sorted.len() as f64 - 1.0)) / 2.0).max(0.0)
            } else {
                first
            };
            for (id, r) in &sorted {
                let delta = cursor - num(r.get(lead), 0.0);
                move_objects(
                    s,
                    std::slice::from_ref(id),
                    if horizontal { delta } else { 0.0 },
                    if horizontal { 0.0 } else { delta },
                );
                cursor += num(r.get(span), 0.0) + gap;
            }
        });
        true
    }

    pub fn distribute(&mut self, axis: &str, ids: Option<&[String]>) -> bool {
        let list = targets(self, ids);
        if list.len() < 3 {
            return false;
        }
        self.spacing(axis, &list, false)
    }

    pub fn space_evenly(&mut self, axis: &str, ids: Option<&[String]>) -> bool {
        let list = targets(self, ids);
        if list.len() < 2 {
            return false;
        }
        self.spacing(axis, &list, true)
    }

    pub fn equal_size(&mut self, dimension: &str, ids: Option<&[String]>) -> bool {
        let list = targets(self, ids);
        if list.is_empty() {
            return false;
        }
        let key = self.slide_key(None);
        let slide = self.slide(None).unwrap_or_else(fresh);
        let mut max_w = 0.0f64;
        let mut max_h = 0.0f64;
        for id in &list {
            if let Some(r) = rect(&slide, id) {
                max_w = max_w.max(num(r.get("w"), 0.0));
                max_h = max_h.max(num(r.get("h"), 0.0));
            }
        }
        let dim = dimension.to_string();
        self.mutate("make objects same size", |state| {
            let s = ensure_slide(state, &key);
            for id in &list {
                let r = match rect(s, id) {
                    Some(value) => value,
                    None => continue,
                };
                let w = num(r.get("w"), 0.0);
                let h = num(r.get("h"), 0.0);
                let sx = if dim != "h" && w > 0.0 { max_w / w } else { 1.0 };
                let sy = if dim != "w" && h > 0.0 { max_h / h } else { 1.0 };
                scale_node(s, id, sx, sy);
            }
            update_connectors(s);
        });
        true
    }

    pub fn setting(&mut self, key: &str, value: Value) {
        let field = key.to_string();
        self.mutate("change snapping setting", |state| {
            state["settings"][field.as_str()] = value;
        });
    }
}
