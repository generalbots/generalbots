use regex::Regex;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        let parent = current.parent().map(|p| p.to_path_buf());
        match parent {
            Some(path) => current = path,
            None => return PathBuf::from("."),
        }
    }
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn forbid_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(rx.is_match(text), "{label}: missing /{pattern}/");
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(!rx.is_match(text), "{label}: forbidden /{pattern}/");
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn element_string(el: &Value, key: &str) -> String {
    match el.get(key).and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

pub fn element_number(el: &Value, key: &str) -> f64 {
    match el.get(key).and_then(Value::as_f64) {
        Some(value) => value,
        None => 0.0,
    }
}

pub fn set_element_number(el: &mut Value, key: &str, value: f64) {
    if let Some(obj) = el.as_object_mut() {
        obj.insert(key.to_string(), json!(value));
    }
}

pub fn set_element_string(el: &mut Value, key: &str, value: &str) {
    if let Some(obj) = el.as_object_mut() {
        obj.insert(key.to_string(), json!(value));
    }
}

pub fn has_endpoints(el: &Value) -> bool {
    ["x1", "y1", "x2", "y2"].iter().all(|key| match el.get(*key) {
        Some(value) => !value.is_null(),
        None => false,
    })
}

pub fn element_box(el: &Value) -> (f64, f64, f64, f64) {
    let kind = element_string(el, "type");
    let directional = matches!(kind.as_str(), "line" | "arrow" | "connector");
    let width_is_number = match el.get("width") {
        Some(value) => value.is_number(),
        None => false,
    };
    if has_endpoints(el) && (directional || !width_is_number) {
        let x1 = element_number(el, "x1");
        let y1 = element_number(el, "y1");
        let x2 = element_number(el, "x2");
        let y2 = element_number(el, "y2");
        (
            x1.min(x2),
            y1.min(y2),
            (x2 - x1).abs(),
            (y2 - y1).abs(),
        )
    } else {
        let x = element_number(el, "x");
        let y = element_number(el, "y");
        let width = element_number(el, "width");
        let height = element_number(el, "height");
        (
            if width < 0.0 { x + width } else { x },
            if height < 0.0 { y + height } else { y },
            width.abs(),
            height.abs(),
        )
    }
}
