use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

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
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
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

pub fn compile(pattern: &str, label: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(rx) => Some(rx),
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            None
        }
    }
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn forbid_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    if let Some(rx) = compile(pattern, label) {
        assert!(rx.is_match(text), "{label}: missing /{pattern}/");
    }
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    if let Some(rx) = compile(pattern, label) {
        assert!(!rx.is_match(text), "{label}: forbidden /{pattern}/");
    }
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

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn count_regex(text: &str, pattern: &str, label: &str) -> usize {
    match compile(pattern, label) {
        Some(rx) => rx.find_iter(text).count(),
        None => 0,
    }
}

pub fn line_count(text: &str) -> usize {
    match compile(r"\r?\n", "newline split") {
        Some(rx) => rx.split(text).count(),
        None => 0,
    }
}

pub fn read_string_array(text: &str, name: &str) -> Option<Vec<String>> {
    let decl_pattern = format!(
        r#"(?:var|let|const)\s+{}\s*=\s*\[([^\]]*)\]"#,
        regex::escape(name)
    );
    let decl = compile(&decl_pattern, "array declaration")?;
    let body = decl.captures(text)?.get(1)?.as_str();
    let literals = compile(r#"'[^']*'|"[^"]*""#, "array literals")?;
    let mut out = Vec::new();
    for found in literals.find_iter(body) {
        let item = found.as_str();
        if item.len() >= 2 {
            out.push(item[1..item.len() - 1].to_string());
        }
    }
    Some(out)
}

fn walk_rs(dir: &Path, rx: &Regex, total: &mut usize) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if file_type.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk_rs(&path, rx, total);
            }
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let is_rs = match path.extension() {
            Some(ext) => ext == "rs",
            None => false,
        };
        if !is_rs {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&path) {
            *total += text.lines().filter(|line| rx.is_match(line)).count();
        }
    }
}

/// Mirrors the JS `countInTree`: counts matching lines in every `.rs` file
/// below `rel_root`, skipping the same generated/vendor directories.
pub fn count_lines_in_tree(rel_root: &str, pattern: &str, label: &str) -> usize {
    let rx = match compile(pattern, label) {
        Some(rx) => rx,
        None => return 0,
    };
    let root = repo_root().join(rel_root);
    let mut total = 0usize;
    walk_rs(&root, &rx, &mut total);
    total
}
