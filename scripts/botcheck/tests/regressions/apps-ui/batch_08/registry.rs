use std::collections::BTreeMap;


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandEntry {
    pub label_key: String,
    pub fallback: String,
    pub tooltip_key: String,
    pub tooltip: String,
    pub shortcut: String,
}

pub struct Registry {
    pub entries: BTreeMap<String, CommandEntry>,
    pub shared_names: Vec<String>,
}

#[derive(Clone, Debug)]
enum Field {
    Str(String),
    Array(Vec<String>),
}

fn matching_brace(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = open;
    while i < bytes.len() {
        let ch = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == b'"' {
            in_string = true;
        } else if ch == b'{' {
            depth += 1;
        } else if ch == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn matching_bracket(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = open;
    while i < bytes.len() {
        let ch = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == b'"' {
            in_string = true;
        } else if ch == b'[' {
            depth += 1;
        } else if ch == b']' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn scan_string(input: &str, start: usize) -> Result<(String, usize), String> {
    let bytes = input.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return Err("expected string".to_string());
    }
    let mut i = start + 1;
    let mut escaped = false;
    while i < bytes.len() {
        let ch = bytes[i];
        if escaped {
            escaped = false;
        } else if ch == b'\\' {
            escaped = true;
        } else if ch == b'"' {
            let token = input
                .get(start..=i)
                .ok_or_else(|| "string slice out of range".to_string())?;
            let parsed: String =
                serde_json::from_str(token).map_err(|error| format!("bad string {token}: {error}"))?;
            return Ok((parsed, i + 1));
        }
        i += 1;
    }
    Err("unterminated string".to_string())
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn parse_key(input: &str, i: &mut usize) -> Result<String, String> {
    let bytes = input.as_bytes();
    *i = skip_ws(bytes, *i);
    if bytes.get(*i) == Some(&b'"') {
        let (key, next) = scan_string(input, *i)?;
        *i = next;
        return Ok(key);
    }
    let start = *i;
    while *i < bytes.len() {
        let ch = bytes[*i];
        if ch == b':' || ch.is_ascii_whitespace() {
            break;
        }
        *i += 1;
    }
    if *i == start {
        return Err("missing object key".to_string());
    }
    Ok(input[start..*i].to_string())
}

fn parse_objects(inner: &str) -> Result<Vec<(String, String)>, String> {
    let bytes = inner.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        i = skip_ws(bytes, i);
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b',' {
            i += 1;
            continue;
        }
        let key = parse_key(inner, &mut i)?;
        i = skip_ws(bytes, i);
        if bytes.get(i) != Some(&b':') {
            return Err(format!("expected ':' after key {key}"));
        }
        i += 1;
        i = skip_ws(bytes, i);
        if bytes.get(i) != Some(&b'{') {
            return Err(format!("expected object value for {key}"));
        }
        let close = matching_brace(inner, i).ok_or_else(|| "unclosed object value".to_string())?;
        out.push((key, inner[i + 1..close].to_string()));
        i = close + 1;
    }
    Ok(out)
}

fn parse_array(raw: &str) -> Result<Vec<String>, String> {
    let inner = raw
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| format!("unsupported array {raw}"))?;
    let bytes = inner.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        i = skip_ws(bytes, i);
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b',' {
            i += 1;
            continue;
        }
        if bytes[i] != b'"' {
            return Err(format!("unsupported array item in {raw}"));
        }
        let (value, next) = scan_string(inner, i)?;
        out.push(value);
        i = next;
    }
    Ok(out)
}

fn parse_fields(inner: &str) -> Result<BTreeMap<String, Field>, String> {
    let bytes = inner.as_bytes();
    let mut out = BTreeMap::new();
    let mut i = 0usize;
    while i < bytes.len() {
        i = skip_ws(bytes, i);
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b',' {
            i += 1;
            continue;
        }
        let key = parse_key(inner, &mut i)?;
        i = skip_ws(bytes, i);
        if bytes.get(i) != Some(&b':') {
            return Err(format!("expected ':' after field {key}"));
        }
        i += 1;
        i = skip_ws(bytes, i);
        let field = match bytes.get(i) {
            Some(b'"') => {
                let (value, next) = scan_string(inner, i)?;
                i = next;
                Field::Str(value)
            }
            Some(b'[') => {
                let close = matching_bracket(inner, i)
                    .ok_or_else(|| format!("unclosed array for {key}"))?;
                let value = parse_array(&inner[i..=close])?;
                i = close + 1;
                Field::Array(value)
            }
            _ => return Err(format!("unsupported field value for {key}")),
        };
        out.insert(key, field);
    }
    Ok(out)
}

fn field_str(fields: &BTreeMap<String, Field>, key: &str) -> Result<String, String> {
    match fields.get(key) {
        Some(Field::Str(value)) => Ok(value.clone()),
        _ => Err(format!("missing string field {key}")),
    }
}

fn field_array(fields: &BTreeMap<String, Field>, key: &str) -> Result<Vec<String>, String> {
    match fields.get(key) {
        Some(Field::Array(value)) => Ok(value.clone()),
        _ => Err(format!("missing array field {key}")),
    }
}

fn block(source: &str, marker: &str) -> Result<String, String> {
    let start = source
        .find(marker)
        .ok_or_else(|| format!("missing registry block {marker}"))?;
    let brace = marker
        .find('{')
        .ok_or_else(|| format!("marker has no brace: {marker}"))?;
    let open = start + brace;
    let close = matching_brace(source, open).ok_or_else(|| "unclosed registry block".to_string())?;
    Ok(source[open + 1..close].to_string())
}

fn entry_from_fields(fields: &BTreeMap<String, Field>) -> Result<CommandEntry, String> {
    Ok(CommandEntry {
        label_key: field_str(fields, "labelKey")?,
        fallback: field_str(fields, "fallback")?,
        tooltip_key: field_str(fields, "tooltipKey")?,
        tooltip: field_str(fields, "tooltip")?,
        shortcut: field_str(fields, "shortcut")?,
    })
}

pub fn parse_registry(source: &str) -> Result<Registry, String> {
    let mut entries = BTreeMap::new();
    let shared = parse_objects(&block(source, "var SHARED = {")?)?;
    let mut shared_names = Vec::new();
    for (name, body) in shared {
        shared_names.push(name.clone());
        let fields = parse_fields(&body)?;
        let fallback = field_str(&fields, "fallback")?;
        let tooltip = field_str(&fields, "tooltip")?;
        let shortcut = field_str(&fields, "shortcut")?;
        let key = format!("command-{name}");
        for app in field_array(&fields, "apps")? {
            entries.insert(
                format!("{app}.{name}"),
                CommandEntry {
                    label_key: key.clone(),
                    fallback: fallback.clone(),
                    tooltip_key: key.clone(),
                    tooltip: tooltip.clone(),
                    shortcut: shortcut.clone(),
                },
            );
        }
    }
    for (name, body) in parse_objects(&block(source, "var DOCS_ONLY = {")?)? {
        let entry = entry_from_fields(&parse_fields(&body)?)?;
        entries.insert(format!("docs.{name}"), entry);
    }
    for (id, body) in parse_objects(&block(source, "var MAIL_ONLY = {")?)? {
        let entry = entry_from_fields(&parse_fields(&body)?)?;
        entries.insert(id, entry);
    }
    Ok(Registry {
        entries,
        shared_names,
    })
}
