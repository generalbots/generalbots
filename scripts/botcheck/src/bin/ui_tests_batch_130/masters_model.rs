//! Rust mirror of the pure state/cascade helpers in
//! `slides/modules/60_masters_state.js` and `61_masters_cascade.js`.

use serde_json::{json, Value};

pub const TOKEN_KEYS: &[&str] = &[
    "color.dk1", "color.lt1", "color.dk2", "color.lt2",
    "color.accent1", "color.accent2", "color.accent3",
    "color.accent4", "color.accent5", "color.accent6",
    "font.major", "font.minor", "effect.style",
];
pub const ROLES: &[&str] = &[
    "title", "subtitle", "body", "picture", "chart", "table", "date", "footer", "number",
];
pub const EFFECTS: &[&str] = &["flat", "subtle", "dramatic"];

pub fn role_bindings() -> Value {
    json!({
        "title": {"font": "font.major", "color": "color.dk1"},
        "subtitle": {"font": "font.minor", "color": "color.dk2"},
        "body": {"font": "font.minor", "color": "color.dk1"},
        "date": {"font": "font.minor", "color": "color.dk2"},
        "footer": {"font": "font.minor", "color": "color.dk2"},
        "number": {"font": "font.minor", "color": "color.dk2"},
        "picture": {"fill": "color.accent1"},
        "chart": {"fill": "color.accent1"},
        "table": {"fill": "color.accent2"}
    })
}

pub fn default_flat() -> Value {
    let mut map = serde_json::Map::new();
    for key in TOKEN_KEYS {
        map.insert((*key).to_string(), json!(""));
    }
    map.insert("effect.style".to_string(), json!("flat"));
    Value::Object(map)
}

fn layout(id: &str, name: &str, placeholders: Value) -> Value {
    json!({
        "id": id, "name": name, "background": "", "footer": "", "number": false,
        "themeOverrides": {}, "placeholders": placeholders
    })
}

pub fn fresh() -> Value {
    json!({
        "version": 1,
        "master": {"name": "Default master", "defaultThemeId": "theme_default"},
        "themes": {
            "theme_default": {
                "id": "theme_default", "name": "Corporate", "followIdentity": true,
                "flat": default_flat()
            }
        },
        "layouts": [
            layout("layout_title", "Title slide", json!({
                "title": {"x": 80, "y": 180, "w": 800, "h": 120},
                "subtitle": {"x": 80, "y": 310, "w": 800, "h": 60},
                "footer": {"x": 80, "y": 500, "w": 400, "h": 24},
                "number": {"x": 860, "y": 500, "w": 40, "h": 24}
            })),
            layout("layout_body", "Title and content", json!({
                "title": {"x": 60, "y": 40, "w": 840, "h": 80},
                "body": {"x": 60, "y": 140, "w": 840, "h": 340},
                "footer": {"x": 60, "y": 500, "w": 400, "h": 24},
                "number": {"x": 860, "y": 500, "w": 40, "h": 24}
            })),
            layout("layout_section", "Section header", json!({
                "title": {"x": 100, "y": 220, "w": 760, "h": 100},
                "body": {"x": 100, "y": 330, "w": 760, "h": 80},
                "number": {"x": 860, "y": 500, "w": 40, "h": 24}
            }))
        ],
        "slides": {},
        "brand": {
            "fonts": ["", ""],
            "palette": ["", "", "", ""],
            "logoUrl": "", "locked": false, "mode": "warn"
        },
        "templates": []
    })
}

pub fn tr(fallback: &str, params: &Value) -> String {
    let mut out = fallback.to_string();
    if let Some(map) = params.as_object() {
        for (name, value) in map {
            let replacement = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            out = out.replace(&format!("{{{name}}}"), &replacement);
            out = out.replace(&format!("{{ ${name} }}"), &replacement);
        }
    }
    out
}

pub fn default_theme_id(state: &Value) -> String {
    state
        .get("master")
        .and_then(|m| m.get("defaultThemeId"))
        .and_then(|v| v.as_str())
        .unwrap_or("theme_default")
        .to_string()
}

pub fn theme_for(state: &Value, slide: Option<&Value>) -> Option<Value> {
    let from_slide = slide
        .and_then(|s| s.get("themeId"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let id = match from_slide {
        Some(id) => id.to_string(),
        None => default_theme_id(state),
    };
    state
        .get("themes")
        .and_then(|themes| themes.get(&id))
        .cloned()
}

pub fn layout_for(state: &Value, slide: Option<&Value>) -> Option<Value> {
    let id = slide
        .and_then(|s| s.get("layoutId"))
        .and_then(|v| v.as_str())?;
    state
        .get("layouts")
        .and_then(|layouts| layouts.as_array())
        .and_then(|items| items.iter().find(|item| item.get("id").and_then(|v| v.as_str()) == Some(id)))
        .cloned()
}

pub fn resolve(state: &Value, slide_key: &str, key: &str) -> Value {
    let slide = state
        .get("slides")
        .and_then(|slides| slides.get(slide_key))
        .cloned()
        .unwrap_or_else(|| json!({}));
    if let Some(value) = slide
        .get("overrides")
        .and_then(|o| o.as_object())
        .and_then(|o| o.get(key))
    {
        return json!({"value": value, "source": "slide", "explicit": true});
    }
    if let Some(layout) = layout_for(state, Some(&slide)) {
        if let Some(value) = layout
            .get("themeOverrides")
            .and_then(|o| o.as_object())
            .and_then(|o| o.get(key))
        {
            return json!({"value": value, "source": "layout", "explicit": false});
        }
    }
    if let Some(theme) = theme_for(state, Some(&slide)) {
        if let Some(value) = theme
            .get("flat")
            .and_then(|o| o.as_object())
            .and_then(|o| o.get(key))
        {
            return json!({"value": value, "source": "master", "explicit": false});
        }
    }
    json!({"value": null, "source": "none", "explicit": false})
}

pub fn effective_style(state: &Value, slide_key: &str) -> Value {
    let mut out = serde_json::Map::new();
    for key in TOKEN_KEYS {
        out.insert((*key).to_string(), resolve(state, slide_key, key));
    }
    Value::Object(out)
}

pub fn set_master_token(
    state: &mut Value,
    theme_id: Option<&str>,
    key: &str,
    value: Value,
) -> Vec<String> {
    let id = match theme_id {
        Some(text) if !text.is_empty() => text.to_string(),
        _ => default_theme_id(state),
    };
    let default_id = default_theme_id(state);
    let found = state
        .get("themes")
        .and_then(|themes| themes.get(&id))
        .is_some();
    if !found {
        return Vec::new();
    }
    if let Some(theme) = state.get_mut("themes").and_then(|themes| themes.get_mut(&id)) {
        if let Some(flat) = theme.get_mut("flat").and_then(|f| f.as_object_mut()) {
            flat.insert(key.to_string(), value);
        }
        if let Some(obj) = theme.as_object_mut() {
            obj.insert("followIdentity".to_string(), json!(false));
        }
    }
    let mut affected = Vec::new();
    if let Some(slides) = state.get("slides").and_then(|s| s.as_object()) {
        for (slide_key, slide) in slides {
            let slide_theme = slide
                .get("themeId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_id);
            if slide_theme != id.as_str() {
                continue;
            }
            let overridden = slide
                .get("overrides")
                .and_then(|o| o.as_object())
                .map(|o| o.contains_key(key))
                .unwrap_or(false);
            if !overridden {
                affected.push(slide_key.clone());
            }
        }
    }
    affected.sort_by_key(|k| k.parse::<i64>().unwrap_or(i64::MAX));
    affected
}

pub fn ensure_slide<'a>(state: &'a mut Value, key: &str) -> &'a mut Value {
    let slot = &mut state["slides"][key];
    if !slot.is_object() {
        *slot = json!({"themeId": null, "layoutId": null, "overrides": {}});
    }
    if !slot.get("overrides").map(|v| v.is_object()).unwrap_or(false) {
        slot["overrides"] = json!({});
    }
    slot
}

pub fn set_override(state: &mut Value, slide_key: &str, key: &str, value: Value) {
    let slide = ensure_slide(state, slide_key);
    if let Some(overrides) = slide.get_mut("overrides").and_then(|o| o.as_object_mut()) {
        overrides.insert(key.to_string(), value);
    }
}

pub fn clear_override(state: &mut Value, slide_key: &str, key: &str) {
    let slide = ensure_slide(state, slide_key);
    if let Some(overrides) = slide.get_mut("overrides").and_then(|o| o.as_object_mut()) {
        overrides.remove(key);
    }
}

fn diff_keys(state: &Value, slide_keys: Option<&[String]>) -> Vec<String> {
    match slide_keys {
        Some(list) if !list.is_empty() => list.to_vec(),
        _ => {
            let mut keys: Vec<String> = state
                .get("slides")
                .and_then(|s| s.as_object())
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            keys.sort_by_key(|k| k.parse::<i64>().unwrap_or(i64::MAX));
            keys
        }
    }
}

pub fn diff_apply(
    state: &Value,
    slide_keys: Option<&[String]>,
    theme_id: Option<&str>,
    layout_id: Option<&str>,
) -> Vec<Value> {
    let keys = diff_keys(state, slide_keys);
    let mut probe = state.clone();
    for key in &keys {
        let slide = ensure_slide(&mut probe, key);
        if let Some(theme) = theme_id {
            slide["themeId"] = json!(theme);
        }
        if let Some(layout) = layout_id {
            slide["layoutId"] = json!(layout);
        }
    }
    let mut rows = Vec::new();
    for key in &keys {
        let mut changes = Vec::new();
        for token in TOKEN_KEYS {
            let before = resolve(state, key, token);
            let after = resolve(&probe, key, token);
            if before.get("value") != after.get("value") {
                let source = if matches!(after.get("explicit"), Some(Value::Bool(true))) {
                    "slide"
                } else {
                    match after.get("source").and_then(|v| v.as_str()) {
                        Some(text) => text,
                        None => "none",
                    }
                };
                changes.push(json!({
                    "key": token,
                    "before": before.get("value").cloned().unwrap_or(Value::Null),
                    "after": after.get("value").cloned().unwrap_or(Value::Null),
                    "source": source
                }));
            }
        }
        if let Some(layout) = layout_id {
            let before_layout = state
                .get("slides")
                .and_then(|s| s.get(key))
                .and_then(|s| layout_for(state, Some(s)));
            let after_layout = probe
                .get("slides")
                .and_then(|s| s.get(key))
                .and_then(|s| layout_for(&probe, Some(s)));
            let before_name = before_layout
                .and_then(|l| l.get("name").and_then(|v| v.as_str()).map(str::to_string))
                .unwrap_or_default();
            let after_name = after_layout
                .and_then(|l| l.get("name").and_then(|v| v.as_str()).map(str::to_string))
                .unwrap_or_default();
            if before_name != after_name {
                changes.push(json!({
                    "key": "layout", "before": before_name, "after": after_name, "source": "layout"
                }));
            }
        }
        if !changes.is_empty() {
            rows.push(json!({"slideKey": key, "changes": changes}));
        }
    }
    rows
}

pub fn apply_theme(
    state: &mut Value,
    slide_keys: Option<&[String]>,
    theme_id: &str,
) -> Vec<Value> {
    let rows = diff_apply(state, slide_keys, Some(theme_id), None);
    for key in diff_keys(state, slide_keys) {
        let slide = ensure_slide(state, &key);
        slide["themeId"] = json!(theme_id);
    }
    rows
}

pub fn apply_layout(
    state: &mut Value,
    slide_keys: Option<&[String]>,
    layout_id: &str,
) -> Vec<Value> {
    let rows = diff_apply(state, slide_keys, None, Some(layout_id));
    for key in diff_keys(state, slide_keys) {
        let slide = ensure_slide(state, &key);
        slide["layoutId"] = json!(layout_id);
    }
    rows
}

