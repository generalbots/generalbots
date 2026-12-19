//! Element codec for #3467 (types, keys, points, encode/decode element).

use std::collections::HashSet;
use super::t3467_json::*;

fn type_code(label: &str) -> Option<i64> {
    match label {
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

fn code_type(code: i64) -> Option<&'static str> {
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

const KEYS: [(&str, &str); 20] = [
    ("id", "i"),
    ("type", "t"),
    ("x", "x"),
    ("y", "y"),
    ("x1", "a"),
    ("y1", "b"),
    ("x2", "c"),
    ("y2", "d"),
    ("width", "w"),
    ("height", "h"),
    ("stroke", "s"),
    ("fill", "f"),
    ("strokeWidth", "k"),
    ("rotation", "r"),
    ("opacity", "o"),
    ("fontSize", "z"),
    ("text", "e"),
    ("points", "p"),
    ("imgSrc", "m"),
    ("layer", "l"),
];

fn long_for_short(short: &str) -> Option<&'static str> {
    KEYS.iter().find(|(_, code)| *code == short).map(|(long, _)| *long)
}

fn is_number_field(name: &str) -> bool {
    matches!(
        name,
        "x" | "y" | "x1" | "y1" | "x2" | "y2" | "width" | "height" | "strokeWidth"
            | "rotation" | "opacity" | "fontSize"
    )
}

fn encode_number(value: &JVal) -> JVal {
    match value {
        JVal::Num(Num::NaN) => JVal::Str("~nan".to_string()),
        JVal::Num(Num::PosInf) => JVal::Str("~inf".to_string()),
        JVal::Num(Num::NegInf) => JVal::Str("~-inf".to_string()),
        JVal::Num(Num::NegZero) => JVal::Str("~-0".to_string()),
        other => other.clone(),
    }
}

fn decode_number(value: &JVal) -> JVal {
    match value {
        JVal::Str(text) => match text.as_str() {
            "~-0" => JVal::Num(Num::NegZero),
            "~nan" => JVal::Num(Num::NaN),
            "~inf" => JVal::Num(Num::PosInf),
            "~-inf" => JVal::Num(Num::NegInf),
            _ => value.clone(),
        },
        other => other.clone(),
    }
}

fn encode_points(points: &JVal) -> JVal {
    let items = match points.as_arr() {
        Some(value) => value,
        None => return points.clone(),
    };
    if items.is_empty() {
        return JVal::Arr(Vec::new());
    }
    if matches!(&items[0], JVal::Obj(_)) {
        let mut flat = Vec::new();
        for point in items {
            let x = point.get("x").cloned().unwrap_or(JVal::Null);
            let y = point.get("y").cloned().unwrap_or(JVal::Null);
            flat.push(encode_number(&x));
            flat.push(encode_number(&y));
        }
        return JVal::Arr(flat);
    }
    JVal::Arr(items.iter().map(encode_number).collect())
}

fn decode_points(points: &JVal) -> JVal {
    let items = match points.as_arr() {
        Some(value) => value,
        None => return points.clone(),
    };
    if items.is_empty() || matches!(&items[0], JVal::Obj(_)) {
        let mut out = Vec::new();
        for point in items {
            if matches!(point, JVal::Obj(_)) {
                let x = point.get("x").cloned().unwrap_or(JVal::Null);
                let y = point.get("y").cloned().unwrap_or(JVal::Null);
                out.push(JVal::object(vec![("x", decode_number(&x)), ("y", decode_number(&y))]));
            } else {
                out.push(decode_number(point));
            }
        }
        return JVal::Arr(out);
    }
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < items.len() {
        let x = decode_number(&items[index]);
        let y = if index + 1 < items.len() {
            decode_number(&items[index + 1])
        } else {
            JVal::Null
        };
        out.push(JVal::object(vec![("x", x), ("y", y)]));
        index += 2;
    }
    JVal::Arr(out)
}

fn encode_type(type_value: Option<&JVal>, target: &mut Vec<(String, JVal)>) {
    if let Some(JVal::Str(label)) = type_value {
        if let Some(code) = type_code(label) {
            target.push(("t".to_string(), num(code as f64)));
            return;
        }
    }
    target.push(("t".to_string(), num(0.0)));
    if let Some(value) = type_value {
        let text = value.as_str().map(str::to_string).unwrap_or_else(|| json_stringify(value));
        target.push(("$t".to_string(), JVal::Str(text)));
    }
}

pub fn encode_element(element: &JVal) -> JVal {
    let empty = Vec::new();
    let source = element.as_obj().unwrap_or(&empty);
    let source_obj = JVal::Obj(source.clone());
    let mut target: Vec<(String, JVal)> = Vec::new();
    let mut handled: HashSet<String> = HashSet::new();
    for (long, short) in KEYS {
        handled.insert(long.to_string());
        if long == "type" {
            encode_type(source_obj.get("type"), &mut target);
            continue;
        }
        if long == "points" {
            if let Some(value) = source_obj.get("points") {
                target.push(("p".to_string(), encode_points(value)));
            }
            continue;
        }
        if let Some(value) = source_obj.get(long) {
            if long == "imgSrc" {
                target.push(("m".to_string(), value.clone()));
            } else if is_number_field(long) {
                target.push((short.to_string(), encode_number(value)));
            } else {
                target.push((short.to_string(), value.clone()));
            }
        }
    }
    if !target.iter().any(|(key, _)| key.as_str() == "m") {
        if let Some(src) = source_obj.get("img").and_then(|img| img.get("src")) {
            if !src.is_null() {
                target.push(("m".to_string(), src.clone()));
            }
        }
    }
    let mut extras = Vec::new();
    for (key, value) in source {
        if handled.contains(key.as_str()) || key.as_str() == "img" || key.as_str() == "$x" {
            continue;
        }
        extras.push((key.clone(), value.clone()));
    }
    if !extras.is_empty() {
        target.push(("$x".to_string(), JVal::Obj(extras)));
    }
    JVal::Obj(target)
}

pub fn decode_element(element: &JVal) -> JVal {
    let empty = Vec::new();
    let source = element.as_obj().unwrap_or(&empty);
    let source_obj = JVal::Obj(source.clone());
    let compact = matches!(source_obj.get("t"), Some(JVal::Num(_))) && !source_obj.has("type");
    if !compact {
        let mut legacy_val = JVal::Obj(source.clone());
        if !legacy_val.has("width") && legacy_val.has("w") {
            let w = legacy_val.get("w").cloned().unwrap_or(JVal::Null);
            let h = legacy_val.get("h").cloned().unwrap_or(JVal::Null);
            legacy_val.set("width", w);
            legacy_val.set("height", h);
        }
        return legacy_val;
    }
    let mut target: Vec<(String, JVal)> = Vec::new();
    for (short, value) in source {
        if short.as_str() == "$x" {
            continue;
        }
        if short.as_str() == "t" {
            let code = match value {
                JVal::Num(Num::Fin(number)) => *number as i64,
                _ => 0,
            };
            let label = code_type(code)
                .map(str::to_string)
                .or_else(|| source_obj.get("$t").and_then(JVal::as_str).map(str::to_string))
                .unwrap_or_else(|| "rectangle".to_string());
            target.push(("type".to_string(), JVal::Str(label)));
            continue;
        }
        if short.as_str() == "$t" {
            continue;
        }
        let long = match long_for_short(short.as_str()) {
            Some(value) => value,
            None => continue,
        };
        if long == "points" {
            let decoded = decode_points(source_obj.get("p").unwrap_or(&JVal::Null));
            target.push(("points".to_string(), decoded));
        } else if is_number_field(long) {
            target.push((long.to_string(), decode_number(value)));
        } else {
            target.push((long.to_string(), value.clone()));
        }
    }
    if let Some(JVal::Obj(extras)) = source_obj.get("$x") {
        for (key, value) in extras {
            if let Some((_, slot)) = target.iter_mut().find(|(name, _)| name.as_str() == key.as_str()) {
                *slot = value.clone();
            } else {
                target.push((key.clone(), value.clone()));
            }
        }
    }
    JVal::Obj(target)
}

pub(super) fn encode_elements(elements: Option<&JVal>) -> JVal {
    match elements.and_then(JVal::as_arr) {
        Some(items) => JVal::Arr(items.iter().map(encode_element).collect()),
        None => JVal::Arr(Vec::new()),
    }
}

pub(super) fn decode_elements(elements: Option<&JVal>) -> JVal {
    match elements.and_then(JVal::as_arr) {
        Some(items) => JVal::Arr(items.iter().map(decode_element).collect()),
        None => JVal::Arr(Vec::new()),
    }
}

pub(super) const DOCUMENT_KEYS: [&str; 8] = [
    "kind",
    "version",
    "title",
    "elements",
    "layers",
    "activeLayerId",
    "connectors",
    "generated",
];


pub(super) fn kind_or_default(source: &JVal) -> JVal {
    if let Some(JVal::Str(kind)) = source.get("kind") {
        if !kind.is_empty() {
            return JVal::Str(kind.clone());
        }
    }
    JVal::Str("canvas-draw".to_string())
}
