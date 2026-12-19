use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => break,
        }
    }
    PathBuf::from(".")
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); unreachable!() })
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| { assert!(false, "bad regex {pattern}: {error}"); unreachable!() })
}

pub fn matches(text: &str, pattern: &str) -> bool {
    regex(pattern).is_match(text)
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(matches(text, pattern), "{label}: missing /{pattern}/");
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    assert!(!matches(text, pattern), "{label}: unexpected /{pattern}/");
}

/// Extracts the inside of the CSS rule whose selector starts at `selector`.
/// Mirrors the JS `blockAt` helper including nested blocks and occurrences.
pub fn css_block(source: &str, selector: &str, occurrence: usize) -> String {
    let wanted = occurrence.max(1);
    let mut from = 0usize;
    let mut start = None;
    for _ in 0..wanted {
        match source[from..].find(selector) {
            Some(offset) => {
                let at = from + offset;
                start = Some(at);
                from = at + selector.len();
            }
            None => { assert!(false, "missing CSS block: {selector}"); unreachable!() },
        }
    }
    let start = start.unwrap_or_else(|| { assert!(false, "missing CSS block: {selector}"); unreachable!() });
    let open_rel = source[start..]
        .find('{')
        .unwrap_or_else(|| { assert!(false, "missing opening brace for {selector}"); unreachable!() });
    let open = start + open_rel;
    let mut depth = 0i32;
    for (offset, ch) in source[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return source[open + 1..open + offset].to_string();
                }
            }
            _ => {}
        }
    }
    assert!(false, "unclosed CSS block: {selector}"); unreachable!()
}

pub fn collapse_whitespace(text: &str) -> String {
    regex(r"\s+").replace_all(text, " ").trim().to_string()
}

/// Mirrors the composer's address parsing: comma-separated, display names
/// between angle brackets stripped to the address.
pub fn parse_addresses(value: Option<&str>) -> Vec<String> {
    let raw = value.unwrap_or("");
    regex(r"\s*,\s*")
        .split(raw)
        .filter_map(|token| {
            let address = match regex(r"<([^>]+)>").captures(token) {
                Some(capture) => capture
                    .get(1)
                    .map(|item| item.as_str().to_string())
                    .unwrap_or_default(),
                None => token.to_string(),
            };
            let trimmed = address.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chip {
    pub email: String,
    pub valid: bool,
}

/// Small chip model mirroring `06b_recipient_chips.js` state, rendering and
/// `valueFor`/`moveChip` semantics. Visibility is modelled per field: the
/// To row is always visible; both Cc and Bcc share one `.cc-bcc` row that
/// starts collapsed and is revealed whenever a field in it holds chips.
#[derive(Clone, Debug)]
pub struct ChipModel {
    pub fields: [Vec<Chip>; 3],
    pub cc_row_display: String,
    pub raw_inputs: [String; 3],
    pub status: String,
    pub move_focus: usize,
}

impl ChipModel {
    pub const TO: usize = 0;
    pub const CC: usize = 1;
    pub const BCC: usize = 2;

    pub fn new() -> Self {
        Self {
            fields: [Vec::new(), Vec::new(), Vec::new()],
            cc_row_display: "none".to_string(),
            raw_inputs: [String::new(), String::new(), String::new()],
            status: String::new(),
            move_focus: Self::TO,
        }
    }

    pub fn index(field: &str) -> usize {
        match field {
            "cc" => Self::CC,
            "bcc" => Self::BCC,
            _ => Self::TO,
        }
    }

    fn reveal_if_needed(&mut self, index: usize) {
        if (index == Self::CC || index == Self::BCC) && !self.fields[index].is_empty() {
            self.cc_row_display = "flex".to_string();
        }
    }

    pub fn add_token(&mut self, field: &str, email: &str, source: &str) -> bool {
        let index = Self::index(field);
        let address = email.trim().to_string();
        if address.is_empty() {
            return false;
        }
        let key = address.to_lowercase();
        if self.fields[index]
            .iter()
            .any(|chip| chip.email.to_lowercase() == key)
        {
            self.status = format!("{address} is already a recipient.");
            return false;
        }
        let valid = address.contains('@') && address.contains('.') && !address.contains(' ');
        self.fields[index].push(Chip {
            email: address,
            valid,
        });
        self.raw_inputs[index].clear();
        self.reveal_if_needed(index);
        let total: usize = self.fields.iter().map(Vec::len).sum();
        self.status = format!("{total} recipients selected");
        let _ = source;
        true
    }

    pub fn set_values(&mut self, to: &str, cc: &str, bcc: &str) {
        *self = Self::new();
        for (field, value) in [("to", to), ("cc", cc), ("bcc", bcc)] {
            for token in regex(r"[,;\n\r]+").split(value) {
                let trimmed = token.trim();
                if !trimmed.is_empty() {
                    self.add_token(field, trimmed, "manual");
                }
            }
        }
    }

    pub fn remove(&mut self, field: &str, email: &str) {
        let index = Self::index(field);
        let key = email.to_lowercase();
        self.fields[index].retain(|chip| chip.email.to_lowercase() != key);
        let total: usize = self.fields.iter().map(Vec::len).sum();
        self.status = if total == 0 {
            String::new()
        } else {
            format!("{total} recipients selected")
        };
    }

    pub fn move_chip(&mut self, from: &str, to: &str, email: &str) -> bool {
        if from == to {
            return false;
        }
        let from_index = Self::index(from);
        let to_index = Self::index(to);
        let Some(position) = self.fields[from_index]
            .iter()
            .position(|chip| chip.email == email)
        else {
            return false;
        };
        let chip = self.fields[from_index].remove(position);
        if !self.fields[to_index].iter().any(|item| item.email == chip.email) {
            self.fields[to_index].push(chip);
        }
        self.reveal_if_needed(to_index);
        self.move_focus = to_index;
        self.status = format!("Moved {email} to {}.", ["To", "Cc", "Bcc"][to_index]);
        true
    }

    pub fn chips(&self, field: &str) -> Vec<String> {
        let index = Self::index(field);
        self.fields[index]
            .iter()
            .map(|chip| chip.email.clone())
            .collect()
    }

    pub fn visible_chips(&self, field: &str) -> Vec<String> {
        let index = Self::index(field);
        if (index == Self::CC || index == Self::BCC) && self.cc_row_display == "none" {
            Vec::new()
        } else {
            self.chips(field)
        }
    }

    pub fn value_for(&self, field: &str) -> String {
        let index = Self::index(field);
        self.fields[index]
            .iter()
            .filter(|chip| chip.valid)
            .map(|chip| chip.email.clone())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Mirrors 01_compose.js `recipientsFor`: chip model first, raw input as
    /// fallback. Cc/Bcc keys are only present when non-empty.
    pub fn payload(&self) -> BTreeMap<String, String> {
        let mut data = BTreeMap::new();
        let recipients_for = |field: &str, index: usize| {
            let value = self.value_for(field);
            if !value.is_empty() {
                value
            } else {
                self.raw_inputs[index].trim().to_string()
            }
        };
        data.insert("to".to_string(), recipients_for("to", Self::TO));
        let cc = recipients_for("cc", Self::CC);
        let bcc = recipients_for("bcc", Self::BCC);
        if !cc.trim().is_empty() {
            data.insert("cc".to_string(), cc.trim().to_string());
        }
        if !bcc.trim().is_empty() {
            data.insert("bcc".to_string(), bcc.trim().to_string());
        }
        data
    }
}
