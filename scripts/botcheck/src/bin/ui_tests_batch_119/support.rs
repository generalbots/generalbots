use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub const AUDIT_ORDER: &[&str] = &[
    "25_audit_graph.js",
    "25a_audit_reports.js",
    "26_audit_eval.js",
    "26a_audit_engine.js",
    "27_audit_panel.js",
    "28_audit_sections.js",
    "28a_audit_sections2.js",
    "29_audit_overlay.js",
    "30_audit_boot.js",
];

pub const CHART_ORDER: &[&str] = &[
    "31_charting_data.js",
    "32_charting_palette.js",
    "33_charting_svg.js",
    "34a_charting_types_cartesian.js",
    "34b_charting_types_hierarchy.js",
    "34c_charting_types_variants.js",
    "35_charting_overlays.js",
    "36_charting_render.js",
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

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn module(file: &str) -> String {
    suite(&format!("sheet/js/modules-sheet-advanced/{file}"))
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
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
    assert!(!rx.is_match(text), "{label}: unexpected /{pattern}/");
}

pub fn find_index(text: &str, needle: &str, label: &str) -> usize {
    match text.find(needle) {
        Some(index) => index,
        None => {
            assert!(false, "{label}: missing {needle:?}");
            0
        }
    }
}

pub fn count_lines(text: &str) -> usize {
    text.split('\n').count()
}
