use regex::Regex;
use std::fs;
use std::path::PathBuf;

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

pub fn find_line(rel: &str, pattern: &str) -> usize {
    let text = read(rel);
    assert!(
        !text.is_empty(),
        "evidence file missing or empty: {rel}"
    );
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return 0;
        }
    };
    for (index, line) in text.lines().enumerate() {
        if rx.is_match(line) {
            return index + 1;
        }
    }
    assert!(
        false,
        "evidence anchor not found in {rel} for /{pattern}/"
    );
    0
}

pub fn span(text: &str, start_marker: &str, end_marker: &str) -> String {
    let start = match text.find(start_marker) {
        Some(at) => at,
        None => {
            assert!(false, "missing start marker <{start_marker}>");
            return String::new();
        }
    };
    let search_from = start + start_marker.len();
    let end_rel = match text[search_from..].find(end_marker) {
        Some(at) => at,
        None => {
            assert!(false, "missing end marker <{end_marker}>");
            return String::new();
        }
    };
    let end = search_from + end_rel;
    assert!(end > start, "empty span between markers");
    text[start..end].to_string()
}

pub fn count_lines_matching(text: &str, pattern: &str) -> usize {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return 0;
        }
    };
    text.lines().filter(|line| rx.is_match(line)).count()
}

pub fn scan_app_js(app_id: &str, pattern: &str) -> usize {
    let root = match app_id {
        "Docs" => "botui/ui/suite/docs/modules",
        "Sheets" => "botui/ui/suite/sheet",
        "Slides" => "botui/ui/suite/slides/modules",
        _ => {
            assert!(false, "unknown app id {app_id}");
            return 0;
        }
    };
    let dir = repo_root().join(root);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return 0;
        }
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        if let Ok(entry) = entry {
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.path().is_file() && name.ends_with(".js") {
                names.push(name);
            }
        }
    }
    names.sort();
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return 0;
        }
    };
    let mut count = 0usize;
    for name in names {
        let path = dir.join(&name);
        if let Ok(text) = fs::read_to_string(&path) {
            count += text.lines().filter(|line| rx.is_match(line)).count();
        }
    }
    count
}

pub const PROGRESS_CANCEL: &str =
    r"AbortController|progress-?bar|aria-valuenow|cancelImport|abortImport|abort-controller";
pub const VIRTUALIZATION: &str =
    r"virtual-grid|visibleRowRange|renderWindow|mountPlan|OVERSCAN";
pub const SERVER_WINDOW: &str =
    r"/load\?range|loadRange|start_row=|end_row=|&range=|&offset=";

pub const APPS: &[&str] = &["Docs", "Sheets", "Slides"];
pub const CAPABILITIES: &[&str] = &[
    "windowed_reads",
    "progress_cancel",
    "virtualized_render",
    "memory_caps",
    "documented_oom",
];
