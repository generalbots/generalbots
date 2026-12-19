use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(dir) => dir,
        Err(_) => PathBuf::from("."),
    };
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

pub fn read(rel: &str) -> Result<String, String> {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
}

pub fn suite(rel: &str) -> Result<String, String> {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("bad regex {pattern}: {error}"))
}

/// Concatenates every double-quoted JavaScript string literal in `fragment`.
/// Used to reconstruct CSS arrays emitted by shipped UI modules.
pub fn concat_string_literals(fragment: &str) -> String {
    let mut out = String::new();
    let mut chars = fragment.chars();
    while let Some(ch) = chars.next() {
        if ch != '"' {
            continue;
        }
        while let Some(inner) = chars.next() {
            match inner {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => out.push(other),
                    None => break,
                },
                other => out.push(other),
            }
        }
    }
    out
}

/// Extracts the concatenated string array between `after` and the next `until`.
pub fn extract_string_array(source: &str, after: &str, until: &str) -> Option<String> {
    let start = source.find(after)? + after.len();
    let rest = &source[start..];
    let end = rest.find(until)?;
    Some(concat_string_literals(&rest[..end]))
}

pub fn block_at<'a>(source: &'a str, selector: &str) -> Result<&'a str, String> {
    let start = source
        .find(selector)
        .ok_or_else(|| format!("missing CSS block: {selector}"))?;
    let after = &source[start..];
    let open = after
        .find('{')
        .ok_or_else(|| format!("unclosed CSS block: {selector}"))?;
    let close = after[open..]
        .find('}')
        .ok_or_else(|| format!("unclosed CSS block: {selector}"))?;
    Ok(&after[open + 1..open + close])
}

pub fn declaration(block: &str, property: &str) -> Result<String, String> {
    let pattern = format!(r"(?:^|;)\s*{}\s*:\s*([^;]+)", property);
    let compiled = regex(&pattern)?;
    match compiled.captures(block) {
        Some(captures) => match captures.get(1) {
            Some(value) => Ok(value.as_str().trim().to_string()),
            None => Ok(String::new()),
        },
        None => Ok(String::new()),
    }
}

pub struct Checks {
    passed: usize,
    failures: Vec<String>,
}

impl Checks {
    pub fn new() -> Self {
        Self {
            passed: 0,
            failures: Vec::new(),
        }
    }

    pub fn ok(&mut self, condition: bool, label: impl Into<String>) {
        if condition {
            self.passed += 1;
        } else {
            self.failures.push(label.into());
        }
    }

    pub fn same<T: PartialEq + std::fmt::Debug>(
        &mut self,
        actual: T,
        expected: T,
        label: impl Into<String>,
    ) {
        let label = label.into();
        if actual == expected {
            self.passed += 1;
        } else {
            self.failures
                .push(format!("{label}: expected {expected:?}, got {actual:?}"));
        }
    }

    pub fn contains(&mut self, text: &str, needle: &str, label: impl Into<String>) {
        self.ok(
            text.contains(needle),
            format!("{}: missing literal {needle:?}", label.into()),
        );
    }

    pub fn rejects(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        match regex(pattern) {
            Ok(compiled) => self.ok(
                !compiled.is_match(text),
                format!("{label}: forbidden regex /{pattern}/ matched"),
            ),
            Err(error) => self.failures.push(format!("{label}: {error}")),
        }
    }

    pub fn matches(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        match regex(pattern) {
            Ok(compiled) => self.ok(
                compiled.is_match(text),
                format!("{label}: missing regex /{pattern}/"),
            ),
            Err(error) => self.failures.push(format!("{label}: {error}")),
        }
    }

    pub fn read(&mut self, rel: &str) -> Option<String> {
        match read(rel) {
            Ok(text) => Some(text),
            Err(error) => {
                self.failures.push(format!("cannot read {rel}: {error}"));
                None
            }
        }
    }

    pub fn read_has(&mut self, rel: &str, needle: &str, label: impl Into<String>) {
        let label = label.into();
        if let Some(text) = self.read(rel) {
            self.contains(&text, needle, label);
        }
    }

    pub fn read_matches(&mut self, rel: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        if let Some(text) = self.read(rel) {
            self.matches(&text, pattern, label);
        }
    }

    pub fn read_rejects(&mut self, rel: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        if let Some(text) = self.read(rel) {
            self.rejects(&text, pattern, label);
        }
    }

    pub fn finish(self, suite: &str) -> Result<(), String> {
        if self.failures.is_empty() {
            return Ok(());
        }
        let mut message = format!(
            "{suite}: {} failed, {} passed",
            self.failures.len(),
            self.passed
        );
        for failure in self.failures {
            message.push_str("\nFAIL ");
            message.push_str(&failure);
        }
        Err(message)
    }
}

pub fn parse_ftl(source: &str) -> Result<Vec<(String, String)>, String> {
    let compiled = regex(r"^([A-Za-z][A-Za-z0-9_-]*)\s*=\s*(.*)$")?;
    let mut entries: Vec<(String, String)> = Vec::new();
    for line in source.lines() {
        if let Some(captures) = compiled.captures(line) {
            let key = match captures.get(1) {
                Some(value) => value.as_str().to_string(),
                None => continue,
            };
            let value = match captures.get(2) {
                Some(value) => value.as_str().to_string(),
                None => String::new(),
            };
            if entries.iter().any(|(existing, _)| *existing == key) {
                return Err(format!("duplicate catalogue key {key}"));
            }
            entries.push((key, value));
        }
    }
    Ok(entries)
}

pub fn ftl_value<'a>(entries: &'a [(String, String)], key: &str) -> Option<&'a str> {
    entries
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}
