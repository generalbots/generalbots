use crate::apps_ui::batch_55::folder_root::support::{json_bool, json_str, matches as pattern_matches};
use serde_json::{json, Value};

pub const FIELDS: [&str; 3] = ["to", "cc", "bcc"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub name: String,
    pub email: String,
    pub valid: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub tokens: Vec<Token>,
    pub pending: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecipientState {
    pub to: Entry,
    pub cc: Entry,
    pub bcc: Entry,
}

impl RecipientState {
    pub fn entry(&self, name: &str) -> &Entry {
        match field_index(name) {
            0 => &self.to,
            1 => &self.cc,
            _ => &self.bcc,
        }
    }

    pub fn entry_mut(&mut self, name: &str) -> &mut Entry {
        match field_index(name) {
            0 => &mut self.to,
            1 => &mut self.cc,
            _ => &mut self.bcc,
        }
    }

    pub fn to_json(&self) -> Value {
        let entry = |value: &Entry| {
            json!({
                "tokens": value.tokens.iter().map(|token| json!({
                    "name": token.name,
                    "email": token.email,
                    "valid": token.valid,
                })).collect::<Vec<_>>(),
                "pending": value.pending,
            })
        };
        json!({
            "to": entry(&self.to),
            "cc": entry(&self.cc),
            "bcc": entry(&self.bcc),
        })
    }
}

pub fn field_index(name: &str) -> usize {
    match name {
        "to" => 0,
        "cc" => 1,
        _ => 2,
    }
}

pub fn split_address(raw: &str) -> (String, String) {
    let token = raw
        .trim()
        .trim_matches(|ch| ch == ',' || ch == ';')
        .trim();
    if let Some(open) = token.find('<') {
        if let Some(close) = token.rfind('>') {
            if close > open {
                let name = token[..open].trim().trim_matches('"').to_string();
                let email = token[open + 1..close].trim().to_string();
                return (name, email);
            }
        }
    }
    (String::new(), token.to_string())
}

pub fn is_valid_email(email: &str) -> bool {
    let value = email.trim();
    if value.is_empty() || value.len() > 254 || value.chars().any(char::is_whitespace) {
        return false;
    }
    pattern_matches(
        value,
        r"^[^\s@,;<>]+@[^\s@,;<>]+\.[^\s@,;<>]+$",
    )
}

pub fn split_tokens(text: &str) -> Vec<String> {
    text.split(|ch| matches!(ch, ',' | ';' | '\n' | '\r'))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn address_text(token: &Token) -> String {
    if token.name.is_empty() {
        token.email.clone()
    } else {
        format!("{} <{}>", token.name, token.email)
    }
}

fn parsed_email(raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    split_address(raw).1.trim().to_ascii_lowercase()
}

fn dedupe_entry(entry: &mut Entry) {
    let pending = parsed_email(&entry.pending);
    if pending.is_empty() {
        return;
    }
    let duplicate = entry
        .tokens
        .iter()
        .any(|token| token.email.trim().to_ascii_lowercase() == pending);
    if duplicate {
        entry.pending.clear();
    }
}

#[derive(Clone, Debug, Default)]
pub struct RecipientsModel {
    pub tokens: [Vec<Token>; 3],
    pub inputs: [String; 3],
    pub composing: [bool; 3],
    pub rows_visible: [bool; 3],
}

impl RecipientsModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn type_text(&mut self, name: &str, text: &str) {
        self.inputs[field_index(name)] = text.to_string();
    }

    pub fn input_value(&self, name: &str) -> String {
        self.inputs[field_index(name)].clone()
    }

    pub fn reset(&mut self) {
        self.tokens = [Vec::new(), Vec::new(), Vec::new()];
        self.inputs = [String::new(), String::new(), String::new()];
        self.composing = [false, false, false];
    }

    pub fn set_values(&mut self, values: &[String; 3]) {
        self.reset();
        for (index, value) in values.iter().enumerate() {
            for token in split_tokens(value) {
                self.add_chip(FIELDS[index], &token);
            }
        }
    }

    pub fn add_chip(&mut self, name: &str, raw: &str) -> bool {
        let (parsed_name, email) = split_address(raw);
        if email.is_empty() {
            return false;
        }
        let index = field_index(name);
        let lower = email.to_ascii_lowercase();
        if self.tokens[index]
            .iter()
            .any(|token| token.email.to_ascii_lowercase() == lower)
        {
            return false;
        }
        let valid = is_valid_email(&email);
        self.tokens[index].push(Token {
            name: if valid { parsed_name } else { String::new() },
            email: email.trim().to_string(),
            valid,
        });
        self.rows_visible[index] = true;
        valid
    }

    pub fn commit_input(&mut self, name: &str) {
        let index = field_index(name);
        let tokens = split_tokens(&self.inputs[index]);
        if tokens.is_empty() {
            return;
        }
        for token in tokens {
            self.add_chip(name, &token);
        }
        self.inputs[index].clear();
    }

    pub fn press_enter(&mut self, name: &str) {
        let index = field_index(name);
        if self.composing[index] {
            return;
        }
        if self.inputs[index].trim().is_empty() {
            return;
        }
        self.commit_input(name);
    }

    pub fn blur(&mut self, name: &str) {
        let index = field_index(name);
        if self.composing[index] {
            self.composing[index] = false;
            return;
        }
        if !self.inputs[index].trim().is_empty() {
            self.commit_input(name);
        }
    }

    pub fn compose_start(&mut self, name: &str) {
        self.composing[field_index(name)] = true;
    }

    pub fn compose_end(&mut self, name: &str, text: &str) {
        let index = field_index(name);
        self.inputs[index] = text.to_string();
        self.composing[index] = false;
        if text.chars().any(|ch| matches!(ch, ',' | ';' | '\n' | '\r')) {
            self.commit_input(name);
        } else if !self.tokens[index].is_empty() {
            self.rows_visible[index] = true;
        }
    }

    pub fn chip_count(&self, name: &str) -> usize {
        self.tokens[field_index(name)].len()
    }

    pub fn chip_emails(&self, name: &str) -> Vec<String> {
        self.tokens[field_index(name)]
            .iter()
            .map(|token| token.email.clone())
            .collect()
    }

    pub fn chip_invalid(&self, name: &str) -> bool {
        self.tokens[field_index(name)]
            .iter()
            .any(|token| !token.valid)
    }

    pub fn has_invalid(&self) -> Vec<(String, String)> {
        let mut invalid = Vec::new();
        for (index, name) in FIELDS.iter().enumerate() {
            for token in &self.tokens[index] {
                if !token.valid {
                    invalid.push((name.to_string(), token.email.clone()));
                }
            }
        }
        invalid
    }

    pub fn value_for(&self, name: &str) -> String {
        self.tokens[field_index(name)]
            .iter()
            .filter(|token| token.valid && !token.email.is_empty())
            .map(address_text)
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn row_visible(&self, name: &str) -> bool {
        self.rows_visible[field_index(name)]
    }

    pub fn capture(&self) -> RecipientState {
        let mut state = RecipientState::default();
        for (index, name) in FIELDS.iter().enumerate() {
            let committed = !self.tokens[index].is_empty();
            let mut entry = Entry {
                tokens: self.tokens[index].clone(),
                pending: self.inputs[index].clone(),
            };
            if committed {
                dedupe_entry(&mut entry);
            }
            *state.entry_mut(name) = entry;
        }
        state
    }

    pub fn project(state: &RecipientState) -> [String; 3] {
        let mut output = [String::new(), String::new(), String::new()];
        for (index, name) in FIELDS.iter().enumerate() {
            output[index] = state
                .entry(name)
                .tokens
                .iter()
                .filter(|token| token.valid && !token.email.is_empty())
                .map(address_text)
                .collect::<Vec<_>>()
                .join(", ");
        }
        output
    }

    pub fn has_state_pending(state: &RecipientState) -> bool {
        FIELDS
            .iter()
            .any(|name| !state.entry(name).pending.trim().is_empty())
    }

    pub fn has_state_tokens(state: &RecipientState) -> bool {
        FIELDS
            .iter()
            .any(|name| state.entry(name).tokens.iter().any(|token| !token.email.is_empty()))
    }

    pub fn has_pending_value(data: &Value) -> bool {
        let Some(state) = data.get("recipients") else {
            return false;
        };
        FIELDS.iter().any(|name| {
            state
                .get(*name)
                .and_then(|entry| entry.get("pending"))
                .and_then(Value::as_str)
                .map(|pending| !pending.trim().is_empty())
                .unwrap_or(false)
        })
    }

    pub fn can_restore(data: &Value) -> bool {
        if data.is_null() || data.is_object() && data.as_object().map(|map| map.is_empty()).unwrap_or(false) {
            return false;
        }
        let Some(state) = data.get("recipients") else {
            return !["to", "cc", "bcc"]
                .iter()
                .all(|name| json_str(data, name).is_empty());
        };
        FIELDS.iter().any(|name| {
            let Some(entry) = state.get(*name) else {
                return false;
            };
            let pending = json_str(entry, "pending");
            let tokens = entry
                .get("tokens")
                .and_then(Value::as_array)
                .map(|items| !items.is_empty())
                .unwrap_or(false);
            !pending.trim().is_empty() || tokens
        })
    }

    pub fn has_work_state(state: &RecipientState) -> bool {
        Self::has_state_pending(state) || Self::has_state_tokens(state)
    }

    pub fn restore(&mut self, data: &Value) {
        let Some(raw_state) = data.get("recipients") else {
            self.set_values(&[
                json_str(data, "to").to_string(),
                json_str(data, "cc").to_string(),
                json_str(data, "bcc").to_string(),
            ]);
            return;
        };
        let mut clean = RecipientState::default();
        for name in FIELDS {
            let entry = raw_state.get(name);
            let mut tokens = Vec::new();
            if let Some(items) = entry.and_then(|value| value.get("tokens")).and_then(Value::as_array) {
                for item in items {
                    tokens.push(Token {
                        name: json_str(item, "name").to_string(),
                        email: json_str(item, "email").to_string(),
                        valid: json_bool(item, "valid"),
                    });
                }
            }
            let pending = entry
                .and_then(|value| value.get("pending"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            *clean.entry_mut(name) = Entry { tokens, pending };
        }
        for name in FIELDS {
            dedupe_entry(clean.entry_mut(name));
        }
        let mut values = [String::new(), String::new(), String::new()];
        for (index, name) in FIELDS.iter().enumerate() {
            values[index] = clean
                .entry(name)
                .tokens
                .iter()
                .map(address_text)
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
        }
        self.set_values(&values);
        for (index, name) in FIELDS.iter().enumerate() {
            let entry = clean.entry(name);
            if !entry.pending.is_empty() {
                self.inputs[index] = entry.pending.clone();
                self.rows_visible[index] = true;
            } else if !entry.tokens.is_empty() && self.tokens[index].is_empty() {
                continue;
            } else {
                self.inputs[index].clear();
            }
        }
    }
}
