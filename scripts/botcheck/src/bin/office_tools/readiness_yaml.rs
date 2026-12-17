//! Strict YAML subset parser matching scripts/slo_common.py parse_simple_yaml.

use serde_json::{Map, Number, Value};

fn strip_comment(line: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut previous = '\0';
    for (index, ch) in line.chars().enumerate() {
        if ch == '"' {
            quoted = !quoted;
        }
        if ch == '#' && !quoted && (index == 0 || previous == ' ' || previous == '\t') {
            break;
        }
        out.push(ch);
        previous = ch;
    }
    out.trim_end().to_string()
}

fn scalar(token: &str) -> Value {
    let token = token.trim();
    let chars: Vec<char> = token.chars().collect();
    if chars.len() >= 2 && chars[0] == chars[chars.len() - 1] && (chars[0] == '"' || chars[0] == '\'') {
        let inner: String = chars[1..chars.len() - 1].iter().collect();
        return Value::String(inner);
    }
    let lowered = token.to_ascii_lowercase();
    if lowered == "true" || lowered == "false" {
        return Value::Bool(lowered == "true");
    }
    if lowered == "null" || lowered == "~" || token.is_empty() {
        return Value::Null;
    }
    if token.starts_with('[') && token.ends_with(']') && token.len() >= 2 {
        let inner = token[1..token.len() - 1].trim();
        if inner.is_empty() {
            return Value::Array(Vec::new());
        }
        return Value::Array(inner.split(',').map(scalar).collect());
    }
    if let Ok(value) = token.parse::<i64>() {
        return Value::Number(Number::from(value));
    }
    if let Ok(value) = token.parse::<f64>() {
        if let Some(number) = Number::from_f64(value) {
            return Value::Number(number);
        }
    }
    Value::String(token.to_string())
}

fn parse_block(
    lines: &[(usize, String)],
    index: &mut usize,
    indent: usize,
) -> Result<Value, String> {
    if *index >= lines.len() {
        return Ok(Value::Object(Map::new()));
    }
    if lines[*index].1.starts_with("- ") {
        let mut items: Vec<Value> = Vec::new();
        while *index < lines.len()
            && lines[*index].0 == indent
            && lines[*index].1.starts_with("- ")
        {
            let content = lines[*index].1[2..].trim().to_string();
            *index += 1;
            let quoted = content.starts_with('"') || content.starts_with('\'');
            let colon = if quoted {
                None
            } else {
                let mut inside = false;
                let mut found = None;
                for (position, ch) in content.char_indices() {
                    if ch == '"' || ch == '\'' {
                        inside = !inside;
                    } else if ch == ':' && !inside {
                        found = Some(position);
                        break;
                    }
                }
                found
            };
            let Some(colon) = colon else {
                items.push(scalar(&content));
                continue;
            };
            let key = content[..colon].trim().to_string();
            let value = &content[colon + 1..];
            let mut item = Map::new();
            if !value.trim().is_empty() {
                item.insert(key, scalar(value));
            } else if *index < lines.len() && lines[*index].0 > indent {
                let nested_indent = lines[*index].0;
                let nested = parse_block(lines, index, nested_indent)?;
                item.insert(key, nested);
            } else {
                item.insert(key, Value::Null);
            }
            while *index < lines.len() && lines[*index].0 > indent {
                let nested_indent = lines[*index].0;
                let nested = parse_block(lines, index, nested_indent)?;
                match nested {
                    Value::Object(nested_map) => {
                        for (nested_key, nested_value) in nested_map {
                            item.insert(nested_key, nested_value);
                        }
                    }
                    _ => break,
                }
            }
            items.push(Value::Object(item));
        }
        return Ok(Value::Array(items));
    }
    let mut mapping = Map::new();
    while *index < lines.len()
        && lines[*index].0 == indent
        && !lines[*index].1.starts_with("- ")
    {
        let content = &lines[*index].1;
        let colon = match content.find(':') {
            Some(colon) => colon,
            None => return Err(format!("expected 'key: value', got '{content}'")),
        };
        let key = content[..colon].trim().to_string();
        let value = &content[colon + 1..];
        *index += 1;
        if !value.trim().is_empty() {
            mapping.insert(key, scalar(value));
        } else if *index < lines.len() && lines[*index].0 > indent {
            let nested_indent = lines[*index].0;
            let nested = parse_block(lines, index, nested_indent)?;
            mapping.insert(key, nested);
        } else {
            mapping.insert(key, Value::Null);
        }
    }
    Ok(Value::Object(mapping))
}

pub fn parse_simple_yaml(text: &str) -> Result<Value, String> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let stripped = strip_comment(raw);
        if stripped.trim().is_empty() {
            continue;
        }
        let indent = stripped.chars().take_while(|ch| *ch == ' ').count();
        lines.push((indent, stripped.trim().to_string()));
    }
    let mut index = 0usize;
    let initial = if lines.is_empty() { 0 } else { lines[0].0 };
    let parsed = parse_block(&lines, &mut index, initial)?;
    if !parsed.is_object() {
        return Err("the SLO config must be a mapping at the top level".to_string());
    }
    Ok(parsed)
}
