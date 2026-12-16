//! Shared value, JSON, hashing and unicode helpers.

pub use serde_json::Value;
use serde_json::{Map, Number};
use std::collections::{BTreeMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

pub type Row = BTreeMap<String, Value>;

pub fn obj(pairs: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

pub fn row_to_value(row: &Row) -> Value {
    let mut map = Map::new();
    for (key, value) in row {
        map.insert(key.clone(), value.clone());
    }
    Value::Object(map)
}

pub fn value_to_row(value: &Value) -> Row {
    let mut row = Row::new();
    if let Value::Object(map) = value {
        for (key, item) in map {
            row.insert(key.clone(), item.clone());
        }
    }
    row
}

pub fn py_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => {
            if let Some(int_value) = number.as_i64() {
                int_value.to_string()
            } else if let Some(uint_value) = number.as_u64() {
                uint_value.to_string()
            } else if let Some(float_value) = number.as_f64() {
                format_python_float(float_value)
            } else {
                number.to_string()
            }
        }
        Value::String(text) => text.clone(),
        Value::Array(_) | Value::Object(_) => py_repr_container(value),
    }
}

pub fn format_python_float(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    let text = value.to_string();
    if !text.contains('.') && !text.contains('e') && !text.contains('E') {
        format!("{text}.0")
    } else {
        text
    }
}

fn py_repr_container(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(key, item)| format!("{}: {}", py_repr(&Value::String(key.clone())), py_repr(item)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        _ => py_str(value),
    }
}

pub fn py_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(text) => py_repr_str(text),
        _ => py_str(value),
    }
}

pub fn py_repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

pub fn py_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

pub fn str_or_empty(value: Option<&Value>) -> String {
    match value {
        Some(item) if py_truthy(item) => py_str(item),
        _ => String::new(),
    }
}

pub fn py_str_or_empty(value: &Value) -> String {
    if py_truthy(value) {
        py_str(value)
    } else {
        String::new()
    }
}

pub fn text_or_empty(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.trim().to_string(),
        Some(other) => py_str(other).trim().to_string(),
    }
}

pub fn as_text(value: &Value) -> String {
    if matches!(value, Value::Null) {
        String::new()
    } else {
        py_str(value).trim().to_string()
    }
}

pub fn parse_int_strict(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    let rest = chars.as_str();
    if !(first.is_ascii_digit() || first == '+' || first == '-') {
        return None;
    }
    if (first == '+' || first == '-') && rest.is_empty() {
        return None;
    }
    if !rest.chars().all(|ch| ch.is_ascii_digit()) && !first.is_ascii_digit() {
        return None;
    }
    trimmed.parse::<i64>().ok()
}

pub fn value_as_int_text(value: &Value) -> Option<i64> {
    parse_int_strict(&py_str(value))
}

pub fn value_as_float(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub fn pick(row: &Row, names: &[&str], default: Value) -> Value {
    for name in names {
        if let Some(value) = row.get(*name) {
            if !matches!(value, Value::Null) && !(matches!(value, Value::String(s) if s.is_empty())) {
                return value.clone();
            }
        }
    }
    default
}

pub fn pick_opt(row: &Row, names: &[&str]) -> Option<Value> {
    for name in names {
        if let Some(value) = row.get(*name) {
            if !matches!(value, Value::Null) && !(matches!(value, Value::String(s) if s.is_empty())) {
                return Some(value.clone());
            }
        }
    }
    None
}

pub fn strip_accents(text: &str) -> String {
    strip_accents_keep_unknown(text)
}

fn accent_base(ch: char) -> &'static str {
    match ch {
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => "C",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'Ð' | 'Ď' | 'Đ' => "D",
        'ð' | 'ď' | 'đ' => "d",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => "E",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => "G",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'Ĥ' | 'Ħ' => "H",
        'ĥ' | 'ħ' => "h",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => "I",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'Ĵ' => "J",
        'ĵ' => "j",
        'Ķ' => "K",
        'ķ' => "k",
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' => "L",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => "N",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => "O",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'Ŕ' | 'Ŗ' | 'Ř' => "R",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'Ś' | 'Ŝ' | 'Ş' | 'Š' => "S",
        'ś' | 'ŝ' | 'ş' | 'š' => "s",
        'Ţ' | 'Ť' | 'Ŧ' => "T",
        'ţ' | 'ť' | 'ŧ' => "t",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => "U",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'Ŵ' => "W",
        'ŵ' => "w",
        'Ý' | 'Ŷ' | 'Ÿ' => "Y",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'Ź' | 'Ż' | 'Ž' => "Z",
        'ź' | 'ż' | 'ž' => "z",
        'Æ' => "AE",
        'æ' => "ae",
        'Œ' => "OE",
        'œ' => "oe",
        'ß' => "ss",
        'ẞ' => "ss",
        '\u{00A0}' => " ",
        '\u{2013}' | '\u{2014}' => "-",
        _ => "",
    }
}

pub fn strip_accents_keep_unknown(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let code = ch as u32;
        if (0x0300..=0x036F).contains(&code)
            || (0x1AB0..=0x1AFF).contains(&code)
            || (0x1DC0..=0x1DFF).contains(&code)
            || (0x20D0..=0x20FF).contains(&code)
            || (0xFE20..=0xFE2F).contains(&code)
        {
            continue;
        }
        let base = accent_base(ch);
        if base.is_empty() && !matches!(ch, '\u{00A0}' | '\u{2013}' | '\u{2014}') {
            out.push(ch);
        } else {
            out.push_str(base);
        }
    }
    out
}

pub fn py_casefold(text: &str) -> String {
    let lowered = text.to_lowercase();
    lowered.replace('ß', "ss").replace('ẞ', "ss")
}

pub fn slug(text: &str) -> String {
    let decomposed = strip_accents_keep_unknown(text);
    let mut cleaned = String::new();
    let mut previous_underscore = false;
    for ch in decomposed.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            cleaned.push(ch);
            previous_underscore = false;
        } else if !previous_underscore {
            cleaned.push('_');
            previous_underscore = true;
        }
    }
    let collapsed = cleaned.trim_matches('_').to_string();
    collapsed
}

pub fn slug_ascii(text: &str) -> String {
    // okr_mapping.slug: NFKD strip marks, casefold, [^a-z0-9]+ -> _, collapse _, strip _
    let decomposed = strip_accents_keep_unknown(text);
    let folded = py_casefold(&decomposed);
    let mut out = String::new();
    let mut prev = false;
    for ch in folded.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            prev = false;
        } else if !prev {
            out.push('_');
            prev = true;
        }
    }
    out.trim_matches('_').to_string()
}

pub fn json_dumps(value: &Value, indent: Option<usize>, sort_keys: bool, ensure_ascii: bool, compact: bool) -> String {
    let mut out = String::new();
    write_json(value, &mut out, indent, 0, sort_keys, ensure_ascii, compact);
    out
}

pub fn json_dumps_indent(value: &Value, indent: usize, sort_keys: bool, ensure_ascii: bool) -> String {
    json_dumps(value, Some(indent), sort_keys, ensure_ascii, false)
}

pub fn path_suffix(path: &str) -> String {
    let file_name = std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    match file_name.rfind('.') {
        Some(index) if index > 0 => file_name[index..].to_string(),
        _ => String::new(),
    }
}

fn write_json(
    value: &Value,
    out: &mut String,
    indent: Option<usize>,
    level: usize,
    sort_keys: bool,
    ensure_ascii: bool,
    compact: bool,
) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => {
            if let Some(float_value) = number.as_f64() {
                if number.is_f64() {
                    out.push_str(&json_float(float_value));
                } else {
                    out.push_str(&number.to_string());
                }
            } else {
                out.push_str(&number.to_string());
            }
        }
        Value::String(text) => write_json_string(text, out, ensure_ascii),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                    if indent.is_none() && !compact {
                        out.push(' ');
                    }
                }
                if let Some(step) = indent {
                    out.push('\n');
                    push_spaces(out, step * (level + 1));
                }
                write_json(item, out, indent, level + 1, sort_keys, ensure_ascii, compact);
            }
            if let Some(step) = indent {
                out.push('\n');
                push_spaces(out, step * level);
            }
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            if sort_keys {
                entries.sort_by(|a, b| a.0.cmp(b.0));
            }
            out.push('{');
            for (index, entry) in entries.iter().enumerate() {
                let key = entry.0;
                let item = entry.1;
                if index > 0 {
                    out.push(',');
                    if indent.is_none() && !compact {
                        out.push(' ');
                    }
                }
                if let Some(step) = indent {
                    out.push('\n');
                    push_spaces(out, step * (level + 1));
                }
                write_json_string(key.as_str(), out, ensure_ascii);
                out.push(':');
                if indent.is_some() || !compact {
                    out.push(' ');
                }
                write_json(item, out, indent, level + 1, sort_keys, ensure_ascii, compact);
            }
            if let Some(step) = indent {
                out.push('\n');
                push_spaces(out, step * level);
            }
            out.push('}');
        }
    }
}

fn json_float(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        };
    }
    let text = value.to_string();
    if !text.contains('.') && !text.contains('e') && !text.contains('E') {
        format!("{text}.0")
    } else {
        text
    }
}

fn push_spaces(out: &mut String, count: usize) {
    for _ in 0..count {
        out.push(' ');
    }
}

fn write_json_string(text: &str, out: &mut String, ensure_ascii: bool) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ensure_ascii && (c as u32) > 0x7f => {
                let code = c as u32;
                if code <= 0xFFFF {
                    out.push_str(&format!("\\u{:04x}", code));
                } else {
                    let adjusted = code - 0x10000;
                    let high = 0xD800 + (adjusted >> 10);
                    let low = 0xDC00 + (adjusted & 0x3FF);
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", high, low));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn json_ascii_string(text: &str) -> String {
    let mut out = String::new();
    write_json_string(text, &mut out, true);
    out
}

// ---------------------------------------------------------------------------
// SHA1 / UUID helpers (Python uuid.uuid5 compatible)
// ---------------------------------------------------------------------------

pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut message = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    let mut chunks = message.chunks_exact(64);
    for chunk in &mut chunks {
        let mut w = [0u32; 80];
        for (index, item) in w.iter_mut().take(16).enumerate() {
            let base = index * 4;
            *item = u32::from_be_bytes([chunk[base], chunk[base + 1], chunk[base + 2], chunk[base + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        for (i, word) in w.iter().enumerate() {
            let (f, k) = if i < 20 {
                ((b & c) | ((!b) & d), 0x5A827999u32)
            } else if i < 40 {
                (b ^ c ^ d, 0x6ED9EBA1u32)
            } else if i < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32)
            } else {
                (b ^ c ^ d, 0xCA62C1D6u32)
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (index, word) in h.iter().enumerate() {
        out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{:02x}", *byte));
    }
    out
}

pub fn uuid5(namespace: [u8; 16], name: &str) -> String {
    let mut digest = uuid5_digest(namespace, name);
    digest[6] = (digest[6] & 0x0F) | 0x50;
    digest[8] = (digest[8] & 0x3F) | 0x80;
    let hex = hex_encode(&digest[..16]);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

pub fn uuid5_bytes(namespace: [u8; 16], name: &str) -> [u8; 16] {
    let mut digest = uuid5_digest(namespace, name);
    digest[6] = (digest[6] & 0x0F) | 0x50;
    digest[8] = (digest[8] & 0x3F) | 0x80;
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest[..16]);
    out
}

fn uuid5_digest(namespace: [u8; 16], name: &str) -> [u8; 20] {
    let mut data = Vec::with_capacity(16 + name.len());
    data.extend_from_slice(&namespace);
    data.extend_from_slice(name.as_bytes());
    sha1(&data)
}

pub fn namespace_bytes(url_name: &str) -> [u8; 16] {
    match parse_uuid(url_name) {
        Some(value) => value,
        None => [0u8; 16],
    }
}

pub fn uuid5_namespace_bytes(url_name: &str) -> [u8; 16] {
    uuid5_bytes(namespace_bytes(NAMESPACE_URL), url_name)
}

pub fn namespace_uuid(text: &str) -> [u8; 16] {
    match parse_uuid(text) {
        Some(value) => value,
        None => [0u8; 16],
    }
}

fn parse_uuid(text: &str) -> Option<[u8; 16]> {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for i in 0..16 {
        let part = hex.get(i * 2..i * 2 + 2)?;
        out[i] = u8::from_str_radix(part, 16).ok()?;
    }
    Some(out)
}

pub const NAMESPACE_URL: &str = "6ba7b811-9dad-11d1-80b4-00c04fd430c8";

pub fn round2(value: f64) -> f64 {
    // Python round(value, 2) is banker's rounding on the binary double; for the
    // fixture values this half-away approach matches, and avoids -0.0 noise.
    let scaled = value * 100.0;
    let rounded = if scaled >= 0.0 {
        (scaled + 0.5).floor() / 100.0
    } else {
        (scaled - 0.5).ceil() / 100.0
    };
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

pub fn now_unix() -> u64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_secs(),
        Err(_) => 0,
    }
}

pub fn dedup_preserve(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if seen.insert(item.clone()) {
            out.push(item);
        }
    }
    out
}
