use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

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

pub fn span<'a>(text: &'a str, start_marker: &str, end_marker: &str, label: &str) -> &'a str {
    let start = find_index(text, start_marker, label);
    let rest = &text[start + start_marker.len()..];
    let end = match rest.find(end_marker) {
        Some(offset) => start + start_marker.len() + offset,
        None => {
            assert!(
                false,
                "{label}: missing end marker {end_marker:?} after {start_marker:?}"
            );
            0
        }
    };
    assert!(
        end > start,
        "{label}: empty source span between {start_marker:?} and {end_marker:?}"
    );
    &text[start..end]
}

pub fn ordered(text: &str, before: &str, after: &str, label: &str) {
    let b = find_index(text, before, label);
    let a = find_index(text, after, label);
    assert!(
        b < a,
        "{label}: ordering regressed: {before:?} must precede {after:?}"
    );
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn line_count(text: &str) -> usize {
    let rx = match Regex::new(r"\r?\n") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad newline regex: {error}");
            return 0;
        }
    };
    rx.split(text).count()
}

pub fn locale_catalog(locale: &str, file: &str) -> String {
    read(&format!("botlib/locales/{locale}/{file}"))
}

pub fn forbid_word(text: &str, word: &str, label: &str) {
    let pattern = format!(r"\b{}\b", word);
    forbid_match(text, &pattern, &format!("{label}: word {word}"));
}

pub fn relative_slash(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

fn collect_with_ext(dir: &Path, root: &Path, ext: &str, found: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "read_dir {}: {error}", dir.display());
            return;
        }
    };
    let mut items: Vec<PathBuf> = entries.filter_map(|entry| entry.ok().map(|e| e.path())).collect();
    items.sort_by(|a, b| match (a.file_name(), b.file_name()) {
        (Some(left), Some(right)) => left.cmp(right),
        _ => a.cmp(b),
    });
    for full in items {
        if full.is_dir() {
            collect_with_ext(&full, root, ext, found);
        } else if matches!(
            full.file_name(),
            Some(name) if name.to_string_lossy().ends_with(ext)
        ) {
            found.push(relative_slash(root, &full));
        }
    }
}

pub fn source_files(rel_dir: &str, ext: &str) -> Vec<String> {
    let root = repo_root();
    let directory = root.join(rel_dir);
    assert!(directory.exists(), "source root must ship: {rel_dir}");
    let mut found = Vec::new();
    collect_with_ext(&directory, &root, ext, &mut found);
    found
}

pub struct ScanStats {
    pub files: usize,
    pub bytes: usize,
    pub hits: Vec<String>,
}

pub fn scan_sources(
    rel_dirs: &[&str],
    extensions: &[&str],
    tokens: &[&str],
    skip_dirs: &[&str],
) -> ScanStats {
    let root = repo_root();
    let mut stats = ScanStats {
        files: 0,
        bytes: 0,
        hits: Vec::new(),
    };
    for rel_dir in rel_dirs {
        let directory = root.join(rel_dir);
        assert!(
            directory.exists(),
            "scan root must ship: {rel_dir}"
        );
        walk_scan(
            &directory,
            &root,
            extensions,
            tokens,
            skip_dirs,
            &mut stats,
        );
    }
    stats
}

fn walk_scan(
    dir: &Path,
    root: &Path,
    extensions: &[&str],
    tokens: &[&str],
    skip_dirs: &[&str],
    stats: &mut ScanStats,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "read_dir {}: {error}", dir.display());
            return;
        }
    };
    let mut items: Vec<PathBuf> = entries.filter_map(|entry| entry.ok().map(|e| e.path())).collect();
    items.sort_by(|a, b| match (a.file_name(), b.file_name()) {
        (Some(left), Some(right)) => left.cmp(right),
        _ => a.cmp(b),
    });
    for full in items {
        let name = match full.file_name() {
            Some(value) => value.to_string_lossy().to_string(),
            None => String::new(),
        };
        if full.is_dir() {
            if !skip_dirs.iter().any(|skip| *skip == name) {
                walk_scan(&full, root, extensions, tokens, skip_dirs, stats);
            }
            continue;
        }
        let has_ext = extensions.iter().any(|ext| match full.extension() {
            Some(value) => format!(".{}", value.to_string_lossy()) == *ext,
            None => false,
        });
        if !has_ext {
            continue;
        }
        let raw = match fs::read_to_string(&full) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "{}: {error}", full.display());
                return;
            }
        };
        let lower = raw.to_lowercase();
        stats.files += 1;
        stats.bytes += lower.chars().count();
        let rel = relative_slash(root, &full);
        for token in tokens {
            if lower.contains(token) {
                stats.hits.push(format!("{rel} :: {token}"));
            }
        }
    }
}

pub fn assert_scan_absent(scan: &ScanStats, what: &str, min_files: usize, min_bytes: usize) {
    assert!(
        scan.files > min_files,
        "non-vacuity: {what} scan covered only {} files",
        scan.files
    );
    assert!(
        scan.bytes > min_bytes,
        "non-vacuity: {what} scan read only {} bytes",
        scan.bytes
    );
    assert!(
        scan.hits.is_empty(),
        "{what} must still be absent; found: {}",
        scan.hits.join(" | ")
    );
}

pub const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];
