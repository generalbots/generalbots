//! The program a model emits for one code execution (#3097, TS-11).
//!
//! A code execution is a *short program*: a loop over input items, the tool
//! calls to make on each item, and the summary the conversation reads at the
//! end. The model emits it as one JSON envelope in the `gbcode/1` language;
//! this module parses, bounds and validates it before anything reaches a
//! sandbox.
//!
//! ```text
//! {
//!   "language": "gbcode/1",
//!   "items": [{ "sku": "A1", "qty": 3 }, { "sku": "B2", "qty": 0 }],
//!   "item_var": "item",
//!   "calls": [
//!     { "tool": "curl", "args": { "url": "https://example.invalid/${item.sku}" } }
//!   ],
//!   "summary": "checked ${count} items"
//! }
//! ```
//!
//! `source` (or `code`) carries the program text the model wrote, when it did:
//! it is what the trace shows. When the model sends only the structured
//! envelope, [`render`] rebuilds a readable one-line-per-statement listing from
//! the parsed steps, so the trace always names the program that ran.
//!
//! `${item.field}` placeholders are resolved per iteration by
//! [`resolve_args`]; an unknown placeholder stays literal instead of failing
//! the whole program.

use serde_json::{json, Value};

/// The only program language this module executes.
pub const LANGUAGE: &str = "gbcode/1";

/// Most input items one program may iterate over.
pub const MAX_ITEMS: usize = 100;

/// Most tool calls one program may carry.
pub const MAX_CALLS: usize = 8;

/// Most arguments one tool call may carry.
pub const MAX_CALL_ARGS: usize = 16;

/// Longest program source the trace keeps.
pub const MAX_SOURCE_CHARS: usize = 4_000;

/// Longest summary template a program may declare.
pub const MAX_SUMMARY_CHARS: usize = 500;

/// Why a program was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramError {
    /// The envelope is not a JSON object.
    NotAnObject,
    /// The language is not `gbcode/1`.
    UnknownLanguage(String),
    /// No tool call at all.
    NoCalls,
    /// `calls` is not an array.
    CallsNotAnArray,
    /// `items` is not an array.
    ItemsNotAnArray,
    /// More items than the bound allows.
    TooManyItems(usize),
    /// More tool calls than the bound allows.
    TooManyCalls(usize),
    /// One entry of `calls` is not an object, or names no tool.
    InvalidCall(usize),
    /// A tool name is longer than the sandbox contract allows.
    ToolNameTooLong(usize),
    /// `args` of one call is not an object.
    ArgsNotAnObject(usize),
    /// One call carries more arguments than the bound allows.
    TooManyArgs(usize, usize),
}

impl ProgramError {
    /// The operator-facing refusal. It names the bound, never a payload.
    pub fn message(&self) -> String {
        match self {
            Self::NotAnObject => "a code program must be a JSON object".to_string(),
            Self::UnknownLanguage(language) => {
                format!("unsupported code program language '{language}'; expected {LANGUAGE}")
            }
            Self::NoCalls => "a code program must declare at least one tool call".to_string(),
            Self::CallsNotAnArray => "the calls of a code program must be an array".to_string(),
            Self::ItemsNotAnArray => "the items of a code program must be an array".to_string(),
            Self::TooManyItems(count) => {
                format!("a code program may iterate over at most {MAX_ITEMS} items, got {count}")
            }
            Self::TooManyCalls(count) => {
                format!("a code program may carry at most {MAX_CALLS} tool calls, got {count}")
            }
            Self::InvalidCall(index) => {
                format!("calls[{index}] must be an object naming one tool")
            }
            Self::ToolNameTooLong(index) => {
                format!("calls[{index}].tool is longer than the sandbox program limit")
            }
            Self::ArgsNotAnObject(index) => {
                format!("calls[{index}].args must be an object")
            }
            Self::TooManyArgs(index, count) => {
                format!("calls[{index}] carries {count} arguments, the bound is {MAX_CALL_ARGS}")
            }
        }
    }
}

/// One tool call the program makes on every item.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    /// The tool name. Inside the sandbox it is the program name, so the shared
    /// allowlist decides whether it may run at all.
    pub tool: String,
    /// Arguments, resolved against the current item before dispatch.
    pub args: Value,
    /// Wall-clock budget the call asked for, clamped by the runner to what the
    /// run's cap still allows.
    pub timeout_ms: Option<u64>,
}

/// A parsed, bounded `gbcode/1` program.
#[derive(Debug, Clone, PartialEq)]
pub struct CodeProgram {
    pub language: String,
    /// The program as the trace shows it: the model's own text when it sent
    /// one, the rendered listing otherwise.
    pub source: String,
    /// The input the loop iterates over.
    pub items: Vec<Value>,
    /// The loop variable name used in `${...}` placeholders.
    pub item_var: String,
    /// The tool calls made on every item, in order.
    pub calls: Vec<ToolCall>,
    /// Template of the final summary, with `${count}` and `${status}`.
    pub summary: String,
}

/// The loop variable name a program declares, defaulting to `item`.
fn item_var_of(payload: &Value) -> String {
    for key in ["item_var", "var", "loop_var"] {
        if let Some(name) = payload.get(key).and_then(Value::as_str) {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    "item".to_string()
}

/// The program source the trace keeps: the model's text, or the rendering.
fn source_of(payload: &Value, program: &CodeProgram) -> String {
    for key in ["source", "code", "program"] {
        if let Some(text) = payload.get(key).and_then(Value::as_str) {
            if !text.trim().is_empty() {
                return clip(text.trim());
            }
        }
    }
    render(program)
}

/// Clips a long stream to the bound the trace keeps.
fn clip(text: &str) -> String {
    if text.chars().count() <= MAX_SOURCE_CHARS {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(MAX_SOURCE_CHARS).collect();
    cut.push_str("...");
    cut
}

/// Parses one tool call of `calls`.
fn parse_call(index: usize, value: &Value) -> Result<ToolCall, ProgramError> {
    let Some(entry) = value.as_object() else {
        return Err(ProgramError::InvalidCall(index));
    };
    let tool = entry
        .get("tool")
        .or_else(|| entry.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if tool.is_empty() {
        return Err(ProgramError::InvalidCall(index));
    }
    if tool.chars().count() > crate::core::sandbox::command::MAX_PROGRAM_CHARS {
        return Err(ProgramError::ToolNameTooLong(index));
    }
    let args = match entry
        .get("args")
        .or_else(|| entry.get("arguments"))
        .cloned()
    {
        Some(Value::Object(map)) => Value::Object(map),
        Some(Value::Null) | None => json!({}),
        Some(_) => return Err(ProgramError::ArgsNotAnObject(index)),
    };
    let arg_count = args.as_object().map(|map| map.len()).unwrap_or(0);
    if arg_count > MAX_CALL_ARGS {
        return Err(ProgramError::TooManyArgs(index, arg_count));
    }
    let timeout_ms = entry
        .get("timeout_ms")
        .or_else(|| entry.get("timeout"))
        .and_then(Value::as_u64);
    Ok(ToolCall {
        tool,
        args,
        timeout_ms,
    })
}

/// Parses and bounds one `gbcode/1` envelope.
pub fn parse(payload: &Value) -> Result<CodeProgram, ProgramError> {
    let Some(map) = payload.as_object() else {
        return Err(ProgramError::NotAnObject);
    };
    let language = map
        .get("language")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(LANGUAGE)
        .to_string();
    if language != LANGUAGE {
        return Err(ProgramError::UnknownLanguage(language));
    }
    let items = match map.get("items").or_else(|| map.get("input")) {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::Null) | None => Vec::new(),
        Some(_) => return Err(ProgramError::ItemsNotAnArray),
    };
    if items.len() > MAX_ITEMS {
        return Err(ProgramError::TooManyItems(items.len()));
    }
    let Some(raw_calls) = map.get("calls").or_else(|| map.get("steps")) else {
        return Err(ProgramError::NoCalls);
    };
    let Some(entries) = raw_calls.as_array() else {
        return Err(ProgramError::CallsNotAnArray);
    };
    if entries.is_empty() {
        return Err(ProgramError::NoCalls);
    }
    if entries.len() > MAX_CALLS {
        return Err(ProgramError::TooManyCalls(entries.len()));
    }
    let mut calls = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        calls.push(parse_call(index, entry)?);
    }
    let summary = map
        .get("summary")
        .or_else(|| map.get("final"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("code execution finished")
        .chars()
        .take(MAX_SUMMARY_CHARS)
        .collect::<String>();
    let mut program = CodeProgram {
        language,
        source: String::new(),
        items,
        item_var: item_var_of(payload),
        calls,
        summary,
    };
    program.source = source_of(payload, &program);
    Ok(program)
}

/// Renders the readable listing the trace shows for a parsed program.
pub fn render(program: &CodeProgram) -> String {
    let mut lines = vec![
        program.language.clone(),
        format!("items: {}", program.items.len()),
        format!("for {} in items", program.item_var),
    ];
    for call in &program.calls {
        lines.push(format!("    call {}{}", call.tool, render_args(&call.args)));
    }
    lines.push("end".to_string());
    lines.push(format!("return \"{}\"", program.summary));
    lines.join("\n")
}

/// Renders one call's arguments as `key=value` pairs.
fn render_args(args: &Value) -> String {
    let Some(entries) = args.as_object() else {
        return String::new();
    };
    let rendered: Vec<String> = entries
        .iter()
        .map(|(key, value)| format!("{key}={}", render_value(value)))
        .collect();
    if rendered.is_empty() {
        String::new()
    } else {
        format!(" {}", rendered.join(" "))
    }
}

/// Renders one argument value: strings verbatim, everything else as JSON.
fn render_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The path of a template that is exactly one `${...}` placeholder.
fn single_placeholder(text: &str) -> Option<&str> {
    let inner = text.strip_prefix("${")?.strip_suffix('}')?;
    if inner.contains("${") {
        return None;
    }
    Some(inner)
}

/// One `${...}` placeholder found in a template, as `(start, end, path)`.
fn placeholder_span(text: &str, start: usize) -> Option<(usize, usize, String)> {
    let rest = text.get(start..)?;
    let open = rest.find("${")?;
    let from = start + open;
    let close = from + 2 + rest.get(open + 2..)?.find('}')?;
    let path = text
        .get(from + 2..close)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    Some((from, close + 1, path))
}

/// Looks one placeholder path up in the loop item: `item.sku` walks the path,
/// `item` yields the whole item.
fn lookup(item: &Value, var: &str, path: &str) -> Option<Value> {
    let mut current = item;
    let mut segments = path.split('.');
    let first = segments.next()?.trim();
    if first != var {
        return None;
    }
    for segment in segments {
        let key = segment.trim();
        if key.is_empty() {
            return None;
        }
        current = current.get(key)?;
    }
    Some(current.clone())
}

/// Resolves one template against the loop item.
///
/// A template that is exactly one placeholder keeps the looked-up type, so
/// `"${item}"` yields the item object and not its JSON text. A placeholder with
/// no value stays literal: an unknown field must not fail a whole program.
fn substitute(text: &str, item: &Value, var: &str) -> Value {
    if let Some(path) = single_placeholder(text.trim()) {
        if let Some(value) = lookup(item, var, path.trim()) {
            return value;
        }
    }
    let mut cursor = 0_usize;
    let mut out = String::new();
    while let Some((from, to, path)) = placeholder_span(text, cursor) {
        out.push_str(text.get(cursor..from).unwrap_or(""));
        match lookup(item, var, &path) {
            Some(Value::String(replaced)) => out.push_str(&replaced),
            Some(other) => out.push_str(&other.to_string()),
            None => out.push_str(text.get(from..to).unwrap_or("")),
        }
        cursor = to;
    }
    out.push_str(text.get(cursor..).unwrap_or(""));
    Value::String(out)
}

/// Resolves every argument of one call against the loop item.
pub fn resolve_args(args: &Value, item: &Value, var: &str) -> Value {
    match args {
        Value::String(text) => substitute(text, item, var),
        Value::Array(entries) => Value::Array(
            entries
                .iter()
                .map(|entry| resolve_args(entry, item, var))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), resolve_args(value, item, var)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;
