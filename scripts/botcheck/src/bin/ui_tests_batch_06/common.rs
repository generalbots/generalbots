use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn read_rel(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite_file(rel: &str) -> String {
    read_rel(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> regex::Regex {
    match regex::Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            loop {}
        }
    }
}

pub fn check(condition: bool, label: &str) {
    assert!(condition, "FAIL: {label}");
}

pub fn translate(key: &str, fallback: &str, params: &[(&str, &str)]) -> String {
    let mut text = fallback.to_string();
    for (name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
        text = text.replace(&format!("{{ ${name} }}"), value);
        text = text.replace(&format!("{{${name}}}"), value);
    }
    if text.is_empty() {
        key.to_string()
    } else {
        text
    }
}

#[derive(Clone, Debug, Default)]
pub struct MemoryStorage {
    pub data: HashMap<String, String>,
    pub fail_keys: Vec<String>,
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_data(data: HashMap<String, String>) -> Self {
        Self { data, fail_keys: Vec::new() }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if self.fail_keys.iter().any(|blocked| blocked == key) {
            return Err("storage unavailable".into());
        }
        self.data.insert(key.to_string(), value.to_string());
        Ok(())
    }

    pub fn remove(&mut self, key: &str) {
        self.data.remove(key);
    }
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
