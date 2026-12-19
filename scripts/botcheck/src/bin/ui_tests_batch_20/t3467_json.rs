//! Rust port of botui/ui/suite/canvas/modules/00_draw_codec.js (#3467).
//!
//! A small JSON value model with JavaScript-like number semantics is used so
//! the .draw v2 -> v3 compaction stays lossless for -0, NaN, the infinities,
//! high-precision floats, unknown element types, unknown keys and document
//! extras. `json_stringify` mirrors JSON.stringify (special numbers -> null,
//! negative zero -> 0) while the codec writes explicit `~-0`/`~nan` sentinels.


#[derive(Clone, Debug)]
pub enum Num {
    Fin(f64),
    NegZero,
    NaN,
    PosInf,
    NegInf,
}

#[derive(Clone, Debug)]
pub enum JVal {
    Null,
    Bool(bool),
    Num(Num),
    Str(String),
    Arr(Vec<JVal>),
    Obj(Vec<(String, JVal)>),
}

impl JVal {
    pub fn object(entries: Vec<(&str, JVal)>) -> JVal {
        JVal::Obj(entries.into_iter().map(|(key, value)| (key.to_string(), value)).collect())
    }

    pub fn get(&self, key: &str) -> Option<&JVal> {
        match self {
            JVal::Obj(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn set(&mut self, key: &str, value: JVal) {
        if let JVal::Obj(entries) = self {
            if let Some((_, slot)) = entries.iter_mut().find(|(name, _)| name == key) {
                *slot = value;
            } else {
                entries.push((key.to_string(), value));
            }
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            JVal::Str(value) => Some(value.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JVal::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&Vec<JVal>> {
        match self {
            JVal::Arr(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<&Vec<(String, JVal)>> {
        match self {
            JVal::Obj(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, JVal::Null)
    }
}

pub fn num(value: f64) -> JVal {
    if value.is_nan() {
        JVal::Num(Num::NaN)
    } else if value == f64::INFINITY {
        JVal::Num(Num::PosInf)
    } else if value == f64::NEG_INFINITY {
        JVal::Num(Num::NegInf)
    } else if value == 0.0 && value.is_sign_negative() {
        JVal::Num(Num::NegZero)
    } else {
        JVal::Num(Num::Fin(value))
    }
}

pub fn neg_zero() -> JVal {
    JVal::Num(Num::NegZero)
}

pub fn nan() -> JVal {
    JVal::Num(Num::NaN)
}

pub fn pos_inf() -> JVal {
    JVal::Num(Num::PosInf)
}

pub fn neg_inf() -> JVal {
    JVal::Num(Num::NegInf)
}

pub fn same_value(left: &JVal, right: &JVal) -> bool {
    match (left, right) {
        (JVal::Null, JVal::Null) => true,
        (JVal::Bool(a), JVal::Bool(b)) => a == b,
        (JVal::Str(a), JVal::Str(b)) => a == b,
        (JVal::Num(a), JVal::Num(b)) => match (a, b) {
            (Num::Fin(x), Num::Fin(y)) => x == y,
            (Num::NegZero, Num::NegZero) => true,
            (Num::NaN, Num::NaN) => true,
            (Num::PosInf, Num::PosInf) => true,
            (Num::NegInf, Num::NegInf) => true,
            _ => false,
        },
        (JVal::Arr(a), JVal::Arr(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| same_value(x, y))
        }
        (JVal::Obj(a), JVal::Obj(b)) => {
            if a.len() != b.len() {
                return false;
            }
            a.iter().all(|(key, value)| {
                b.iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, other)| same_value(value, other))
                    .unwrap_or(false)
            })
        }
        _ => false,
    }
}

fn format_number(value: f64) -> String {
    if value.is_nan() || value.is_infinite() {
        return "null".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    format!("{value:?}")
}

fn escape_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn json_stringify(value: &JVal) -> String {
    match value {
        JVal::Null => "null".to_string(),
        JVal::Bool(true) => "true".to_string(),
        JVal::Bool(false) => "false".to_string(),
        JVal::Num(Num::Fin(value)) => format_number(*value),
        JVal::Num(Num::NegZero) => "0".to_string(),
        JVal::Num(Num::NaN) | JVal::Num(Num::PosInf) | JVal::Num(Num::NegInf) => "null".to_string(),
        JVal::Str(value) => escape_string(value),
        JVal::Arr(items) => {
            let parts: Vec<String> = items.iter().map(json_stringify).collect();
            format!("[{}]", parts.join(","))
        }
        JVal::Obj(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("{}:{}", escape_string(key), json_stringify(value)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
    }
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.input.as_bytes().get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let value = self.peek()?;
        self.pos += 1;
        Some(value)
    }

    fn skip_ws(&mut self) {
        while let Some(byte) = self.peek() {
            if matches!(byte, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self) -> Result<JVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JVal::Str),
            Some(b't') => {
                self.expect_literal("true")?;
                Ok(JVal::Bool(true))
            }
            Some(b'f') => {
                self.expect_literal("false")?;
                Ok(JVal::Bool(false))
            }
            Some(b'n') => {
                self.expect_literal("null")?;
                Ok(JVal::Null)
            }
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            other => Err(format!("unexpected byte {:?} at {}", other, self.pos)),
        }
    }

    fn expect_literal(&mut self, literal: &str) -> Result<(), String> {
        if self.input[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(format!("expected {literal} at {}", self.pos))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.bump() != Some(b'"') {
            return Err("expected string".to_string());
        }
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err("unterminated string".to_string()),
                Some(b'"') => return Ok(out),
                Some(b'\\') => match self.bump() {
                    Some(b'"') => out.push('"'),
                    Some(b'\\') => out.push('\\'),
                    Some(b'/') => out.push('/'),
                    Some(b'b') => out.push('\u{08}'),
                    Some(b'f') => out.push('\u{0c}'),
                    Some(b'n') => out.push('\n'),
                    Some(b'r') => out.push('\r'),
                    Some(b't') => out.push('\t'),
                    Some(b'u') => {
                        let mut hex = String::new();
                        for _ in 0..4 {
                            match self.bump() {
                                Some(byte) => hex.push(byte as char),
                                None => return Err("bad unicode escape".to_string()),
                            }
                        }
                        let code = u32::from_str_radix(&hex, 16).map_err(|error| error.to_string())?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    _ => return Err("bad escape".to_string()),
                },
                Some(byte) if byte < 0x80 => out.push(byte as char),
                Some(_) => {
                    self.pos -= 1;
                    let ch = self.input[self.pos..]
                        .chars()
                        .next()
                        .ok_or_else(|| "bad utf8".to_string())?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    fn parse_number(&mut self) -> Result<JVal, String> {
        let start = self.pos;
        while let Some(byte) = self.peek() {
            if matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let token = &self.input[start..self.pos];
        if token == "-0" || token == "-0.0" {
            return Ok(JVal::Num(Num::NegZero));
        }
        let value: f64 = token.parse().map_err(|error| format!("bad number {token}: {error}"))?;
        if value == 0.0 && token.starts_with('-') {
            Ok(JVal::Num(Num::NegZero))
        } else {
            Ok(JVal::Num(Num::Fin(value)))
        }
    }

    fn parse_array(&mut self) -> Result<JVal, String> {
        self.bump();
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.bump();
            return Ok(JVal::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => return Ok(JVal::Arr(items)),
                _ => return Err("bad array separator".to_string()),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JVal, String> {
        self.bump();
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.bump();
            return Ok(JVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bump() != Some(b':') {
                return Err("expected colon".to_string());
            }
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => return Ok(JVal::Obj(entries)),
                _ => return Err("bad object separator".to_string()),
            }
        }
    }
}

pub fn parse_json(text: &str) -> Result<JVal, String> {
    let mut parser = Parser { input: text, pos: 0 };
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != text.len() {
        return Err("trailing input".to_string());
    }
    Ok(value)
}
