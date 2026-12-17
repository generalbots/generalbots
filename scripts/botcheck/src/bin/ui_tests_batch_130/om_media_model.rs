//! Rust mirror of the media operations in `slides/modules/47_om_ops_media.js`.

use super::om_model::{
    bounds, by_id, ensure_slide, next_z, num, preset, rect, rescale, top_level, update_connectors,
};
use super::om_ops_model::targets;
use super::om_state::Om;
use serde_json::{json, Value};


fn is_member(ids: &[String], id: &str) -> bool {
    ids.iter().any(|item| item == id)
}

impl Om {
    pub fn smart_guides(
        &mut self,
        ids: &[String],
        dx: f64,
        dy: f64,
        threshold: Option<f64>,
    ) -> Value {
        let slide = self.slide(None).unwrap_or_else(super::om_model::fresh);
        let enabled = self.state["settings"]["smartGuides"].as_bool() == Some(true);
        if !enabled {
            return json!({"dx": dx, "dy": dy, "guides": []});
        }
        let limit = threshold.unwrap_or(6.0);
        let moving = match bounds(&slide, ids) {
            Some(value) => value,
            None => return json!({"dx": dx, "dy": dy, "guides": []}),
        };
        let mut candidates_x: Vec<f64> = Vec::new();
        let mut candidates_y: Vec<f64> = Vec::new();
        for node in top_level(&slide) {
            let id = match node.get("id").and_then(|v| v.as_str()) {
                Some(value) => value,
                None => continue,
            };
            if is_member(ids, id) {
                continue;
            }
            if let Some(r) = rect(&slide, id) {
                let x = num(r.get("x"), 0.0);
                let y = num(r.get("y"), 0.0);
                let w = num(r.get("w"), 0.0);
                let h = num(r.get("h"), 0.0);
                candidates_x.push(x);
                candidates_x.push(x + w / 2.0);
                candidates_x.push(x + w);
                candidates_y.push(y);
                candidates_y.push(y + h / 2.0);
                candidates_y.push(y + h);
            }
        }
        let size = &slide["size"];
        candidates_x.push(num(size.get("w"), 960.0) / 2.0);
        candidates_y.push(num(size.get("h"), 540.0) / 2.0);
        let mx = num(moving.get("x"), 0.0);
        let my = num(moving.get("y"), 0.0);
        let mw = num(moving.get("w"), 0.0);
        let mh = num(moving.get("h"), 0.0);
        let edges_x = [mx, mx + mw / 2.0, mx + mw];
        let edges_y = [my, my + mh / 2.0, my + mh];
        let mut best_x: Option<(f64, f64)> = None;
        let mut best_y: Option<(f64, f64)> = None;
        for edge in edges_x {
            for target in &candidates_x {
                let diff = *target - (edge + dx);
                if diff.abs() > limit {
                    continue;
                }
                if match best_x {
                    None => true,
                    Some((current, _)) => diff.abs() < current.abs(),
                } {
                    best_x = Some((diff, *target));
                }
            }
        }
        for edge in edges_y {
            for target in &candidates_y {
                let diff = *target - (edge + dy);
                if diff.abs() > limit {
                    continue;
                }
                if match best_y {
                    None => true,
                    Some((current, _)) => diff.abs() < current.abs(),
                } {
                    best_y = Some((diff, *target));
                }
            }
        }
        let mut guides = Vec::new();
        if let Some((_, at)) = best_x {
            guides.push(json!({"axis": "x", "at": at}));
        }
        if let Some((_, at)) = best_y {
            guides.push(json!({"axis": "y", "at": at}));
        }
        json!({
            "dx": dx + best_x.map(|(diff, _)| diff).unwrap_or(0.0),
            "dy": dy + best_y.map(|(diff, _)| diff).unwrap_or(0.0),
            "guides": guides
        })
    }

    pub fn add_connector(
        &mut self,
        from_id: &str,
        to_id: &str,
        from_anchor: &str,
        to_anchor: &str,
        style: Option<&Value>,
    ) -> Option<String> {
        if from_id.is_empty() || to_id.is_empty() {
            return None;
        }
        let id = self.next_uid("con");
        let key = self.slide_key(None);
        let id_value = id.clone();
        let from_id_owned = from_id.to_string();
        let to_id_owned = to_id.to_string();
        let from_anchor_value = if from_anchor.is_empty() { "center".to_string() } else { from_anchor.to_string() };
        let to_anchor_value = if to_anchor.is_empty() { "center".to_string() } else { to_anchor.to_string() };
        let style_clone = style.cloned();
        self.mutate("attach connector", |state| {
            let s = ensure_slide(state, &key);
            let z = next_z(s);
            let mut connector = json!({
                "id": id_value, "type": "connector", "x": 0, "y": 0, "w": 0, "h": 0, "z": z,
                "groupId": null, "locked": false, "hidden": false,
                "stroke": "token:muted", "strokeWidth": 2, "lineStyle": "solid",
                "arrowStart": false, "arrowEnd": true, "opacity": 1, "shadow": "none",
                "from": {"id": from_id_owned, "anchor": from_anchor_value},
                "to": {"id": to_id_owned, "anchor": to_anchor_value}
            });
            if let Some(map) = style_clone.as_ref().and_then(|v| v.as_object()) {
                for (name, value) in map {
                    connector[name.as_str()] = value.clone();
                }
            }
            if let Some(items) = s.get_mut("objects").and_then(|v| v.as_array_mut()) {
                items.push(connector);
            }
            update_connectors(s);
        });
        self.set_selection(&[id.clone()]);
        Some(id)
    }

    pub fn set_line_style(&mut self, props: &Value, ids: Option<&[String]>) -> bool {
        let list = targets(self, ids);
        if list.is_empty() {
            return false;
        }
        let key = self.slide_key(None);
        let props_clone = props.clone();
        self.mutate("change line style", |state| {
            let s = ensure_slide(state, &key);
            for id in &list {
                for collection in ["objects", "groups"] {
                    if let Some(items) = s.get_mut(collection).and_then(|v| v.as_array_mut()) {
                        for item in items {
                            if item.get("id").and_then(|v| v.as_str()) == Some(id.as_str()) {
                                if let Some(map) = props_clone.as_object() {
                                    for (name, value) in map {
                                        item[name.as_str()] = value.clone();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
        true
    }

    pub fn add_freeform(&mut self, points: &[Value], style: Option<&Value>) -> Option<String> {
        if points.len() < 2 {
            return None;
        }
        let id = self.next_uid("free");
        let key = self.slide_key(None);
        let points_value = points.to_vec();
        let style_clone = style.cloned();
        let id_value = id.clone();
        self.mutate("draw freeform", |state| {
            let s = ensure_slide(state, &key);
            let xs: Vec<f64> = points_value.iter().map(|p| num(p.get("x"), 0.0)).collect();
            let ys: Vec<f64> = points_value.iter().map(|p| num(p.get("y"), 0.0)).collect();
            let min_x = xs.iter().cloned().fold(f64::INFINITY, f64::min);
            let max_x = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let min_y = ys.iter().cloned().fold(f64::INFINITY, f64::min);
            let max_y = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let z = next_z(s);
            let mut shape = json!({
                "id": id_value, "type": "freeform", "x": min_x, "y": min_y,
                "w": max_x - min_x, "h": max_y - min_y,
                "z": z, "groupId": null, "locked": false, "hidden": false,
                "stroke": "token:accent", "strokeWidth": 2, "lineStyle": "solid",
                "arrowStart": false, "arrowEnd": false, "opacity": 1, "shadow": "none",
                "points": points_value, "text": "", "src": "", "alt": "", "decorative": false,
                "hyperlink": {"kind": "none", "target": ""}, "crop": null,
                "from": null, "to": null
            });
            if let Some(map) = style_clone.as_ref().and_then(|v| v.as_object()) {
                for (name, value) in map {
                    shape[name.as_str()] = value.clone();
                }
            }
            if let Some(items) = s.get_mut("objects").and_then(|v| v.as_array_mut()) {
                items.push(shape);
            }
        });
        self.set_selection(&[id.clone()]);
        Some(id)
    }

    pub fn crop(&mut self, id: &str, patch: &Value) -> bool {
        let key = self.slide_key(None);
        let slide = self.slide(None).unwrap_or_else(super::om_model::fresh);
        let is_image = slide
            .get("objects")
            .and_then(|v| v.as_array())
            .and_then(|items| items.iter().find(|o| o.get("id").and_then(|v| v.as_str()) == Some(id)))
            .map(|node| node.get("type").and_then(|v| v.as_str()) == Some("image"))
            .unwrap_or(false);
        if !is_image {
            return false;
        }
        let patch_clone = patch.clone();
        self.mutate("crop image", |state| {
            let s = ensure_slide(state, &key);
            if let Some(items) = s.get_mut("objects").and_then(|v| v.as_array_mut()) {
                for node in items {
                    if node.get("id").and_then(|v| v.as_str()) != Some(id) {
                        continue;
                    }
                    if node.get("crop").map(|c| !c.is_object()).unwrap_or(true) {
                        let original = json!({
                            "x": num(node.get("x"), 0.0), "y": num(node.get("y"), 0.0),
                            "w": num(node.get("w"), 0.0), "h": num(node.get("h"), 0.0),
                            "src": node.get("src").cloned().unwrap_or(Value::Null)
                        });
                        node["crop"] = json!({
                            "x": 0, "y": 0, "w": 1, "h": 1, "shape": "none",
                            "original": original
                        });
                    }
                    if let Some(map) = patch_clone.as_object() {
                        for (name, value) in map {
                            let is_rect = ["x", "y", "w", "h"].iter().any(|axis| *axis == name.as_str());
                            let next = if is_rect {
                                json!(num(Some(value), 0.0).clamp(0.0, 1.0))
                            } else {
                                value.clone()
                            };
                            node["crop"][name.as_str()] = next;
                        }
                    }
                }
            }
        });
        true
    }

    pub fn reset_crop(&mut self, id: &str) -> bool {
        let key = self.slide_key(None);
        let slide = self.slide(None).unwrap_or_else(super::om_model::fresh);
        let has_crop = slide
            .get("objects")
            .and_then(|v| v.as_array())
            .and_then(|items| items.iter().find(|o| o.get("id").and_then(|v| v.as_str()) == Some(id)))
            .map(|node| node.get("crop").map(|c| !c.is_null()).unwrap_or(false))
            .unwrap_or(false);
        if !has_crop {
            return false;
        }
        self.mutate("reset crop", |state| {
            let s = ensure_slide(state, &key);
            if let Some(items) = s.get_mut("objects").and_then(|v| v.as_array_mut()) {
                for node in items {
                    if node.get("id").and_then(|v| v.as_str()) != Some(id) {
                        continue;
                    }
                    let original = node
                        .get("crop")
                        .and_then(|c| c.get("original"))
                        .cloned();
                    if let Some(orig) = original {
                        for field in ["x", "y", "w", "h", "src"] {
                            if let Some(value) = orig.get(field) {
                                node[field] = value.clone();
                            }
                        }
                    }
                    node["crop"] = Value::Null;
                }
            }
        });
        true
    }

    pub fn mask(&mut self, id: &str, shape: &str) -> bool {
        let name = if shape.is_empty() { "none" } else { shape };
        self.crop(id, &json!({"shape": name}))
    }

    pub fn replace_image(&mut self, id: &str, src: &str) -> bool {
        let key = self.slide_key(None);
        let slide = self.slide(None).unwrap_or_else(super::om_model::fresh);
        let exists = slide
            .get("objects")
            .and_then(|v| v.as_array())
            .map(|items| items.iter().any(|o| o.get("id").and_then(|v| v.as_str()) == Some(id)))
            .unwrap_or(false);
        if !exists {
            return false;
        }
        let source = src.to_string();
        self.mutate("replace image", |state| {
            let s = ensure_slide(state, &key);
            if let Some(items) = s.get_mut("objects").and_then(|v| v.as_array_mut()) {
                for node in items {
                    if node.get("id").and_then(|v| v.as_str()) == Some(id) {
                        node["src"] = json!(source);
                        if let Some(original) = node.get_mut("crop").and_then(|c| c.get_mut("original")) {
                            original["src"] = json!(source);
                        }
                    }
                }
            }
        });
        true
    }

    pub fn hyperlink(&mut self, id: &str, kind: &str, target: &str) -> bool {
        let key = self.slide_key(None);
        let exists = self
            .slide(None)
            .and_then(|s| by_id(&s, id).cloned())
            .is_some();
        if !exists {
            return false;
        }
        let kind_value = if kind.is_empty() { "none".to_string() } else { kind.to_string() };
        let target_value = target.to_string();
        self.mutate("set hyperlink", |state| {
            let s = ensure_slide(state, &key);
            for collection in ["objects", "groups"] {
                if let Some(items) = s.get_mut(collection).and_then(|v| v.as_array_mut()) {
                    for node in items {
                        if node.get("id").and_then(|v| v.as_str()) == Some(id) {
                            node["hyperlink"] = json!({"kind": kind_value, "target": target_value});
                        }
                    }
                }
            }
        });
        true
    }

    pub fn alt(&mut self, id: &str, text: &str, decorative: bool) -> bool {
        let key = self.slide_key(None);
        let exists = self
            .slide(None)
            .and_then(|s| by_id(&s, id).cloned())
            .is_some();
        if !exists {
            return false;
        }
        let text_value = text.to_string();
        self.mutate("set alt text", |state| {
            let s = ensure_slide(state, &key);
            for collection in ["objects", "groups"] {
                if let Some(items) = s.get_mut(collection).and_then(|v| v.as_array_mut()) {
                    for node in items {
                        if node.get("id").and_then(|v| v.as_str()) == Some(id) {
                            node["alt"] = json!(text_value);
                            node["decorative"] = json!(decorative);
                        }
                    }
                }
            }
        });
        true
    }

    pub fn set_slide_size(&mut self, target: &Value, idx: Option<i64>) -> Option<Value> {
        let size = match target {
            Value::String(name) => match preset(name) {
                Some(value) => value,
                None => return None,
            },
            Value::Object(_) => target.clone(),
            _ => return None,
        };
        if !num(size.get("w"), f64::NAN).is_finite() || !num(size.get("h"), f64::NAN).is_finite() {
            return None;
        }
        let key = self.slide_key(idx);
        let from = self
            .slide(idx)
            .and_then(|s| s.get("size").cloned())
            .unwrap_or(Value::Null);
        let mut scale = Value::Null;
        let mut to = Value::Null;
        self.mutate("change slide size", |state| {
            let s = ensure_slide(state, &key);
            scale = rescale(s, &from, &size);
            to = s.get("size").cloned().unwrap_or(Value::Null);
        });
        Some(json!({"from": from, "to": to, "scale": scale}))
    }
}
