//! Python-compatible JSON serialization and repr helpers.

use crate::json::J;

pub fn compact_value(value: &J, ensure_ascii: bool) -> String {
    let mut out = String::new();
    write_compact(value, ensure_ascii, &mut out);
    out
}

pub fn pretty_value(value: &J, ensure_ascii: bool) -> String {
    let mut out = String::new();
    write_pretty(value, ensure_ascii, 0, &mut out);
    out
}

fn escape_string(value: &str, ensure_ascii: bool, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch if ensure_ascii && (ch as u32) >= 0x7f && (ch as u32) <= 0xFFFF => {
                out.push_str(&format!("\\u{:04x}", ch as u32));
            }
            ch if ensure_ascii && (ch as u32) > 0xFFFF => {
                let code = ch as u32 - 0x10000;
                let high = 0xD800 + (code >> 10);
                let low = 0xDC00 + (code & 0x3FF);
                out.push_str(&format!("\\u{high:04x}\\u{low:04x}"));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
}

fn write_compact(value: &J, ensure_ascii: bool, out: &mut String) {
    match value {
        J::Null => out.push_str("null"),
        J::Bool(true) => out.push_str("true"),
        J::Bool(false) => out.push_str("false"),
        J::Num(raw) => out.push_str(raw),
        J::Str(text) => escape_string(text, ensure_ascii, out),
        J::Arr(values) => {
            out.push('[');
            for (index, item) in values.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_compact(item, ensure_ascii, out);
            }
            out.push(']');
        }
        J::Obj(entries) => {
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                escape_string(key, ensure_ascii, out);
                out.push_str(": ");
                write_compact(item, ensure_ascii, out);
            }
            out.push('}');
        }
    }
}

fn push_indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_pretty(value: &J, ensure_ascii: bool, level: usize, out: &mut String) {
    match value {
        J::Null | J::Bool(_) | J::Num(_) | J::Str(_) => write_compact(value, ensure_ascii, out),
        J::Arr(values) if values.is_empty() => out.push_str("[]"),
        J::Arr(values) => {
            out.push_str("[\n");
            for (index, item) in values.iter().enumerate() {
                push_indent(out, level + 1);
                write_pretty(item, ensure_ascii, level + 1, out);
                if index + 1 < values.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, level);
            out.push(']');
        }
        J::Obj(entries) if entries.is_empty() => out.push_str("{}"),
        J::Obj(entries) => {
            out.push_str("{\n");
            for (index, (key, item)) in entries.iter().enumerate() {
                push_indent(out, level + 1);
                escape_string(key, ensure_ascii, out);
                out.push_str(": ");
                write_pretty(item, ensure_ascii, level + 1, out);
                if index + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, level);
            out.push('}');
        }
    }
}

pub fn py_repr_str(value: &str) -> String {
    let use_double = value.contains('\'') && !value.contains('"');
    let quote = if use_double { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' if quote == '\'' => out.push_str("\\'"),
            '"' if quote == '"' => out.push_str("\\\""),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            ch if (ch as u32) < 0x20 || (ch as u32) == 0x7f => {
                out.push_str(&format!("\\x{:02x}", ch as u32));
            }
            ch if ch.is_control() => {
                let code = ch as u32;
                if code <= 0xFFFF {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    out.push_str(&format!("\\U{code:08x}"));
                }
            }
            ch => out.push(ch),
        }
    }
    out.push(quote);
    out
}

pub fn py_repr_j(value: &J) -> String {
    match value {
        J::Null => "None".to_owned(),
        J::Bool(true) => "True".to_owned(),
        J::Bool(false) => "False".to_owned(),
        J::Num(raw) => raw.clone(),
        J::Str(text) => py_repr_str(text),
        J::Arr(values) => {
            let parts: Vec<String> = values.iter().map(py_repr_j).collect();
            format!("[{}]", parts.join(", "))
        }
        J::Obj(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(key, item)| format!("{}: {}", py_repr_str(key), py_repr_j(item)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

pub fn py_repr_list(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|item| py_repr_str(item)).collect();
    format!("[{}]", parts.join(", "))
}
