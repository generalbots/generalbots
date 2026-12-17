//! Shared helpers for the batch-03 UI test ports: assertion collection, repo
//! root discovery, source slicing and a minimal URL/percent-codec compatible
//! with the URL behavior the login handoff tests depend on.

use std::cell::RefCell;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Default)]
pub struct Checks {
    passed: usize,
    failures: Vec<String>,
}

impl Checks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn passed(&self) -> usize {
        self.passed
    }

    pub fn failures(&self) -> usize {
        self.failures.len()
    }

    pub fn check(&mut self, condition: bool, label: &str) {
        if condition {
            self.passed += 1;
        } else {
            self.failures.push(label.to_string());
        }
    }

    pub fn eq(&mut self, actual: &str, expected: &str, label: &str) {
        if actual == expected {
            self.passed += 1;
        } else {
            self.failures.push(format!(
                "{label}\n  expected: {expected:?}\n  actual:   {actual:?}"
            ));
        }
    }

    pub fn finish(self, heading: &str) -> Result<(), String> {
        if self.failures.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "{heading}: {} passed, {} failed\n{}",
                self.passed,
                self.failures.len(),
                self.failures
                    .iter()
                    .map(|failure| format!("  FAIL {failure}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ))
        }
    }
}

pub fn find_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() && Path::new(&root).join("botui").is_dir() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") {
        candidates.push(PathBuf::from(manifest));
    }
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut cursor = exe.parent().map(Path::to_path_buf);
        while let Some(path) = cursor {
            candidates.push(path.clone());
            cursor = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() && dir.join("botserver").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    PathBuf::from(".")
}

pub fn read_repo(root: &Path, rel: &str) -> Result<String, String> {
    fs::read_to_string(root.join(rel)).map_err(|error| format!("{rel}: {error}"))
}

pub fn read_or_record(root: &Path, rel: &str, checks: &mut Checks) -> String {
    match read_repo(root, rel) {
        Ok(text) => text,
        Err(error) => {
            checks.check(false, &format!("read {error}"));
            String::new()
        }
    }
}

/// JS `String.prototype.indexOf`-style slice: starts at `start` and ends just
/// before `end`; empty when `start` is absent, extends to EOF when `end` is.
pub fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let Some(at) = src.find(start) else {
        return "";
    };
    let rest = &src[at + start.len()..];
    match rest.find(end) {
        Some(stop) => &src[at..at + start.len() + stop],
        None => &src[at..],
    }
}

pub fn ordered(checks: &mut Checks, span: &str, markers: &[&str], label: &str) {
    let mut last: i64 = -1;
    for marker in markers {
        let at = span
            .find(marker)
            .map(|index| index as i64)
            .unwrap_or(-1);
        checks.check(at != -1, &format!("{label} contains {marker}"));
        checks.check(at > last, &format!("{label} orders {marker}"));
        last = at;
    }
}

/// Shared in-memory localStorage/sessionStorage used by the clock and isolation
/// ports. `Rc<RefCell<_>>` mirrors the single JS object shared across sandboxes.
pub type SharedStorage = Rc<RefCell<HashMap<String, String>>>;

pub fn shared_storage() -> SharedStorage {
    Rc::new(RefCell::new(HashMap::new()))
}

pub fn storage_get(storage: &SharedStorage, key: &str) -> Option<String> {
    storage.borrow().get(key).cloned()
}

pub fn storage_set(storage: &SharedStorage, key: &str, value: &str) {
    storage.borrow_mut().insert(key.to_string(), value.to_string());
}

pub fn storage_remove(storage: &SharedStorage, key: &str) {
    storage.borrow_mut().remove(key);
}

// ── percent codec / query strings ───────────────────────────────────────────

fn is_unreserved_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~')
}

fn is_query_safe_byte(b: u8) -> bool {
    is_unreserved_byte(b) || matches!(b, b'*' | b'\'' | b'(' | b')' | b'!')
}

/// `encodeURIComponent`: leaves `A-Z a-z 0-9 - _ . ! ~ * ' ( )` untouched.
pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for &byte in value.as_bytes() {
        if is_unreserved_byte(byte) || matches!(byte, b'!' | b'*' | b'\'' | b'(' | b')') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// `decodeURIComponent`; invalid UTF-8 or a bad `%xx` escape is an error, as
/// the URI decoder throws and the handoff validator turns that into rejection.
pub fn decode_uri_component(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'%' {
            if index + 2 >= bytes.len() {
                return Err("truncated percent escape".to_string());
            }
            let high = hex_nibble(bytes[index + 1]).ok_or_else(|| "bad escape".to_string())?;
            let low = hex_nibble(bytes[index + 2]).ok_or_else(|| "bad escape".to_string())?;
            out.push(high * 16 + low);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|error| error.to_string())
}

fn form_decode(value: &str) -> Result<String, String> {
    let plus = value.replace('+', " ");
    decode_uri_component(&plus)
}

pub fn parse_query_pairs(query: &str) -> Vec<(String, String)> {
    let trimmed = query.strip_prefix('?').unwrap_or(query);
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut pairs = Vec::new();
    for part in trimmed.split('&') {
        if part.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = match part.find('=') {
            Some(index) => (&part[..index], &part[index + 1..]),
            None => (part, ""),
        };
        let key = form_decode(raw_key).unwrap_or_else(|_| raw_key.to_string());
        let value = form_decode(raw_value).unwrap_or_else(|_| raw_value.to_string());
        pairs.push((key, value));
    }
    pairs
}

fn form_encode_pair(key: &str, value: &str) -> String {
    let encode = |input: &str| -> String {
        let mut out = String::new();
        for &byte in input.as_bytes() {
            if is_query_safe_byte(byte) {
                out.push(byte as char);
            } else if byte == b' ' {
                out.push('+');
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    };
    format!("{}={}", encode(key), encode(value))
}

/// `URLSearchParams.prototype.toString` for an ordered list of pairs.
pub fn serialize_query_pairs(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| form_encode_pair(key, value))
        .collect::<Vec<_>>()
        .join("&")
}
