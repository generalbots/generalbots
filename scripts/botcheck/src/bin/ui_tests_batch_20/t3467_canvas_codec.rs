//! Document codec/measure wrapper for #3467.

pub use super::t3467_json::*;
pub use super::t3467_codec_elems::{decode_element, encode_element};
use super::t3467_codec_elems::{decode_elements, encode_elements, kind_or_default, DOCUMENT_KEYS};

pub fn encode_document(document: &JVal) -> JVal {
    let empty = JVal::Obj(Vec::new());
    let source_obj = match document {
        JVal::Obj(_) => document,
        _ => &empty,
    };
    let mut out = vec![
        ("kind".to_string(), kind_or_default(source_obj)),
        ("version".to_string(), num(3.0)),
        ("elements".to_string(), encode_elements(source_obj.get("elements"))),
    ];
    for key in ["title", "layers", "activeLayerId", "connectors", "generated"] {
        if let Some(value) = source_obj.get(key) {
            out.push((key.to_string(), value.clone()));
        }
    }
    let mut extras = Vec::new();
    if let Some(entries) = source_obj.as_obj() {
        for (key, value) in entries {
            if DOCUMENT_KEYS.contains(&key.as_str()) || key.as_str() == "$x" {
                continue;
            }
            extras.push((key.clone(), value.clone()));
        }
    }
    if !extras.is_empty() {
        out.push(("$x".to_string(), JVal::Obj(extras)));
    }
    JVal::Obj(out)
}

pub fn decode_document(input: &str) -> Result<JVal, String> {
    let parsed = parse_json(input)?;
    let parsed = match parsed {
        JVal::Arr(items) => JVal::object(vec![("elements", JVal::Arr(items))]),
        JVal::Obj(_) => parsed,
        _ => return Err("canvas-draw: not an object".to_string()),
    };
    let mut out = vec![
        ("kind".to_string(), kind_or_default(&parsed)),
        ("version".to_string(), num(3.0)),
        ("elements".to_string(), decode_elements(parsed.get("elements"))),
    ];
    for key in ["title", "layers", "activeLayerId", "connectors", "generated"] {
        if let Some(value) = parsed.get(key) {
            out.push((key.to_string(), value.clone()));
        }
    }
    if let Some(entries) = parsed.as_obj() {
        for (key, value) in entries {
            if DOCUMENT_KEYS.contains(&key.as_str()) || key.as_str() == "$x" {
                continue;
            }
            out.push((key.clone(), value.clone()));
        }
    }
    if let Some(JVal::Obj(extras)) = parsed.get("$x") {
        for (key, value) in extras {
            if DOCUMENT_KEYS.contains(&key.as_str()) {
                continue;
            }
            if let Some((_, slot)) = out.iter_mut().find(|(name, _)| name.as_str() == key.as_str()) {
                *slot = value.clone();
            } else {
                out.push((key.clone(), value.clone()));
            }
        }
    }
    Ok(JVal::Obj(out))
}

fn legacy_document(document: &JVal) -> JVal {
    let empty = JVal::Obj(Vec::new());
    let source = match document {
        JVal::Obj(_) => document,
        _ => &empty,
    };
    let mut out = vec![
        ("kind".to_string(), kind_or_default(source)),
        ("version".to_string(), num(2.0)),
    ];
    if let Some(title) = source.get("title") {
        out.push(("title".to_string(), title.clone()));
    }
    out.push((
        "elements".to_string(),
        match source.get("elements").and_then(JVal::as_arr) {
            Some(items) => JVal::Arr(items.clone()),
            None => JVal::Arr(Vec::new()),
        },
    ));
    out.push((
        "connectors".to_string(),
        source.get("connectors").cloned().unwrap_or(JVal::Arr(Vec::new())),
    ));
    if let Some(generated) = source.get("generated") {
        out.push(("generated".to_string(), generated.clone()));
    }
    JVal::Obj(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    pub before: usize,
    pub after: usize,
    pub saved: i64,
    pub percent: f64,
}

pub fn measure(document: &JVal) -> Measure {
    let before = json_stringify(&legacy_document(document)).len();
    let after = json_stringify(&encode_document(document)).len();
    let saved = before as i64 - after as i64;
    let percent = if before > 0 {
        ((saved as f64 / before as f64) * 10000.0).round() / 100.0
    } else {
        0.0
    };
    Measure { before, after, saved, percent }
}

pub fn type_codes() -> Vec<(&'static str, i64)> {
    vec![
        ("rectangle", 1),
        ("ellipse", 2),
        ("line", 3),
        ("arrow", 4),
        ("connector", 5),
        ("text", 6),
        ("image", 7),
        ("sticky", 8),
        ("frame", 9),
        ("pencil", 10),
        ("brush", 11),
        ("eraser", 12),
        ("freehand_path", 13),
    ]
}
