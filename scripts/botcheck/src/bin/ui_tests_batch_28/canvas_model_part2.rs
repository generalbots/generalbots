use serde_json::{json, Map, Value};
use std::collections::HashSet;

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
