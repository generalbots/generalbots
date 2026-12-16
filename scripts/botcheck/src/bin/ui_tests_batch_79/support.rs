use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> Result<PathBuf, String> {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return Ok(root);
        }
    }
    let mut current =
        std::env::current_dir().map_err(|error| format!("current dir: {error}"))?;
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return Ok(current);
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return Err("repository root not found".to_string()),
        }
    }
}

pub fn read(rel: &str) -> Result<String, String> {
    let path = repo_root()?.join(rel);
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

pub fn suite(rel: &str) -> Result<String, String> {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("bad regex {pattern}: {error}"))
}

pub fn require(condition: bool, label: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(label.to_string())
    }
}

pub fn require_text(text: &str, needle: &str, label: &str) -> Result<(), String> {
    if text.contains(needle) {
        Ok(())
    } else {
        Err(format!("{label}: missing {needle:?}"))
    }
}

pub fn require_absent(text: &str, needle: &str, label: &str) -> Result<(), String> {
    if !text.contains(needle) {
        Ok(())
    } else {
        Err(format!("{label}: found forbidden {needle:?}"))
    }
}

pub fn require_match(text: &str, pattern: &str, label: &str) -> Result<(), String> {
    let compiled = regex(pattern)?;
    if compiled.is_match(text) {
        Ok(())
    } else {
        Err(format!("{label}: missing /{pattern}/"))
    }
}

pub fn require_no_match(text: &str, pattern: &str, label: &str) -> Result<(), String> {
    let compiled = regex(pattern)?;
    if compiled.is_match(text) {
        Err(format!("{label}: matched forbidden /{pattern}/"))
    } else {
        Ok(())
    }
}

pub fn require_locale_key(rel_template: &str, key: &str) -> Result<(), String> {
    let needle = format!("{key} =");
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path)?;
        if !catalog.contains(&needle) {
            return Err(format!("{locale} misses {key} in {path}"));
        }
    }
    Ok(())
}

pub fn parse_ftl(catalog: &str) -> Result<BTreeMap<String, String>, String> {
    let pattern = regex(r"^([A-Za-z0-9_-]+)\s*=\s*(.*)$")?;
    let mut entries = BTreeMap::new();
    for line in catalog.split('\n') {
        let trimmed = match line.strip_suffix('\r') {
            Some(value) => value,
            None => line,
        };
        if let Some(captures) = pattern.captures(trimmed) {
            let key = match captures.get(1) {
                Some(value) => value.as_str().to_string(),
                None => continue,
            };
            let text = match captures.get(2) {
                Some(value) => value.as_str().to_string(),
                None => String::new(),
            };
            entries.insert(key, text);
        }
    }
    Ok(entries)
}

pub fn locale_catalog(locale: &str, file: &str) -> Result<BTreeMap<String, String>, String> {
    let catalog = read(&format!("botlib/locales/{locale}/{file}"))?;
    parse_ftl(&catalog)
}

pub fn translate(
    catalog: &BTreeMap<String, String>,
    key: &str,
    fallback: &str,
    params: &[(&str, &str)],
) -> Result<String, String> {
    let mut text = match catalog.get(key) {
        Some(value) => value.clone(),
        None => fallback.to_string(),
    };
    for (name, value) in params {
        let pattern = format!(r"\{{\s*\$?{}\s*\}}", regex::escape(name));
        let compiled = regex(&pattern)?;
        text = compiled.replace_all(&text, *value).into_owned();
    }
    Ok(text)
}
