//! DESIGN-SYSTEM.md compliance guard.

use regex::Regex;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ACCENT_TOKENS: [&str; 7] = [
    "--id-accent", "--id-accent-hover", "--id-accent-light", "--id-accent-text",
    "--id-accent-soft", "--id-accent-glow", "--id-on-accent",
];
const RUNTIME_TOKENS: [&str; 1] = ["--id-paper-band"];

struct Patterns {
    token_decl: Regex,
    doc_token: Regex,
    focus_outline: Regex,
    css_comment: Regex,
    theme_id: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            token_decl: Regex::new(r"(?m)^\s*(--id-[a-z0-9-]+)\s*:")?,
            doc_token: Regex::new(r"`(--id-[a-z0-9-]+)`")?,
            focus_outline: Regex::new(r"(?is)\boutline\s*:[^;{}]*var\(\s*--id-focus\s*\)")?,
            css_comment: Regex::new(r"(?s)/\*.*?\*/")?,
            theme_id: Regex::new(r":root\s*\[\s*data-theme\s*=")?,
        })
    }
}

fn check_doc_token_parity(doc_text: &str, token_text: &str, patterns: &Patterns) -> Vec<String> {
    let mut documented = BTreeSet::new();
    for caps in patterns.doc_token.captures_iter(doc_text) {
        if let Some(token) = caps.get(1) {
            let value = token.as_str();
            if value != "--id-*" && !RUNTIME_TOKENS.contains(&value) {
                documented.insert(value.to_string());
            }
        }
    }
    let mut declared = BTreeSet::new();
    for caps in patterns.token_decl.captures_iter(token_text) {
        if let Some(token) = caps.get(1) {
            declared.insert(token.as_str().to_string());
        }
    }
    documented
        .difference(&declared)
        .map(|token| format!("D1 documented token not defined in identity-tokens.css: {token}"))
        .collect()
}

fn check_theme_accent_only(theme_files: &[PathBuf], patterns: &Patterns) -> Vec<String> {
    let mut failures = Vec::new();
    for path in theme_files {
        let Ok(text) = fs::read_to_string(path) else { continue };
        let mut overrides = BTreeSet::new();
        for caps in patterns.token_decl.captures_iter(&text) {
            if let Some(token) = caps.get(1) {
                overrides.insert(token.as_str().to_string());
            }
        }
        let forbidden: Vec<String> = overrides
            .into_iter()
            .filter(|token| !ACCENT_TOKENS.contains(&token.as_str()))
            .collect();
        for token in &forbidden {
            failures.push(format!("D2 {} overrides non-accent token {token}", path.file_name().and_then(|n| n.to_str()).unwrap_or("")));
        }
        if patterns.theme_id.is_match(&text) && !forbidden.is_empty() {
            failures.push(format!("D4 {} keys a non-accent identity override by theme id", path.file_name().and_then(|n| n.to_str()).unwrap_or("")));
        }
    }
    failures
}

fn walk(ui_root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk(ui_root, &path, files)?;
        } else if path.is_file() {
            let lower = path.to_string_lossy().to_lowercase();
            if !(lower.ends_with(".css") || lower.ends_with(".html") || lower.ends_with(".js")) {
                continue;
            }
            let parts: Vec<String> = path.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
            if parts.iter().any(|part| part == "vendor" || part == "tests") {
                continue;
            }
            files.push(path);
        }
    }
    Ok(())
}

fn check_focus_usage(ui_root: &Path, patterns: &Patterns) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut failures = Vec::new();
    let mut files = Vec::new();
    walk(ui_root, ui_root, &mut files)?;
    files.sort();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let clean = patterns.css_comment.replace_all(&text, "").to_string();
        for matched in patterns.focus_outline.find_iter(&clean) {
            let line = clean[..matched.start()].bytes().filter(|&b| b == b'\n').count() + 1;
            let relative = path.strip_prefix(ui_root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            failures.push(format!("D3 {relative}:{line} outline uses --id-focus"));
        }
    }
    Ok(failures)
}

const CLOUD_SHELL_LOCALES: [&str; 10] = [
    "en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN",
];
const CLOUD_SHELL_KEYS: [&str; 26] = [
    "cloud-skip-to-content", "cloud-navigation", "cloud-menu", "cloud-close-navigation",
    "cloud-rail-collapse", "cloud-rail-expand", "cloud-workspace-label", "cloud-workspace-default",
    "cloud-provider-label", "cloud-provider-default", "cloud-provider-shared", "cloud-provider-private",
    "cloud-provider-byok", "cloud-breadcrumb-label", "cloud-section-daily", "cloud-section-subscriptions",
    "cloud-section-account", "cloud-section-provider", "cloud-nav-loading", "cloud-nav-load-failed",
    "cloud-navigation-announcement", "cloud-context-updated", "cloud-page-announcement", "cloud-sign-out",
    "cloud-nav-alpha", "cloud-footer-docs",
];

fn check_cloud_shell(root: &Path) -> Vec<String> {
    let mut failures = Vec::new();
    let cloud = root.join("botui/ui/cloud");
    let required = [
        "css/cloud-shell.css",
        "css/cloud-shell/01_base.css",
        "css/cloud-shell/02_nav.css",
        "css/cloud-shell/03_context.css",
        "css/cloud-shell/04_responsive.css",
        "js/cloud-shell.js",
        "js/cloud-shell-context.js",
        "js/cloud-shell-nav.js",
        "partials/sidebar.html",
    ];
    for rel in required {
        if !cloud.join(rel).is_file() {
            failures.push(format!("C1 cloud shell file missing: {rel}"));
        }
    }
    if let Ok(entries) = fs::read_dir(&cloud) {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("html") {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("cloud page");
            let Ok(text) = fs::read_to_string(&path) else { continue };
            if !text.contains("/cloud/js/cloud-shell.js") {
                failures.push(format!("C2 {name} does not load the cloud shell bootstrap"));
            }
            if text.contains("mgmt-main") {
                for part in ["cloud-shell-context.js", "cloud-shell-nav.js"] {
                    if !text.contains(part) {
                        failures.push(format!("C2 {name} does not load {part}"));
                    }
                }
            }
        }
    }
    let Ok(hex) = Regex::new(r"#[0-9a-fA-F]{6}\b") else {
        return vec!["C0 cloud shell regex failed".to_string()];
    };
    if let Ok(entries) = fs::read_dir(cloud.join("css/cloud-shell")) {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("css") {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("cloud shell css");
            let Ok(text) = fs::read_to_string(&path) else { continue };
            if text.contains("http://") || text.contains("https://") {
                failures.push(format!("C3 {name} references an external asset"));
            }
            if hex.is_match(&text) {
                failures.push(format!("C3 {name} hardcodes a hex colour instead of an identity token"));
            }
            if !text.contains("var(--id-") {
                failures.push(format!("C3 {name} does not consume identity tokens"));
            }
        }
    }
    let shell_js = fs::read_to_string(cloud.join("js/cloud-shell.js")).unwrap_or_default();
    for needle in ["data-color-scheme", "gb-cloud-theme", "prefers-color-scheme", "cloud-shell.css"] {
        if !shell_js.contains(needle) {
            failures.push(format!("C4 cloud-shell.js missing {needle}"));
        }
    }
    let context_js = fs::read_to_string(cloud.join("js/cloud-shell-context.js")).unwrap_or_default();
    for needle in [
        "cloud-breadcrumb-label", "cloud-workspace-label", "cloud-provider-label",
        "data-cloud-primary", "aria-current", "gb:cloud-context-change",
    ] {
        if !context_js.contains(needle) {
            failures.push(format!("C5 cloud-shell-context.js missing {needle}"));
        }
    }
    for needle in ["gb-cloud-workspace", "gb-cloud-provider", "gb-cloud-section", "gb-cloud-rail-collapsed"] {
        if !shell_js.contains(needle) {
            failures.push(format!("C4 shell context storage key missing {needle}"));
        }
    }
    let nav_js = fs::read_to_string(cloud.join("js/cloud-shell-nav.js")).unwrap_or_default();
    for needle in [
        "cloud-skip-to-content", "aria-expanded", "Escape", "inert", "popstate",
        "pageshow", "aria-live", "cloud/partials/sidebar.html",
    ] {
        if !nav_js.contains(needle) {
            failures.push(format!("C6 cloud-shell-nav.js missing {needle}"));
        }
    }
    let sidebar = fs::read_to_string(cloud.join("partials/sidebar.html")).unwrap_or_default();
    if sidebar.contains("<script") {
        failures.push("C7 sidebar partial must not carry inline scripts".to_string());
    }
    for needle in [
        "id=\"sidebar-email\"", "id=\"sidebar-avatar\"", "id=\"sidebar-logout\"",
        "id=\"sidebar-signup\"", "id=\"nav-vouchers\"", "data-cloud-group=\"daily\"",
        "data-cloud-group=\"subscriptions\"", "data-cloud-group=\"account\"",
        "data-cloud-group=\"provider\"", "data-role-gated=\"provider\"",
    ] {
        if !sidebar.contains(needle) {
            failures.push(format!("C7 sidebar partial missing {needle}"));
        }
    }
    let responsive = fs::read_to_string(cloud.join("css/cloud-shell/04_responsive.css")).unwrap_or_default();
    if !responsive.contains("prefers-reduced-motion") || !responsive.contains("48rem") {
        failures.push("C8 responsive shell CSS missing reduced-motion or compact breakpoint".to_string());
    }
    for locale in CLOUD_SHELL_LOCALES {
        let path = root.join(format!("botlib/locales/{locale}/cloud.ftl"));
        let Ok(text) = fs::read_to_string(&path) else {
            failures.push(format!("C9 locale catalog missing: {locale}/cloud.ftl"));
            continue;
        };
        for key in CLOUD_SHELL_KEYS {
            let prefix = format!("{key} =");
            if !text.lines().any(|line| line.starts_with(prefix.as_str())) {
                failures.push(format!("C9 {locale}/cloud.ftl missing key {key}"));
            }
        }
    }
    failures
}

fn scan(root: &Path, patterns: &Patterns) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let ui = root.join("botui/ui");
    let doc = root.join("DESIGN-SYSTEM.md");
    let tokens = ui.join("suite/css/identity-tokens.css");
    let themes = ui.join("suite/public/themes");
    if !doc.is_file() || !tokens.is_file() || !themes.is_dir() {
        return Ok(vec!["D0 required design-system files are missing".to_string()]);
    }
    let mut failures = check_doc_token_parity(
        &fs::read_to_string(&doc)?,
        &fs::read_to_string(&tokens)?,
        patterns,
    );
    let mut theme_files: Vec<PathBuf> = fs::read_dir(&themes)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("css") && path.file_name().and_then(|n| n.to_str()) != Some("default.css"))
        .collect();
    theme_files.sort();
    if theme_files.is_empty() {
        failures.push("D0 no non-default theme files found (vacuous accent check)".to_string());
    }
    failures.extend(check_theme_accent_only(&theme_files, patterns));
    failures.extend(check_focus_usage(&ui, patterns)?);
    failures.extend(check_cloud_shell(root));
    Ok(failures)
}

fn self_test() -> Vec<String> {
    let mut failures = Vec::new();
    let Ok(patterns) = Patterns::new() else { return vec!["SELFTEST regex compile failed".to_string()] };
    let base = env::temp_dir().join(format!("gb-design-system-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    if fs::create_dir_all(&base).is_err() {
        return vec!["SELFTEST temp dir failed".to_string()];
    }
    let doc = base.join("DESIGN-SYSTEM.md");
    let tokens = base.join("identity-tokens.css");
    let theme = base.join("evil.css");
    let _ = fs::write(&doc, "Use `--id-paper` and `--id-accent`.\n");
    let _ = fs::write(&tokens, ":root {\n  --id-accent: #F28C28;\n}\n");
    if check_doc_token_parity(&fs::read_to_string(&doc).unwrap_or_default(), &fs::read_to_string(&tokens).unwrap_or_default(), &patterns).is_empty() {
        failures.push("SELFTEST D1 did not detect a documented-but-undefined token".to_string());
    }
    let _ = fs::write(&theme, ":root {\n  --id-paper: #fff;\n}\n");
    if check_theme_accent_only(&[theme.clone()], &patterns).is_empty() {
        failures.push("SELFTEST D2 did not detect a non-accent theme override".to_string());
    }
    let _ = fs::write(&theme, ":root[data-theme=\"evil\"] {\n  --id-ink: #000;\n}\n");
    if check_theme_accent_only(&[theme.clone()], &patterns).is_empty() {
        failures.push("SELFTEST D4 did not detect a theme-id-scoped override".to_string());
    }
    let ui = base.join("ui");
    let _ = fs::create_dir_all(&ui);
    let bad = ui.join("bad.css");
    let _ = fs::write(&bad, ".x { outline: 2px solid var(--id-focus); }\n");
    if check_focus_usage(&ui, &patterns).unwrap_or_default().is_empty() {
        failures.push("SELFTEST D3 did not detect --id-focus used as outline".to_string());
    }
    let _ = fs::remove_file(&bad);
    let _ = fs::write(ui.join("comment.css"), "/* Use box-shadow: var(--id-focus), NEVER outline: var(--id-focus). */\n");
    if !check_focus_usage(&ui, &patterns).unwrap_or_default().is_empty() {
        failures.push("SELFTEST D3 flagged a documentation comment".to_string());
    }
    let _ = fs::remove_dir_all(&base);
    failures
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let patterns = Patterns::new()?;
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg != "--self-test" && arg != "--strict") {
        return Ok(ExitCode::from(2));
    }
    let selftest = args.iter().any(|arg| arg == "--self-test");
    let (problems, label) = if selftest {
        (self_test(), "SELF-TEST")
    } else {
        (scan(&root, &patterns)?, "SCAN")
    };
    if problems.is_empty() {
        println!("[design-system] {label}: PASS (no problems)");
        Ok(ExitCode::SUCCESS)
    } else {
        println!("[design-system] {label}: FAIL ({} problem(s))", problems.len());
        for problem in problems.iter().take(200) {
            println!("  - {problem}");
        }
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("[design-system] {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_documented_token_missing_from_css() -> Result<(), regex::Error> {
        let patterns = Patterns::new()?;
        let found = check_doc_token_parity("`--id-paper`", ":root { --id-accent: red; }", &patterns);
        assert_eq!(found.len(), 1);
        Ok(())
    }
}
