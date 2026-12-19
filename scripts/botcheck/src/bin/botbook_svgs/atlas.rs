//! Merge the 2026-12 screen-atlas label additions into labels.json.

use crate::atlas_data::{LOCALES, TABLE};
use crate::paths;
use std::fs;

enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.input[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn expect_char(&mut self, expected: char) -> Result<(), String> {
        match self.bump() {
            Some(ch) if ch == expected => Ok(()),
            _ => Err(format!("atlas: expected '{expected}'")),
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect_char('"')?;
        let mut out = String::new();
        loop {
            let ch = match self.bump() {
                Some(ch) => ch,
                None => return Err("atlas: unterminated string".to_owned()),
            };
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let escaped = match self.bump() {
                        Some(value) => value,
                        None => return Err("atlas: unterminated escape".to_owned()),
                    };
                    match escaped {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let code = self.read_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code)
                                && self.input[self.pos..].starts_with("\\u")
                            {
                                self.pos += 2;
                                let low = self.read_hex4()?;
                                if (0xDC00..=0xDFFF).contains(&low) {
                                    let combined =
                                        0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                    out.push(char::from_u32(combined).unwrap_or('\u{fffd}'));
                                } else {
                                    out.push('\u{fffd}');
                                }
                            } else {
                                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                            }
                        }
                        other => return Err(format!("atlas: bad escape \\{other}")),
                    }
                }
                other => out.push(other),
            }
        }
    }

    fn read_hex4(&mut self) -> Result<u32, String> {
        let mut value = 0u32;
        for _ in 0..4 {
            let ch = self
                .bump()
                .ok_or_else(|| "atlas: truncated unicode escape".to_owned())?;
            let digit = ch
                .to_digit(16)
                .ok_or_else(|| format!("atlas: bad unicode digit {ch}"))?;
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => Ok(Json::Str(self.parse_string()?)),
            Some('t') => self.literal("true", Json::Bool(true)),
            Some('f') => self.literal("false", Json::Bool(false)),
            Some('n') => self.literal("null", Json::Null),
            Some(ch) if ch == '-' || ch.is_ascii_digit() => self.parse_number(),
            _ => Err("atlas: invalid JSON value".to_owned()),
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.input[self.pos..].starts_with(word) {
            self.pos += word.len();
            Ok(value)
        } else {
            Err(format!("atlas: expected {word}"))
        }
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.' | 'e' | 'E') {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err("atlas: bad number".to_owned());
        }
        Ok(Json::Num(self.input[start..self.pos].to_owned()))
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.expect_char('[')?;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            let _ = self.bump();
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some(']') => break,
                _ => return Err("atlas: expected ',' or ']'".to_owned()),
            }
        }
        Ok(Json::Arr(items))
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.expect_char('{')?;
        let mut fields = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            let _ = self.bump();
            return Ok(Json::Obj(fields));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect_char(':')?;
            let value = self.parse_value()?;
            fields.push((key, value));
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some('}') => break,
                _ => return Err("atlas: expected ',' or '}'".to_owned()),
            }
        }
        Ok(Json::Obj(fields))
    }
}

fn quote_json(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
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
            other if (other as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", other as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn write_json(value: &Json, level: usize, out: &mut String) {
    let indent = "  ".repeat(level);
    let child_indent = "  ".repeat(level + 1);
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Json::Num(value) => out.push_str(value),
        Json::Str(value) => out.push_str(&quote_json(value)),
        Json::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                out.push_str(&child_indent);
                write_json(item, level + 1, out);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&indent);
            out.push(']');
        }
        Json::Obj(fields) => {
            if fields.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (index, (key, item)) in fields.iter().enumerate() {
                out.push_str(&child_indent);
                out.push_str(&quote_json(key));
                out.push_str(": ");
                write_json(item, level + 1, out);
                if index + 1 < fields.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&indent);
            out.push('}');
        }
    }
}

fn object_get_mut<'a>(
    fields: &'a mut [(String, Json)],
    key: &str,
) -> Option<&'a mut Json> {
    for item in fields {
        if item.0.as_str() == key {
            return Some(&mut item.1);
        }
    }
    None
}

pub fn run() -> Result<(), String> {
    let atlas = paths::root()
        .join("botbook")
        .join("src")
        .join("common")
        .join("screen-atlas")
        .join("labels.json");
    let text = fs::read_to_string(&atlas)
        .map_err(|error| format!("atlas: cannot read {}: {error}", atlas.display()))?;
    let mut parser = Parser::new(&text);
    let mut data = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != text.len() {
        return Err("atlas: trailing data in labels.json".to_owned());
    }
    let labels = match &mut data {
        Json::Obj(fields) => match object_get_mut(fields, "labels") {
            Some(Json::Obj(labels)) => labels,
            _ => return Err("atlas: labels.json has no labels object".to_owned()),
        },
        _ => return Err("atlas: labels.json root is not an object".to_owned()),
    };
    for locale in LOCALES {
        if object_get_mut(labels, locale).is_none() {
            labels.push((locale.to_owned(), Json::Obj(Vec::new())));
        }
    }
    let mut added = 0usize;
    for line in TABLE.lines() {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        let key = match parts.next() {
            Some(key) if !key.is_empty() => key,
            _ => continue,
        };
        let values: Vec<&str> = parts.collect();
        if values.len() != LOCALES.len() {
            return Err(format!(
                "atlas: {key} missing locales: {} values",
                values.len()
            ));
        }
        for (index, locale) in LOCALES.iter().enumerate() {
            let locale_object = match object_get_mut(labels, *locale) {
                Some(Json::Obj(fields)) => fields,
                _ => return Err(format!("atlas: locale {locale} is not an object")),
            };
            let mut updated = false;
            for item in locale_object.iter_mut() {
                if item.0.as_str() == key {
                    if let Json::Str(existing) = &mut item.1 {
                        *existing = values[index].to_owned();
                    } else {
                        item.1 = Json::Str(values[index].to_owned());
                    }
                    updated = true;
                    break;
                }
            }
            if !updated {
                locale_object.push((key.to_owned(), Json::Str(values[index].to_owned())));
            }
        }
        added += 1;
    }
    let locale_count = labels.len();
    let mut out = String::new();
    write_json(&data, 0, &mut out);
    out.push('\n');
    fs::write(&atlas, out)
        .map_err(|error| format!("atlas: cannot write {}: {error}", atlas.display()))?;
    println!("add_botbook_atlas_labels: merged {added} label keys ({locale_count} total)");
    Ok(())
}
