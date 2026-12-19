use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

use super::common::{check, regex, repo_root};

pub struct NamingReport {
    pub rs_parts: Vec<PathBuf>,
    pub js_parts: Vec<PathBuf>,
    pub html_files: usize,
    pub missing: Vec<String>,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == "target" || name == ".git" || name == "node_modules" {
            continue;
        }
        let full = entry.path();
        let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
        if is_dir {
            walk(&full, out);
        } else {
            out.push(full);
        }
    }
}

fn is_part_rs(path: &Path) -> bool {
    // Ported Rust test modules under scripts/botcheck are fixtures, not shipped
    // partN.rs source slices; the naming rule guards product source only.
    if path.to_string_lossy().contains("scripts/botcheck/") {
        return false;
    }
    let pattern = regex(r"(^|/)part\d+\.rs$");
    pattern.is_match(&path.to_string_lossy())
}

fn is_js_slice(path: &Path) -> bool {
    let pattern = regex(r"\.p\d+\.js$");
    pattern.is_match(&path.to_string_lossy())
}

fn is_unexpected_missing(entry: &str) -> bool {
    let pattern = regex(r"cloud-auth\.js$");
    !pattern.is_match(entry)
}

fn login_cloud_fallback(ui: &Path, rel: &str) -> PathBuf {
    let local = ui.join("login").join(rel);
    if local.exists() {
        local
    } else {
        ui.join("cloud").join(rel)
    }
}

fn resolve_reference(ui: &Path, html: &Path, rel: &str) -> PathBuf {
    let target = ui.join(rel);
    if target.exists() {
        return target;
    }
    let html_path = html.to_string_lossy();
    let is_login = html_path.contains("/login/");
    let cloud_asset = rel.starts_with("js/") || rel.starts_with("css/");
    if is_login && cloud_asset {
        return login_cloud_fallback(ui, rel);
    }
    target
}

pub fn scan_naming(root: &Path) -> NamingReport {
    let mut files = Vec::new();
    walk(root, &mut files);
    let rs_parts: Vec<PathBuf> = files
        .iter()
        .filter(|path| is_part_rs(path))
        .cloned()
        .collect();
    let js_parts: Vec<PathBuf> = files
        .iter()
        .filter(|path| is_js_slice(path))
        .cloned()
        .collect();
    let ui = root.join("botui/ui");
    let reference = match Regex::new(r#"(?:src|href)="(/[^"]+\.(?:js|css))(?:\?[^"]*)?""#) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "invalid image reference regex: {error}");
            return NamingReport {
                rs_parts,
                js_parts,
                html_files: 0,
                missing: Vec::new(),
            };
        }
    };
    let mut html_files = 0;
    let mut missing = Vec::new();
    for file in &files {
        if !file.starts_with(&ui) || file.extension().and_then(|ext| ext.to_str()) != Some("html") {
            continue;
        }
        html_files += 1;
        let text = match fs::read_to_string(file) {
            Ok(text) => text,
            Err(_) => continue,
        };
        for caps in reference.captures_iter(&text) {
            let href = match caps.get(1) {
                Some(value) => value.as_str(),
                None => continue,
            };
            let rel = href.trim_start_matches('/');
            let target = resolve_reference(&ui, file, rel);
            if !target.exists() {
                missing.push(format!("{} -> {}", file.display(), href));
            }
        }
    }
    NamingReport {
        rs_parts,
        js_parts,
        html_files,
        missing,
    }
}

#[test]
fn naming_no_slice_files_and_local_references_resolve() {
    let root = repo_root();
    let report = scan_naming(&root);
    let rs_preview: Vec<String> = report
        .rs_parts
        .iter()
        .take(5)
        .map(|path| path.display().to_string())
        .collect();
    check(
        report.rs_parts.is_empty(),
        &format!("no partN.rs slices remain: {}", rs_preview.join(", ")),
    );
    let js_preview: Vec<String> = report
        .js_parts
        .iter()
        .take(5)
        .map(|path| path.display().to_string())
        .collect();
    check(
        report.js_parts.is_empty(),
        &format!("no *.pN.js slices remain: {}", js_preview.join(", ")),
    );
    let unexpected: Vec<&String> = report
        .missing
        .iter()
        .filter(|entry| is_unexpected_missing(entry))
        .collect();
    let preview: Vec<String> = unexpected.iter().take(5).map(|entry| (*entry).clone()).collect();
    check(
        unexpected.is_empty(),
        &format!(
            "every local script/style reference resolves: {}",
            preview.join("; ")
        ),
    );
    check(report.html_files > 0, "scanned at least one botui HTML file");
}

#[test]
fn naming_rules_match_slice_and_cloud_auth_exceptions() {
    check(is_part_rs(Path::new("/x/part12.rs")), "partN.rs matched");
    check(!is_part_rs(Path::new("/x/part12.rs.bak")), "partN.rs suffix is strict");
    check(is_js_slice(Path::new("/x/foo.p3.js")), "*.pN.js matched");
    check(!is_js_slice(Path::new("/x/foo.js")), "plain js is allowed");
    check(
        !is_unexpected_missing("/suite/login/index.html -> /js/cloud-auth.js"),
        "cloud-auth.js remains the single allowed missing reference",
    );
    check(
        is_unexpected_missing("/suite/login/index.html -> /js/app.js"),
        "other missing login assets fail",
    );
    let ui = PathBuf::from("/tmp/nonexistent-ui-for-naming-rule");
    let fallback = login_cloud_fallback(&ui, "js/app.js");
    check(
        fallback.ends_with("cloud/js/app.js"),
        "login js/css references fall back to cloud bundle",
    );
}
