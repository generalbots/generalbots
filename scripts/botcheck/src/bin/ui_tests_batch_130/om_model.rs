//! Rust mirror of the pure core in `slides/modules/46_om_state.js` and
//! `47_om_ops.js`. DOM dialogs/canvas are covered by static checks in `om_ui.rs`.

use serde_json::{json, Value};

pub const LIMIT: usize = 80;

pub fn fresh() -> Value {
    json!({
        "version": 1,
        "settings": {
            "rulers": true, "grid": false, "snap": true, "smartGuides": true, "gridSize": 10
        },
        "slides": {}
    })
}

pub fn presets() -> Vec<Value> {
    vec![
        json!({"id": "16:9", "w": 960, "h": 540}),
        json!({"id": "4:3", "w": 720, "h": 540}),
        json!({"id": "a4", "w": 794, "h": 1123}),
    ]
}

pub fn preset(id: &str) -> Option<Value> {
    presets()
        .into_iter()
        .find(|item| item.get("id").and_then(|v| v.as_str()) == Some(id))
}

pub fn load_state(raw: Option<&str>) -> Value {
    let text = match raw {
        Some(value) if !value.is_empty() => value,
        _ => return fresh(),
    };
    let parsed: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return fresh(),
    };
    if !parsed.is_object()
        || !parsed.get("slides").map(|v| v.is_object()).unwrap_or(false)
    {
        return fresh();
    }
    let mut state = parsed;
    if !state.get("settings").map(|v| v.is_object()).unwrap_or(false) {
        state["settings"] = json!({
            "rulers": true, "grid": false, "snap": true, "smartGuides": true, "gridSize": 10
        });
    }
    state
}

pub fn num(value: Option<&Value>, fallback: f64) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().filter(|n| n.is_finite()).unwrap_or(fallback),
        Some(Value::String(text)) => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .unwrap_or(fallback),
        _ => fallback,
    }
}

pub fn blank_slide() -> Value {
    json!({
        "size": preset("16:9").unwrap_or(Value::Null),
        "objects": [], "groups": [], "nextZ": 1, "guides": []
    })
}

pub fn ensure_slide<'a>(state: &'a mut Value, key: &str) -> &'a mut Value {
    let slot = &mut state["slides"][key];
    if !slot.is_object() {
        *slot = blank_slide();
    }
    for field in ["objects", "groups", "guides"] {
        if !slot.get(field).map(|v| v.is_array()).unwrap_or(false) {
            slot[field] = json!([]);
        }
    }
    slot
}

pub fn next_z(slide: &Value) -> f64 {
    let mut max = 0.0f64;
    for field in ["objects", "groups"] {
        if let Some(items) = slide.get(field).and_then(|v| v.as_array()) {
            for item in items {
                let z = num(item.get("z"), 0.0);
                if z > max {
                    max = z;
                }
            }
        }
    }
    max + 1.0
}

pub fn by_id<'a>(slide: &'a Value, id: &str) -> Option<&'a Value> {
    for field in ["objects", "groups"] {
        if let Some(items) = slide.get(field).and_then(|v| v.as_array()) {
            if let Some(found) = items
                .iter()
                .find(|item| item.get("id").and_then(|v| v.as_str()) == Some(id))
            {
                return Some(found);
            }
        }
    }
    None
}

pub fn child_objects(slide: &Value, group_id: Option<&str>) -> Vec<Value> {
    slide
        .get("objects")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter(|o| match group_id {
                    Some(id) => o.get("groupId").and_then(|v| v.as_str()) == Some(id),
                    None => o
                        .get("groupId")
                        .and_then(|v| v.as_str())
                        .map(|s| s.is_empty())
                        .unwrap_or(true),
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub fn child_groups(slide: &Value, parent_id: Option<&str>) -> Vec<Value> {
    slide
        .get("groups")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter(|g| match parent_id {
                    Some(id) => g.get("parentId").and_then(|v| v.as_str()) == Some(id),
                    None => g
                        .get("parentId")
                        .and_then(|v| v.as_str())
                        .map(|s| s.is_empty())
                        .unwrap_or(true),
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub fn descendants(slide: &Value, id: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(objects) = slide.get("objects").and_then(|v| v.as_array()) {
        for object in objects {
            if object.get("groupId").and_then(|v| v.as_str()) == Some(id) {
                out.push(object.clone());
            }
        }
    }
    if let Some(groups) = slide.get("groups").and_then(|v| v.as_array()) {
        for group in groups {
            if group.get("parentId").and_then(|v| v.as_str()) == Some(id) {
                out.push(group.clone());
                if let Some(group_id) = group.get("id").and_then(|v| v.as_str()) {
                    out.extend(descendants(slide, group_id));
                }
            }
        }
    }
    out
}

pub fn group_of(obj: Option<&Value>) -> Option<String> {
    let value = obj?;
    if let Some(group_id) = value.get("groupId").and_then(|v| v.as_str()) {
        if !group_id.is_empty() {
            return Some(group_id.to_string());
        }
    }
    value
        .get("parentId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn top_level(slide: &Value) -> Vec<Value> {
    let mut nodes = child_groups(slide, None);
    nodes.extend(child_objects(slide, None));
    nodes.sort_by(|a, b| {
        num(a.get("z"), 0.0)
            .partial_cmp(&num(b.get("z"), 0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    nodes
}

pub fn union(rects: &[Value]) -> Option<Value> {
    if rects.is_empty() {
        return None;
    }
    let mut left = f64::INFINITY;
    let mut top = f64::INFINITY;
    let mut right = f64::NEG_INFINITY;
    let mut bottom = f64::NEG_INFINITY;
    for rect in rects {
        if rect.is_null() {
            continue;
        }
        let x = num(rect.get("x"), f64::NAN);
        let y = num(rect.get("y"), f64::NAN);
        let w = num(rect.get("w"), 0.0);
        let h = num(rect.get("h"), 0.0);
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        left = left.min(x);
        top = top.min(y);
        right = right.max(x + w);
        bottom = bottom.max(y + h);
    }
    if !left.is_finite() {
        return None;
    }
    Some(json!({"x": left, "y": top, "w": right - left, "h": bottom - top}))
}

pub fn rect(slide: &Value, id: &str) -> Option<Value> {
    if let Some(objects) = slide.get("objects").and_then(|v| v.as_array()) {
        if let Some(obj) = objects.iter().find(|o| o.get("id").and_then(|v| v.as_str()) == Some(id)) {
            return Some(json!({
                "x": num(obj.get("x"), 0.0), "y": num(obj.get("y"), 0.0),
                "w": num(obj.get("w"), 0.0), "h": num(obj.get("h"), 0.0)
            }));
        }
    }
    let group_exists = slide
        .get("groups")
        .and_then(|v| v.as_array())
        .map(|groups| groups.iter().any(|g| g.get("id").and_then(|v| v.as_str()) == Some(id)))
        .unwrap_or(false);
    if !group_exists {
        return None;
    }
    let parts: Vec<Value> = descendants(slide, id)
        .into_iter()
        .filter(|node| node.get("x").is_some())
        .map(|node| json!({
            "x": num(node.get("x"), 0.0), "y": num(node.get("y"), 0.0),
            "w": num(node.get("w"), 0.0), "h": num(node.get("h"), 0.0)
        }))
        .collect();
    if parts.is_empty() {
        return Some(json!({"x": 0, "y": 0, "w": 0, "h": 0}));
    }
    union(&parts)
}

pub fn bounds(slide: &Value, ids: &[String]) -> Option<Value> {
    let rects: Vec<Value> = ids
        .iter()
        .map(|id| rect(slide, id).unwrap_or(Value::Null))
        .collect();
    union(&rects)
}

pub fn anchor_point(slide: &Value, reference: Option<&Value>) -> Option<Value> {
    let reference = reference?;
    let id = reference.get("id").and_then(|v| v.as_str())?;
    let r = rect(slide, id)?;
    let x0 = num(r.get("x"), 0.0);
    let y0 = num(r.get("y"), 0.0);
    let w = num(r.get("w"), 0.0);
    let h = num(r.get("h"), 0.0);
    let mut x = x0 + w / 2.0;
    let mut y = y0 + h / 2.0;
    match reference.get("anchor").and_then(|v| v.as_str()) {
        Some("left") => x = x0,
        Some("right") => x = x0 + w,
        Some("top") => y = y0,
        Some("bottom") => y = y0 + h,
        _ => {}
    }
    Some(json!({"x": x, "y": y}))
}

pub fn update_connectors(slide: &mut Value) {
    let snapshot = slide.clone();
    let count = match snapshot.get("objects").and_then(|v| v.as_array()) {
        Some(items) => items.len(),
        None => return,
    };
    for index in 0..count {
        let object = match snapshot["objects"].get(index) {
            Some(value) => value,
            None => continue,
        };
        if object.get("type").and_then(|v| v.as_str()) != Some("connector") {
            continue;
        }
        let a = match anchor_point(&snapshot, object.get("from")) {
            Some(value) => value,
            None => continue,
        };
        let b = match anchor_point(&snapshot, object.get("to")) {
            Some(value) => value,
            None => continue,
        };
        let ax = num(a.get("x"), 0.0);
        let ay = num(a.get("y"), 0.0);
        let bx = num(b.get("x"), 0.0);
        let by = num(b.get("y"), 0.0);
        slide["objects"][index]["x"] = json!(ax.min(bx));
        slide["objects"][index]["y"] = json!(ay.min(by));
        slide["objects"][index]["w"] = json!((bx - ax).abs());
        slide["objects"][index]["h"] = json!((by - ay).abs());
        slide["objects"][index]["_a"] = a;
        slide["objects"][index]["_b"] = b;
    }
}

fn move_node_by_id(slide: &mut Value, id: &str, dx: f64, dy: f64) {
    for field in ["objects", "groups"] {
        if let Some(items) = slide.get_mut(field).and_then(|v| v.as_array_mut()) {
            for node in items {
                if node.get("id").and_then(|v| v.as_str()) == Some(id) {
                    if node.get("x").is_some() && node.get("locked").and_then(|v| v.as_bool()) != Some(true) {
                        let x = num(node.get("x"), 0.0) + dx;
                        let y = num(node.get("y"), 0.0) + dy;
                        node["x"] = json!(x);
                        node["y"] = json!(y);
                    }
                    return;
                }
            }
        }
    }
}

pub fn move_objects(slide: &mut Value, ids: &[String], dx: f64, dy: f64) {
    for id in ids {
        let direct = slide
            .get("objects")
            .and_then(|v| v.as_array())
            .and_then(|items| items.iter().find(|o| o.get("id").and_then(|v| v.as_str()) == Some(id.as_str())))
            .cloned();
        if let Some(obj) = direct {
            if obj.get("type").and_then(|v| v.as_str()) != Some("connector") {
                if obj.get("locked").and_then(|v| v.as_bool()) != Some(true) {
                    move_node_by_id(slide, id, dx, dy);
                }
                continue;
            }
        }
        let is_group = slide
            .get("groups")
            .and_then(|v| v.as_array())
            .map(|items| items.iter().any(|g| g.get("id").and_then(|v| v.as_str()) == Some(id.as_str())))
            .unwrap_or(false);
        if is_group {
            let ids: Vec<String> = descendants(slide, id)
                .into_iter()
                .filter(|n| n.get("x").is_some())
                .filter_map(|n| n.get("id").and_then(|v| v.as_str()).map(str::to_string))
                .collect();
            for child in ids {
                move_node_by_id(slide, &child, dx, dy);
            }
        }
    }
    update_connectors(slide);
}

pub fn rescale(slide: &mut Value, from: &Value, to: &Value) -> Value {
    let from_w = num(from.get("w"), 960.0).max(1.0);
    let from_h = num(from.get("h"), 540.0).max(1.0);
    let sx = num(to.get("w"), 960.0) / from_w;
    let sy = num(to.get("h"), 540.0) / from_h;
    if let Some(items) = slide.get_mut("objects").and_then(|v| v.as_array_mut()) {
        for obj in items {
            let x = num(obj.get("x"), 0.0) * sx;
            let y = num(obj.get("y"), 0.0) * sy;
            let w = num(obj.get("w"), 0.0) * sx;
            let h = num(obj.get("h"), 0.0) * sy;
            obj["x"] = json!(x);
            obj["y"] = json!(y);
            obj["w"] = json!(w);
            obj["h"] = json!(h);
            if let Some(original) = obj.get_mut("crop").and_then(|c| c.get_mut("original")) {
                if original.is_object() {
                    for axis in ["x", "y"] {
                        if let Some(v) = original.get(axis).and_then(|v| v.as_f64()) {
                            let scale = if axis == "x" { sx } else { sy };
                            original[axis] = json!(v * scale);
                        }
                    }
                    for axis in ["w", "h"] {
                        if let Some(v) = original.get(axis).and_then(|v| v.as_f64()) {
                            let scale = if axis == "w" { sx } else { sy };
                            original[axis] = json!(v * scale);
                        }
                    }
                }
            }
            if let Some(points) = obj.get_mut("points").and_then(|v| v.as_array_mut()) {
                for point in points {
                    let px = num(point.get("x"), 0.0) * sx;
                    let py = num(point.get("y"), 0.0) * sy;
                    point["x"] = json!(px);
                    point["y"] = json!(py);
                }
            }
        }
    }
    if let Some(guides) = slide.get_mut("guides").and_then(|v| v.as_array_mut()) {
        for guide in guides {
            let at = num(guide.get("at"), 0.0);
            let scaled = if guide.get("axis").and_then(|v| v.as_str()) == Some("x") { at * sx } else { at * sy };
            guide["at"] = json!(scaled);
        }
    }
    slide["size"] = to.clone();
    update_connectors(slide);
    json!({"sx": sx, "sy": sy})
}

