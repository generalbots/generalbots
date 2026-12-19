use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub const MOBILE_LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const SKIP_DIRS: &[&str] = &[
    "target",
    ".git",
    "node_modules",
    "dist",
    "botserver-stack",
    "work",
    ".opencode",
];

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        let parent = current.parent().map(|p| p.to_path_buf());
        match parent {
            Some(path) => current = path,
            None => return PathBuf::from("."),
        }
    }
}

pub fn read(rel: &str) -> String {
    read_abs(&repo_root().join(rel))
}

pub fn read_abs(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

pub fn exists(rel: &str) -> bool {
    repo_root().join(rel).exists()
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn forbid_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(rx.is_match(text), "{label}: missing /{pattern}/");
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(!rx.is_match(text), "{label}: forbidden /{pattern}/");
}

pub fn find_index(text: &str, needle: &str, label: &str) -> usize {
    match text.find(needle) {
        Some(at) => at,
        None => {
            assert!(false, "{label}: missing {needle:?}");
            0
        }
    }
}

pub fn count_regex(text: &str, pattern: &str) -> usize {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad count regex {pattern}: {error}");
            return 0;
        }
    };
    rx.find_iter(text).count()
}

pub fn locale_catalog(locale: &str, file: &str) -> String {
    read(&format!("botlib/locales/{locale}/{file}"))
}

pub fn read_string_array(text: &str, name: &str) -> Option<Vec<String>> {
    let decl_pattern = format!(
        r#"(?:var|let|const)\s+{}\s*=\s*\[([^\]]*)\]"#,
        regex::escape(name)
    );
    let decl = match Regex::new(&decl_pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad array regex for {name}: {error}");
            return None;
        }
    };
    let caps = decl.captures(text)?;
    let body = caps.get(1)?.as_str();
    let literal_rx = match Regex::new(r#"'[^']*'|"[^"]*""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad literal regex: {error}");
            return None;
        }
    };
    let mut out = Vec::new();
    for found in literal_rx.find_iter(body) {
        let literal = found.as_str();
        if literal.len() >= 2 {
            out.push(literal[1..literal.len() - 1].to_string());
        }
    }
    Some(out)
}

pub fn extract_function(text: &str, name: &str) -> Option<String> {
    let marker = format!("function {name}(");
    let start = text.find(&marker)?;
    let open_rel = text[start..].find('{')?;
    let open = start + open_rel;
    let mut depth = 0i32;
    for (offset, ch) in text[open..].char_indices() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                let end = open + offset + ch.len_utf8();
                return Some(text[start..end].to_string());
            }
        }
    }
    None
}

fn is_skipped(name: &str) -> bool {
    SKIP_DIRS.iter().any(|skip| *skip == name)
}

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(_) => continue,
        };
        if kind.is_dir() {
            let name = match path.file_name().and_then(|part| part.to_str()) {
                Some(name) => name,
                None => continue,
            };
            if is_skipped(name) {
                continue;
            }
            walk_rs(&path, out);
        } else if kind.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

pub fn count_in_tree(abs_root: &Path, pattern: &str) -> usize {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad tree regex {pattern}: {error}");
            return 0;
        }
    };
    let mut files = Vec::new();
    walk_rs(abs_root, &mut files);
    let mut total = 0usize;
    for file in files {
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(_) => continue,
        };
        total += text.lines().filter(|line| rx.is_match(line)).count();
    }
    total
}

pub fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

pub fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

pub fn slide_fit_zoom(client_width: f64, client_height: f64, user_zoom: f64) -> f64 {
    let available_w = js_max(160.0, client_width - 24.0);
    let available_h = if client_height != 0.0 {
        js_max(120.0, client_height - 24.0)
    } else {
        f64::INFINITY
    };
    let max_scale = js_min(available_w / 960.0, available_h / 540.0);
    let s = js_max(0.1, js_min(max_scale * user_zoom, 3.0));
    if !s.is_finite() || s <= 0.0 {
        1.0
    } else {
        s
    }
}

pub fn assert_close(actual: f64, expected: f64, label: &str) {
    let same = (actual - expected).abs() < 1e-9 || (actual.is_nan() && expected.is_nan());
    assert!(same, "{label}: expected {expected}, got {actual}");
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawerState {
    pub open: bool,
    pub expanded: bool,
}

impl Default for DrawerState {
    fn default() -> Self {
        Self {
            open: false,
            expanded: false,
        }
    }
}

impl DrawerState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, open: bool) {
        self.open = open;
        self.expanded = open;
    }

    pub fn toggle(&mut self) {
        self.set(!self.open);
    }

    pub fn close(&mut self) {
        self.set(false);
    }

    pub fn escape(&mut self) {
        if self.open {
            self.close();
        }
    }

    pub fn expanded_text(&self) -> &'static str {
        if self.expanded {
            "true"
        } else {
            "false"
        }
    }
}
