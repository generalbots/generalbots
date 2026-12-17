//! Rust mirror of the operations in `slides/modules/47_om_ops.js`.

use super::om_model::{
    by_id, descendants, ensure_slide, move_objects, next_z, num, top_level, update_connectors,
};
use super::om_state::Om;
use serde_json::{json, Value};

pub fn targets(om: &Om, ids: Option<&[String]>) -> Vec<String> {
    match ids {
        Some(list) if !list.is_empty() => list.to_vec(),
        _ => om.selection.clone(),
    }
}

fn push_value(slide: &mut Value, field: &str, value: Value) {
    if let Some(items) = slide.get_mut(field).and_then(|v| v.as_array_mut()) {
        items.push(value);
    }
}

fn set_z(slide: &mut Value, id: &str, z: f64) {
    for field in ["objects", "groups"] {
        if let Some(items) = slide.get_mut(field).and_then(|v| v.as_array_mut()) {
            for node in items {
                if node.get("id").and_then(|v| v.as_str()) == Some(id) {
                    node["z"] = json!(z);
                }
            }
        }
    }
}

fn set_field(slide: &mut Value, id: &str, field: &str, value: Value) {
    for collection in ["objects", "groups"] {
        if let Some(items) = slide.get_mut(collection).and_then(|v| v.as_array_mut()) {
            for node in items {
                if node.get("id").and_then(|v| v.as_str()) == Some(id) {
                    node[field] = value.clone();
                }
            }
        }
    }
}

fn node_ids(nodes: &[Value]) -> Vec<String> {
    nodes
        .iter()
        .filter_map(|n| n.get("id").and_then(|v| v.as_str()).map(str::to_string))
        .collect()
}

pub fn scale_node(slide: &mut Value, id: &str, sx: f64, sy: f64) {
    let has_x = by_id(slide, id)
        .and_then(|node| node.get("x"))
        .is_some();
    if !has_x {
        let ids: Vec<String> = descendants(slide, id)
            .into_iter()
            .filter(|node| node.get("x").is_some())
            .filter_map(|node| node.get("id").and_then(|v| v.as_str()).map(str::to_string))
            .collect();
        for child_id in ids {
            for field in ["objects", "groups"] {
                if let Some(items) = slide.get_mut(field).and_then(|v| v.as_array_mut()) {
                    for node in items {
                        if node.get("id").and_then(|v| v.as_str()) == Some(child_id.as_str()) {
                            let x = num(node.get("x"), 0.0);
                            let y = num(node.get("y"), 0.0);
                            let w = num(node.get("w"), 0.0);
                            let h = num(node.get("h"), 0.0);
                            node["x"] = json!(x + (w - w * sx) / 2.0);
                            node["y"] = json!(y + (h - h * sy) / 2.0);
                            node["w"] = json!(w * sx);
                            node["h"] = json!(h * sy);
                        }
                    }
                }
            }
        }
        return;
    }
    for field in ["objects", "groups"] {
        if let Some(items) = slide.get_mut(field).and_then(|v| v.as_array_mut()) {
            for node in items {
                if node.get("id").and_then(|v| v.as_str()) == Some(id) {
                    let w = num(node.get("w"), 0.0) * sx;
                    let h = num(node.get("h"), 0.0) * sy;
                    node["w"] = json!(w.max(1.0));
                    node["h"] = json!(h.max(1.0));
                    let x = num(node.get("x"), 0.0);
                    let y = num(node.get("y"), 0.0);
                    if let Some(points) = node.get_mut("points").and_then(|v| v.as_array_mut()) {
                        for point in points {
                            let px = num(point.get("x"), 0.0);
                            let py = num(point.get("y"), 0.0);
                            point["x"] = json!(x + (px - x) * sx);
                            point["y"] = json!(y + (py - y) * sy);
                        }
                    }
                }
            }
        }
    }
}

impl Om {
    pub fn add_shape(&mut self, kind: &str, x: Option<f64>, y: Option<f64>) -> String {
        let id = self.next_uid("om");
        let key = self.slide_key(None);
        let kind_owned = kind.to_string();
        self.mutate("add object", |state| {
            let s = ensure_slide(state, &key);
            let z = next_z(s);
            let kind_ref = kind_owned.as_str();
            let is_text = kind_ref == "text";
            let shape = json!({
                "id": id, "type": kind_ref,
                "x": x.unwrap_or(120.0), "y": y.unwrap_or(90.0),
                "w": if is_text { 220.0 } else { 160.0 },
                "h": if is_text { 60.0 } else { 110.0 },
                "z": z, "groupId": null, "locked": false, "hidden": false,
                "fill": if kind_ref == "image" { "transparent" } else { "token:accent" },
                "stroke": "token:ink", "strokeWidth": 1, "lineStyle": "solid",
                "arrowStart": false, "arrowEnd": false, "opacity": 1, "shadow": "none",
                "text": "", "src": "", "alt": "", "decorative": false,
                "hyperlink": {"kind": "none", "target": ""}, "crop": null,
                "points": [], "from": null, "to": null
            });
            push_value(s, "objects", shape);
        });
        self.set_selection(&[id.clone()]);
        id
    }

    pub fn delete_selected(&mut self) -> usize {
        let ids = targets(self, None);
        if ids.is_empty() {
            return 0;
        }
        let key = self.slide_key(None);
        let mut removed = 0usize;
        self.mutate("delete objects", |state| {
            let s = ensure_slide(state, &key);
            for id in &ids {
                let mut doomed = node_ids(&descendants(s, id));
                doomed.push(id.clone());
                let before = s["objects"].as_array().map(|a| a.len()).unwrap_or(0)
                    + s["groups"].as_array().map(|a| a.len()).unwrap_or(0);
                if let Some(items) = s.get_mut("objects").and_then(|v| v.as_array_mut()) {
                    items.retain(|o| {
                        let oid = o.get("id").and_then(|v| v.as_str());
                        if doomed.iter().any(|d| Some(d.as_str()) == oid) {
                            return false;
                        }
                        let from_id = o.get("from").and_then(|f| f.get("id")).and_then(|v| v.as_str());
                        let to_id = o.get("to").and_then(|t| t.get("id")).and_then(|v| v.as_str());
                        !(from_id == Some(id.as_str()) || to_id == Some(id.as_str()))
                    });
                }
                if let Some(items) = s.get_mut("groups").and_then(|v| v.as_array_mut()) {
                    items.retain(|g| {
                        let gid = g.get("id").and_then(|v| v.as_str());
                        !doomed.iter().any(|d| Some(d.as_str()) == gid)
                    });
                }
                let after = s["objects"].as_array().map(|a| a.len()).unwrap_or(0)
                    + s["groups"].as_array().map(|a| a.len()).unwrap_or(0);
                if before > after {
                    removed += before - after;
                }
            }
            update_connectors(s);
        });
        self.clear_selection();
        removed
    }

    pub fn duplicate_selected(&mut self) -> Vec<String> {
        let ids = targets(self, None);
        if ids.is_empty() {
            return Vec::new();
        }
        let key = self.slide_key(None);
        let mut copies: Vec<String> = Vec::new();
        let mut seq = self.uid_seq;
        self.mutate("duplicate objects", |state| {
            let s = ensure_slide(state, &key);
            for id in &ids {
                let node = match by_id(s, id) {
                    Some(value) => value.clone(),
                    None => continue,
                };
                seq += 1;
                let new_id = format!("om_{seq}");
                let is_group = node.get("type").is_none();
                let mut copy = node.clone();
                copy["id"] = json!(new_id);
                let copy_x = num(copy.get("x"), 0.0) + 16.0;
                let copy_y = num(copy.get("y"), 0.0) + 16.0;
                copy["x"] = json!(copy_x);
                copy["y"] = json!(copy_y);
                let z = next_z(s) + copies.len() as f64;
                copy["z"] = json!(z);
                if copy.get("groupId").map(|v| !v.is_null()).unwrap_or(false) {
                    copy["groupId"] = Value::Null;
                }
                if copy.get("parentId").map(|v| !v.is_null()).unwrap_or(false) {
                    copy["parentId"] = Value::Null;
                }
                if copy.get("from").map(|v| !v.is_null()).unwrap_or(false)
                    || copy.get("to").map(|v| !v.is_null()).unwrap_or(false)
                {
                    copy["from"] = Value::Null;
                    copy["to"] = Value::Null;
                }
                copies.push(new_id);
                push_value(s, if is_group { "groups" } else { "objects" }, copy);
            }
        });
        self.uid_seq = seq;
        self.set_selection(&copies);
        copies
    }

    pub fn nudge(&mut self, dx: f64, dy: f64) -> bool {
        let ids = targets(self, None);
        if ids.is_empty() {
            return false;
        }
        let key = self.slide_key(None);
        self.mutate("nudge objects", |state| {
            let s = ensure_slide(state, &key);
            move_objects(s, &ids, dx, dy);
        });
        true
    }

    pub fn group(&mut self, ids: Option<&[String]>) -> Option<String> {
        let list = targets(self, ids);
        if list.len() < 2 {
            return None;
        }
        let id = self.next_uid("grp");
        let key = self.slide_key(None);
        let group_id = id.clone();
        self.mutate("group objects", |state| {
            let s = ensure_slide(state, &key);
            let z = next_z(s);
            for node_id in &list {
                let mut found = false;
                if let Some(items) = s.get_mut("objects").and_then(|v| v.as_array_mut()) {
                    for node in items {
                        if node.get("id").and_then(|v| v.as_str()) == Some(node_id.as_str()) {
                            node["groupId"] = json!(group_id);
                            found = true;
                        }
                    }
                }
                if !found {
                    if let Some(items) = s.get_mut("groups").and_then(|v| v.as_array_mut()) {
                        for node in items {
                            if node.get("id").and_then(|v| v.as_str()) == Some(node_id.as_str()) {
                                node["parentId"] = json!(group_id);
                            }
                        }
                    }
                }
            }
            let group = json!({
                "id": group_id, "parentId": null, "children": list.clone(), "z": z,
                "locked": false, "hidden": false
            });
            push_value(s, "groups", group);
        });
        self.set_selection(&[id.clone()]);
        Some(id)
    }

    pub fn ungroup(&mut self, ids: Option<&[String]>) -> usize {
        let list = targets(self, ids);
        let key = self.slide_key(None);
        let mut released: Vec<String> = Vec::new();
        self.mutate("ungroup objects", |state| {
            let s = ensure_slide(state, &key);
            for gid in &list {
                let group = match s
                    .get("groups")
                    .and_then(|v| v.as_array())
                    .and_then(|items| items.iter().find(|g| g.get("id").and_then(|v| v.as_str()) == Some(gid.as_str())))
                {
                    Some(value) => value.clone(),
                    None => continue,
                };
                if let Some(children) = group.get("children").and_then(|v| v.as_array()) {
                    for child in children {
                        if let Some(id) = child.as_str() {
                            released.push(id.to_string());
                        }
                    }
                }
                let parent = group
                    .get("parentId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let parent_value = match parent {
                    Some(text) => json!(text),
                    None => Value::Null,
                };
                if let Some(objects) = s.get_mut("objects").and_then(|v| v.as_array_mut()) {
                    for o in objects {
                        if o.get("groupId").and_then(|v| v.as_str()) == Some(gid.as_str()) {
                            o["groupId"] = parent_value.clone();
                        }
                    }
                }
                if let Some(groups) = s.get_mut("groups").and_then(|v| v.as_array_mut()) {
                    for g in groups.iter_mut() {
                        if g.get("parentId").and_then(|v| v.as_str()) == Some(gid.as_str()) {
                            g["parentId"] = parent_value.clone();
                        }
                    }
                    groups.retain(|g| g.get("id").and_then(|v| v.as_str()) != Some(gid.as_str()));
                }
            }
        });
        if !released.is_empty() {
            self.set_selection(&released);
        }
        released.len()
    }

    pub fn z_order(&mut self, mode: &str, ids: Option<&[String]>) -> bool {
        let list = targets(self, ids);
        if list.is_empty() {
            return false;
        }
        let key = self.slide_key(None);
        self.mutate("change layer order", |state| {
            let s = ensure_slide(state, &key);
            let nodes = top_level(s);
            let picked: Vec<Value> = nodes
                .iter()
                .filter(|n| n.get("id").and_then(|v| v.as_str()).map(|id| list.iter().any(|x| x == id)).unwrap_or(false))
                .cloned()
                .collect();
            let rest: Vec<Value> = nodes
                .iter()
                .filter(|n| !n.get("id").and_then(|v| v.as_str()).map(|id| list.iter().any(|x| x == id)).unwrap_or(false))
                .cloned()
                .collect();
            let ordered: Vec<Value> = match mode {
                "front" => rest.iter().chain(picked.iter()).cloned().collect(),
                "back" => picked.iter().chain(rest.iter()).cloned().collect(),
                "forward" => {
                    let mut ordered = rest.clone();
                    let mut sorted = picked.clone();
                    sorted.sort_by(|a, b| num(a.get("z"), 0.0).partial_cmp(&num(b.get("z"), 0.0)).unwrap_or(std::cmp::Ordering::Equal));
                    for node in sorted {
                        let z = num(node.get("z"), 0.0);
                        let at = ordered.iter().position(|o| num(o.get("z"), 0.0) > z);
                        let pos = match at {
                            Some(index) => index + 1,
                            None => ordered.len(),
                        };
                        ordered.insert(pos, node);
                    }
                    ordered
                }
                _ => {
                    let mut ordered = rest.clone();
                    let mut sorted = picked.clone();
                    sorted.sort_by(|a, b| num(a.get("z"), 0.0).partial_cmp(&num(b.get("z"), 0.0)).unwrap_or(std::cmp::Ordering::Equal));
                    for node in sorted {
                        let z = num(node.get("z"), 0.0);
                        let mut last: i64 = -1;
                        for (index, item) in ordered.iter().enumerate() {
                            if num(item.get("z"), 0.0) < z {
                                last = index as i64;
                            }
                        }
                        let pos = if last < 0 { 0 } else { last as usize };
                        ordered.insert(pos, node);
                    }
                    ordered
                }
            };
            for (index, node) in ordered.iter().enumerate() {
                if let Some(id) = node.get("id").and_then(|v| v.as_str()) {
                    set_z(s, id, (index + 1) as f64);
                }
            }
        });
        true
    }

    pub fn lock_hide(&mut self, property: &str, value: bool, ids: Option<&[String]>) -> bool {
        let list = targets(self, ids);
        if list.is_empty() {
            return false;
        }
        let key = self.slide_key(None);
        let prop = property.to_string();
        self.mutate("change object visibility", |state| {
            let s = ensure_slide(state, &key);
            for id in &list {
                let is_group = s
                    .get("groups")
                    .and_then(|v| v.as_array())
                    .map(|items| items.iter().any(|g| g.get("id").and_then(|v| v.as_str()) == Some(id.as_str())))
                    .unwrap_or(false);
                set_field(s, id, &prop, json!(value));
                if is_group {
                    for child in descendants(s, id) {
                        if let Some(cid) = child.get("id").and_then(|v| v.as_str()) {
                            set_field(s, cid, &prop, json!(value));
                        }
                    }
                }
            }
        });
        true
    }
}
