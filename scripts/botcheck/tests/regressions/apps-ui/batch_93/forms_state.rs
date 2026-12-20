use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::forms_controls::Control;

#[derive(Clone, Debug, PartialEq)]
pub struct ProtectState {
    pub enabled: bool,
    pub password_preview: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FormsState {
    pub selected_template: String,
    pub controls: Vec<Control>,
    pub csv_text: String,
    pub mapping: BTreeMap<String, String>,
    pub record_index: i64,
    pub merged: String,
    pub signature: Option<Value>,
    pub redactions: Vec<Value>,
    pub protect: ProtectState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    pub id: String,
    pub role: String,
    pub aria_live: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusRegion {
    pub id: String,
    pub role: String,
    pub aria_live: String,
    pub text: String,
}

pub fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn substitute(text: &str, params: Option<&BTreeMap<String, String>>) -> String {
    let mut out = text.to_string();
    let map = match params {
        Some(map) => map,
        None => return out,
    };
    for (name, value) in map {
        let pattern = format!(r"\{{\s*\$?{}\s*\}}", regex::escape(name));
        let rx = match Regex::new(&pattern) {
            Ok(rx) => rx,
            Err(_) => continue,
        };
        out = rx
            .replace_all(&out, |_: &regex::Captures<'_>| value.to_string())
            .to_string();
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Translator {
    Missing,
    Constant(&'static str),
    EchoFallback,
}

pub fn tr(
    key: &str,
    fallback: &str,
    params: Option<&BTreeMap<String, String>>,
    translator: Translator,
) -> String {
    let mut value = if fallback.is_empty() {
        key.to_string()
    } else {
        fallback.to_string()
    };
    match translator {
        Translator::Missing => {}
        Translator::Constant(text) => value = text.to_string(),
        Translator::EchoFallback => {
            value = if fallback.is_empty() {
                key.to_string()
            } else {
                fallback.to_string()
            };
        }
    }
    if translator == Translator::EchoFallback && value == fallback && params.is_some() {
        value = substitute(fallback, params);
    }
    value
}

fn base36(mut value: u64) -> String {
    if value == 0 {
        return "0".to_string();
    }
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut chars = Vec::new();
    while value > 0 {
        let digit = (value % 36) as usize;
        chars.push(DIGITS[digit] as char);
        value /= 36;
    }
    chars.reverse();
    chars.into_iter().collect()
}

pub fn uid(prefix: &str, use_crypto: bool) -> String {
    let tail = if use_crypto {
        "aaaaaaaa".to_string()
    } else {
        format!("{}9", base36(1_700_000_000_000))
    };
    format!("{prefix}-{tail}")
}

pub fn default_state() -> FormsState {
    FormsState {
        selected_template: String::new(),
        controls: Vec::new(),
        csv_text: String::new(),
        mapping: BTreeMap::new(),
        record_index: 0,
        merged: String::new(),
        signature: None,
        redactions: Vec::new(),
        protect: ProtectState {
            enabled: false,
            password_preview: String::new(),
        },
    }
}

fn control_to_json(control: &Control) -> Value {
    json!({
        "id": control.id.clone(),
        "type": control.typ.clone(),
        "label": control.label.clone(),
        "options": control.options.clone(),
        "value": control.value.clone(),
        "required": control.required,
        "placeholder": control.placeholder.clone(),
    })
}

fn control_from_json(value: &Value) -> Option<Control> {
    let map = match value {
        Value::Object(map) => map,
        _ => return None,
    };
    let string_field = |key: &str| match map.get(key) {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    };
    let id = string_field("id");
    let typ = match map.get("type") {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        _ => "text".to_string(),
    };
    let options = match map.get("options") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(text) => Some(text.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let required = matches!(map.get("required"), Some(Value::Bool(true)));
    Some(Control {
        id,
        typ,
        label: string_field("label"),
        options,
        value: string_field("value"),
        required,
        placeholder: string_field("placeholder"),
    })
}

pub fn state_to_json(state: &FormsState) -> Value {
    json!({
        "selectedTemplate": state.selected_template.clone(),
        "controls": state.controls.iter().map(control_to_json).collect::<Vec<_>>(),
        "csvText": state.csv_text.clone(),
        "mapping": state.mapping.clone(),
        "recordIndex": state.record_index,
        "merged": state.merged.clone(),
        "signature": state.signature.clone(),
        "redactions": state.redactions.clone(),
        "protect": {
            "enabled": state.protect.enabled,
            "passwordPreview": state.protect.password_preview.clone(),
        },
    })
}

pub fn state_to_string(state: &FormsState) -> String {
    match serde_json::to_string(&state_to_json(state)) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

pub fn load_state_value(stored: Option<&Value>) -> FormsState {
    let fresh = default_state();
    let empty = serde_json::Map::new();
    let map = match stored {
        Some(Value::Object(map)) => map,
        _ => &empty,
    };
    let string_field = |key: &str, fallback: &str| match map.get(key) {
        Some(Value::String(text)) => text.clone(),
        _ => fallback.to_string(),
    };
    let controls = match map.get("controls") {
        Some(Value::Array(items)) => items.iter().filter_map(control_from_json).collect(),
        _ => fresh.controls.clone(),
    };
    let mapping = match map.get("mapping") {
        Some(Value::Object(entries)) => entries
            .iter()
            .filter_map(|(key, value)| match value {
                Value::String(text) => Some((key.clone(), text.clone())),
                _ => None,
            })
            .collect(),
        Some(Value::Array(_)) => BTreeMap::new(),
        _ => fresh.mapping.clone(),
    };
    let record_index = match map.get("recordIndex") {
        Some(Value::Number(number)) => match number.as_i64() {
            Some(value) => value,
            None => fresh.record_index,
        },
        _ => fresh.record_index,
    };
    let signature = match map.get("signature") {
        Some(Value::Object(object)) => Some(Value::Object(object.clone())),
        _ => None,
    };
    let redactions = match map.get("redactions") {
        Some(Value::Array(items)) => items.clone(),
        _ => fresh.redactions.clone(),
    };
    let protect_map = match map.get("protect") {
        Some(Value::Object(protect)) => Some(protect),
        _ => None,
    };
    let protect = match protect_map {
        Some(protect) => ProtectState {
            enabled: matches!(protect.get("enabled"), Some(Value::Bool(true))),
            password_preview: match protect.get("passwordPreview") {
                Some(Value::String(text)) => text.clone(),
                _ => String::new(),
            },
        },
        None => ProtectState {
            enabled: false,
            password_preview: String::new(),
        },
    };
    FormsState {
        selected_template: string_field("selectedTemplate", &fresh.selected_template),
        controls,
        csv_text: string_field("csvText", &fresh.csv_text),
        mapping,
        record_index,
        merged: string_field("merged", &fresh.merged),
        signature,
        redactions,
        protect,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusResult {
    Close,
    None,
    Focus { index: usize, key: String },
}

pub fn focus_move(keys: &[&str], current: &str, key: &str, shift: bool) -> FocusResult {
    if key == "Escape" {
        return FocusResult::Close;
    }
    if key != "Tab" || keys.is_empty() {
        return FocusResult::None;
    }
    let mut index = match keys.iter().position(|item| *item == current) {
        Some(position) => position,
        None => 0,
    };
    let len = keys.len();
    index = if shift {
        (index + len - 1) % len
    } else {
        (index + 1) % len
    };
    FocusResult::Focus {
        index,
        key: keys[index].to_string(),
    }
}
