//! Bounded text codec for the shared typed pivot-cache planner (#4838).
//!
//! Native tests, the WASM worker and the browser JS mirror exchange the same
//! `gb-pivot-cache-v1` / `gb-pivot-cache-response-v1` lines so item types,
//! dictionary order, record indexes and bad-index refusals can be compared
//! byte-for-byte. A plan is cache metadata only: it never writes cells and
//! never reports a saved edit.

use std::fmt::Write as _;

use crate::types::pivot_cache::{
    plan_pivot_items, PivotCacheError, PivotCacheFieldPlan, PivotCachePlan, PivotCacheRecord,
    PivotCacheValue,
};

pub const PIVOT_PROTOCOL_HEADER: &str = "gb-pivot-cache-v1";
pub const PIVOT_RESPONSE_HEADER: &str = "gb-pivot-cache-response-v1";
pub const MAX_PIVOT_COLUMNS: usize = 16_384;
pub const MAX_PIVOT_ROWS: usize = 100_000;

/// Stable machine token for a pivot-cache planner/validation failure (#4838).
pub fn error_code(error: &PivotCacheError) -> &'static str {
    match error {
        PivotCacheError::WidthMismatch { .. } => "width-mismatch",
        PivotCacheError::FieldCountMismatch { .. } => "field-count-mismatch",
        PivotCacheError::RecordWidthMismatch { .. } => "record-width-mismatch",
        PivotCacheError::UnresolvedItemIndex { .. } => "unresolved-item-index",
        PivotCacheError::TooManyItems { .. } => "too-many-items",
        PivotCacheError::BlankSharedItem { .. } => "blank-shared-item",
        PivotCacheError::NonFiniteNumber { .. } => "non-finite-number",
        PivotCacheError::NonFiniteInput { .. } => "non-finite-input",
        PivotCacheError::DuplicateSharedItem { .. } => "duplicate-shared-item",
    }
}

pub fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn unescape_field(value: &str) -> Result<String, String> {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    Ok(out)
}

fn parse_u32(text: &str) -> Result<u32, String> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("malformed-encoding".to_string());
    }
    text.parse::<u32>()
        .map_err(|_| "malformed-encoding".to_string())
}

pub(crate) fn parse_columns(text: &str) -> Result<usize, String> {
    let columns = parse_u32(text)? as usize;
    if columns == 0 || columns > MAX_PIVOT_COLUMNS {
        return Err("malformed-encoding".to_string());
    }
    Ok(columns)
}

fn flag(value: bool) -> &'static str {
    if value {
        "1"
    } else {
        "0"
    }
}

fn parse_flag(text: &str) -> Result<bool, String> {
    match text {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err("malformed-encoding".to_string()),
    }
}

pub fn encode_value_token(value: &PivotCacheValue) -> String {
    match value {
        PivotCacheValue::Blank => "blank".to_string(),
        PivotCacheValue::Text(text) => format!("text:{}", escape_field(text)),
        PivotCacheValue::Number(number) => format!("number:{:016x}", number.to_bits()),
        PivotCacheValue::Bool(true) => "bool:1".to_string(),
        PivotCacheValue::Bool(false) => "bool:0".to_string(),
        PivotCacheValue::Error(error) => format!("error:{}", escape_field(error)),
    }
}

pub fn decode_value_token(token: &str) -> Result<PivotCacheValue, String> {
    if token == "blank" {
        return Ok(PivotCacheValue::Blank);
    }
    if token == "bool:1" {
        return Ok(PivotCacheValue::Bool(true));
    }
    if token == "bool:0" {
        return Ok(PivotCacheValue::Bool(false));
    }
    if let Some(rest) = token.strip_prefix("text:") {
        return Ok(PivotCacheValue::Text(unescape_field(rest)?));
    }
    if let Some(rest) = token.strip_prefix("error:") {
        return Ok(PivotCacheValue::Error(unescape_field(rest)?));
    }
    if let Some(rest) = token.strip_prefix("legacy:") {
        let text = unescape_field(rest)?;
        return Ok(PivotCacheValue::from_cell(None, Some(&text)));
    }
    if let Some(rest) = token.strip_prefix("number:") {
        if rest.len() != 16 || !rest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("malformed-encoding".to_string());
        }
        let bits = u64::from_str_radix(rest, 16)
            .map_err(|_| "malformed-encoding".to_string())?;
        return Ok(PivotCacheValue::Number(f64::from_bits(bits)));
    }
    Err("malformed-encoding".to_string())
}

/// Encodes one `OP plan` request for `plan_pivot_items`.
pub fn encode_plan_request(columns: usize, rows: &[Vec<PivotCacheValue>]) -> String {
    let mut out = String::new();
    out.push_str(PIVOT_PROTOCOL_HEADER);
    out.push_str("\nOP\tplan\nCOLS\t");
    out.push_str(&columns.to_string());
    out.push('\n');
    for row in rows {
        out.push_str("ROW\t");
        for (index, value) in row.iter().enumerate() {
            if index > 0 {
                out.push('\t');
            }
            out.push_str(&encode_value_token(value));
        }
        out.push('\n');
    }
    out
}

/// Encodes one `OP validate` request for an already-built plan. This is how
/// tests and the worker inject an out-of-range record index.
pub fn encode_validate_request(plan: &PivotCachePlan) -> String {
    let mut out = String::new();
    out.push_str(PIVOT_PROTOCOL_HEADER);
    out.push_str("\nOP\tvalidate\nCOLS\t");
    out.push_str(&plan.columns.to_string());
    out.push('\n');
    for (index, field) in plan.fields.iter().enumerate() {
        let _ = writeln!(
            out,
            "FIELD\t{index}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            flag(field.contains_string),
            flag(field.contains_number),
            flag(field.contains_integer),
            flag(field.contains_boolean),
            flag(field.contains_error),
            flag(field.contains_blank),
            flag(field.contains_mixed_types),
        );
    }
    for (index, field) in plan.fields.iter().enumerate() {
        for (position, value) in field.shared_items.iter().enumerate() {
            let _ = writeln!(out, "ITEM\t{index}\t{position}\t{}", encode_value_token(value));
        }
    }
    for record in &plan.records {
        out.push_str("RECORD");
        for cell in &record.cells {
            out.push('\t');
            match cell {
                Some(index) => {
                    let _ = write!(out, "{index}");
                }
                None => out.push('-'),
            }
        }
        out.push('\n');
    }
    out
}

pub(crate) fn decode_plan_body<'a>(
    lines: impl Iterator<Item = &'a str>,
    columns: usize,
) -> Result<PivotCachePlan, String> {
    let mut fields = vec![PivotCacheFieldPlan::default(); columns];
    let mut seen_fields = vec![false; columns];
    let mut records = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split('\t').collect();
        match tokens.first().copied() {
            Some("FIELD") => {
                if tokens.len() != 9 {
                    return Err("malformed-encoding".to_string());
                }
                let column = parse_u32(tokens[1])? as usize;
                let field = fields
                    .get_mut(column)
                    .ok_or_else(|| "malformed-encoding".to_string())?;
                if seen_fields[column] {
                    return Err("malformed-encoding".to_string());
                }
                seen_fields[column] = true;
                field.contains_string = parse_flag(tokens[2])?;
                field.contains_number = parse_flag(tokens[3])?;
                field.contains_integer = parse_flag(tokens[4])?;
                field.contains_boolean = parse_flag(tokens[5])?;
                field.contains_error = parse_flag(tokens[6])?;
                field.contains_blank = parse_flag(tokens[7])?;
                field.contains_mixed_types = parse_flag(tokens[8])?;
            }
            Some("ITEM") => {
                if tokens.len() != 4 {
                    return Err("malformed-encoding".to_string());
                }
                let column = parse_u32(tokens[1])? as usize;
                let position = parse_u32(tokens[2])? as usize;
                let field = fields
                    .get_mut(column)
                    .ok_or_else(|| "malformed-encoding".to_string())?;
                if position != field.shared_items.len() {
                    return Err("malformed-encoding".to_string());
                }
                field
                    .shared_items
                    .push(decode_value_token(tokens[3])?);
            }
            Some("RECORD") => {
                if tokens.len() != columns + 1 {
                    return Err("malformed-encoding".to_string());
                }
                let mut cells = Vec::with_capacity(columns);
                for token in tokens.iter().skip(1) {
                    if *token == "-" {
                        cells.push(None);
                    } else {
                        cells.push(Some(parse_u32(token)?));
                    }
                }
                records.push(PivotCacheRecord { cells });
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    Ok(PivotCachePlan {
        columns,
        fields,
        records,
    })
}

fn decode_plan_request(input: &str) -> Result<(usize, Vec<Vec<PivotCacheValue>>), String> {
    let mut lines = input.lines();
    if lines.next() != Some(PIVOT_PROTOCOL_HEADER) || lines.next() != Some("OP\tplan") {
        return Err("malformed-encoding".to_string());
    }
    let mut columns: Option<usize> = None;
    let mut rows = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split('\t').collect();
        match tokens.first().copied() {
            Some("COLS") => {
                if tokens.len() != 2 || columns.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                columns = Some(parse_columns(tokens[1])?);
            }
            Some("ROW") => {
                let columns = columns.ok_or_else(|| "malformed-encoding".to_string())?;
                if tokens.len() != columns + 1 || rows.len() >= MAX_PIVOT_ROWS {
                    return Err("malformed-encoding".to_string());
                }
                let mut row = Vec::with_capacity(columns);
                for token in tokens.iter().skip(1) {
                    row.push(decode_value_token(token)?);
                }
                rows.push(row);
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    let columns = columns.ok_or_else(|| "malformed-encoding".to_string())?;
    Ok((columns, rows))
}

fn decode_validate_request(input: &str) -> Result<PivotCachePlan, String> {
    let mut lines = input.lines();
    if lines.next() != Some(PIVOT_PROTOCOL_HEADER) || lines.next() != Some("OP\tvalidate") {
        return Err("malformed-encoding".to_string());
    }
    let mut columns: Option<usize> = None;
    let mut body: Vec<&str> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split('\t').collect();
        if tokens.first().copied() == Some("COLS") {
            if tokens.len() != 2 || columns.is_some() {
                return Err("malformed-encoding".to_string());
            }
            columns = Some(parse_columns(tokens[1])?);
        } else {
            body.push(line);
        }
    }
    let columns = columns.ok_or_else(|| "malformed-encoding".to_string())?;
    decode_plan_body(body.into_iter(), columns)
}

fn encode_refusal(out: &mut String, code: &str, detail: &str) {
    out.push_str(PIVOT_RESPONSE_HEADER);
    out.push_str("\nSTATUS\trefused\t");
    out.push_str(code);
    out.push('\t');
    out.push_str(&escape_field(detail));
    out.push('\n');
}

fn encode_error(out: &mut String, error: &PivotCacheError) {
    encode_refusal(out, error_code(error), &error.to_string());
}

/// Encodes a successful plan response (`STATUS ok`, per-field metadata/item
/// dictionaries and one indexed record per non-blank row).
pub fn encode_plan_response(plan: &PivotCachePlan) -> String {
    let mut out = String::new();
    out.push_str(PIVOT_RESPONSE_HEADER);
    out.push_str("\nSTATUS\tok\nCOLS\t");
    out.push_str(&plan.columns.to_string());
    out.push('\n');
    for (index, field) in plan.fields.iter().enumerate() {
        let _ = writeln!(
            out,
            "FIELD\t{index}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            flag(field.contains_string),
            flag(field.contains_number),
            flag(field.contains_integer),
            flag(field.contains_boolean),
            flag(field.contains_error),
            flag(field.contains_blank),
            flag(field.contains_mixed_types),
        );
    }
    for (index, field) in plan.fields.iter().enumerate() {
        for (position, value) in field.shared_items.iter().enumerate() {
            let _ = writeln!(
                out,
                "ITEM\t{index}\t{position}\t{}",
                encode_value_token(value)
            );
        }
    }
    for record in &plan.records {
        out.push_str("RECORD");
        for cell in &record.cells {
            out.push('\t');
            match cell {
                Some(index) => {
                    let _ = write!(out, "{index}");
                }
                None => out.push('-'),
            }
        }
        out.push('\n');
    }
    out
}

/// Dispatches one bounded `gb-pivot-cache-v1` request. Malformed protocol or
/// encoding returns `Err`; a planner/validation failure is a valid refused
/// response carrying a stable code.
pub fn process_pivot_text(input: &str) -> Result<String, String> {
    let first = input.lines().next().unwrap_or("");
    if first != PIVOT_PROTOCOL_HEADER {
        return Err("malformed-encoding".to_string());
    }
    match input.lines().nth(1) {
        Some("OP\tplan") => {
            let (columns, rows) = decode_plan_request(input)?;
            let out = match plan_pivot_items(columns, &rows) {
                Ok(plan) => encode_plan_response(&plan),
                Err(error) => {
                    let mut refused = String::new();
                    encode_error(&mut refused, &error);
                    refused
                }
            };
            Ok(out)
        }
        Some("OP\tvalidate") => {
            let plan = decode_validate_request(input)?;
            let out = match plan.validate() {
                Ok(()) => format!("{PIVOT_RESPONSE_HEADER}\nSTATUS\tok\n"),
                Err(error) => {
                    let mut refused = String::new();
                    encode_error(&mut refused, &error);
                    refused
                }
            };
            Ok(out)
        }
        _ => Err("malformed-encoding".to_string()),
    }
}

#[cfg(test)]
#[path = "pivot_cache_codec_tests.rs"]
mod tests;
