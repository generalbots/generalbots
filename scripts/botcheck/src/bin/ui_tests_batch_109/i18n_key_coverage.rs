use super::support::{repo_root, require_text, span};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 8] = ["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const ISSUE_KEYS: [&str; 71] = [
    "about-dependency-tree-missing",
    "app-events-desc", "app-events-name", "app-notepad-desc", "app-notepad-name",
    "app-preview-desc", "app-preview-name",
    "billing-col-due", "billing-col-number", "billing-export",
    "billing-filter-all", "billing-filter-cancelled", "billing-filter-draft",
    "billing-filter-overdue", "billing-filter-paid", "billing-filter-sent",
    "billing-period-all", "billing-period-month", "billing-period-quarter",
    "billing-period-year",
    "chat-confirm-title", "chat-confirm-unavailable", "chat-copy", "chat-delete",
    "chat-delete-message-confirm", "chat-delete-title", "chat-edit",
    "chat-edit-unavailable", "chat-message-actions", "chat-regenerate",
    "chat-regenerate-no-source", "chat-regenerate-unavailable",
    "chat-voice-capture-silent", "chat-voice-duplex-audio",
    "chat-voice-duplex-closed", "chat-voice-duplex-connect",
    "chat-voice-duplex-connected", "chat-voice-duplex-disabled",
    "chat-voice-duplex-error", "chat-voice-duplex-fallback", "chat-voice-duplex-live",
    "chat-voice-duplex-lost", "chat-voice-duplex-timeout",
    "chat-voice-duplex-unavailable", "chat-voice-mic-failed", "chat-web-title",
    "collab-typing-many", "collab-typing-one", "collab-typing-two",
    "palette-kind-tour", "palette-show-tour", "palette-show-tour-hint",
    "sidebar-app-hide", "sidebar-apps-count-off", "sidebar-apps-empty",
    "sidebar-apps-manage", "sidebar-apps-manage-all", "sidebar-apps-manage-close",
    "sidebar-apps-manage-empty", "sidebar-apps-manage-summary", "sidebar-apps-none",
    "timer-time-up", "toast-open",
    "voice-mode-connecting", "voice-mode-fallback-idle",
    "voice-mode-fallback-listening", "voice-mode-fallback-speaking",
    "voice-mode-fallback-thinking", "voice-mode-live-listening",
    "voice-mode-live-ready", "voice-mode-live-speaking",
];

const KNOWN_MISSING_KEYS: [&str; 58] = [
    "docs-find-no-change",
    "docs-find-position",
    "docs-untitled",
    "editor-shared-leave-recovery",
    "events-clear-mark",
    "events-mark-evicted",
    "events-mark-hidden",
    "events-mark-review",
    "events-marked",
    "events-return-to-mark",
    "events-reveal-mark",
    "goals-followup-unverifiable",
    "project-intake-summary",
    "projector-input-destination",
    "slides-ai-failed",
    "slides-ai-generating",
    "slides-ai-prompt-required",
    "slides-drive-empty",
    "slides-drive-file-meta",
    "slides-drive-loading",
    "slides-file-actions-menu",
    "slides-file-last-opened-unknown",
    "slides-file-meta",
    "slides-files-actions",
    "slides-files-browse",
    "slides-files-empty",
    "slides-files-empty-recent",
    "slides-files-new",
    "slides-files-permission",
    "slides-files-read-failure",
    "slides-files-search-empty",
    "slides-files-search-label",
    "slides-files-search-placeholder",
    "slides-files-unavailable",
    "slides-filmstrip-save-order",
    "slides-input-destination",
    "slides-masters-layout-gallery",
    "slides-masters-layout-usage",
    "slides-masters-theme-preview",
    "slides-masters-theme-sample-body",
    "slides-masters-theme-sample-title",
    "slides-masters-theme-usage",
    "slides-om-local-more",
    "slides-om-local-object-name",
    "slides-om-local-only-objects",
    "slides-open-device",
    "slides-open-drive",
    "slides-open-recent",
    "slides-presenter-view",
    "slides-zoom-reset",
    "vibe-graph-outline-nodes",
    "vibe-graph-outline-other",
    "vibe-limit-cost",
    "vibe-limit-timeout",
    "vibe-limits-save",
    "vibe-limits-save-failed",
    "vibe-limits-saved",
    "vibe-runtime-limits",
];

const DATA_I18N_RE: &str = r#"data-i18n(?:-[a-z-]+)?=\s*["']([^"']+)["']"#;
const CALL_RE: &str =
    r#"\b(?:gbT|gbChatText|gbTOr|tOr|i18n\.t|t|tr)\(\s*["']([a-z0-9][a-z0-9._-]*)["']"#;
const DICT_ENTRY_RE: &str =
    r#"(?:["']([A-Za-z0-9_.-]+)["']|\b([A-Za-z_][A-Za-z0-9_.-]*))\s*:\s*["'`]"#;
const FTL_KEY_RE: &str = r"^([A-Za-z0-9_.-]+)\s*=\s*(.*)$";
const VALID_KEY_RE: &str = r"^[a-z0-9]+(-[a-z0-9]+)*$";

fn compile(pattern: &str, label: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            std::process::abort();
        }
    }
}

fn text_of(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

fn relative_slash(base: &Path, path: &Path) -> String {
    match path.strip_prefix(base) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

fn collect_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "read_dir {}: {error}", dir.display());
            return;
        }
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| match entry {
            Ok(item) => Some(item.path()),
            Err(_) => None,
        })
        .collect();
    paths.sort();
    for full in paths {
        if full.is_dir() {
            let name = match full.file_name() {
                Some(value) => value.to_string_lossy().to_string(),
                None => String::new(),
            };
            if name != "vendor" {
                collect_sources(&full, out);
            }
        } else if let Some(name) = full.file_name().and_then(|n| n.to_str()) {
            if name.ends_with(".js") || name.ends_with(".html") {
                out.push(full);
            }
        }
    }
}

fn local_keys(scope: &str, suite_dir: &Path, dict_rx: &Regex) -> BTreeSet<String> {
    let base = if scope.is_empty() {
        suite_dir.to_path_buf()
    } else {
        suite_dir.join(scope)
    };
    let mut keys = BTreeSet::new();
    if !base.exists() {
        return keys;
    }
    let mut files = Vec::new();
    collect_sources(&base, &mut files);
    for file in files {
        let text = text_of(&file);
        for captures in dict_rx.captures_iter(&text) {
            if let Some(value) = captures.get(1).or_else(|| captures.get(2)) {
                keys.insert(value.as_str().to_string());
            }
        }
    }
    keys
}

fn catalogue(locales_dir: &Path, locale: &str, ftl_rx: &Regex) -> BTreeSet<String> {
    let dir = locales_dir.join(locale);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "read_dir {}: {error}", dir.display());
            return BTreeSet::new();
        }
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| match entry {
            Ok(item) => item
                .file_name()
                .into_string()
                .ok()
                .filter(|name| name.ends_with(".ftl")),
            Err(_) => None,
        })
        .collect();
    names.sort();
    let mut keys = BTreeSet::new();
    for name in names {
        let text = text_of(&dir.join(&name));
        for line in text.lines() {
            if let Some(captures) = ftl_rx.captures(line) {
                if let Some(value) = captures.get(1) {
                    keys.insert(value.as_str().to_string());
                }
            }
        }
    }
    keys
}

struct UsedKeys {
    used: BTreeMap<String, BTreeSet<String>>,
    data_count: usize,
    call_count: usize,
}

fn used_keys(
    files: &[PathBuf],
    suite_dir: &Path,
    valid_rx: &Regex,
    data_rx: &Regex,
    call_rx: &Regex,
) -> UsedKeys {
    let mut scanned = UsedKeys {
        used: BTreeMap::new(),
        data_count: 0,
        call_count: 0,
    };
    for file in files {
        let text = text_of(file);
        let rel = relative_slash(suite_dir, file);
        for captures in data_rx.captures_iter(&text) {
            if let Some(value) = captures.get(1) {
                let key = value.as_str();
                if valid_rx.is_match(key) {
                    scanned
                        .used
                        .entry(key.to_string())
                        .or_default()
                        .insert(rel.clone());
                }
                scanned.data_count += 1;
            }
        }
        for captures in call_rx.captures_iter(&text) {
            if let Some(value) = captures.get(1) {
                let key = value.as_str();
                if valid_rx.is_match(key) {
                    scanned
                        .used
                        .entry(key.to_string())
                        .or_default()
                        .insert(rel.clone());
                }
                scanned.call_count += 1;
            }
        }
    }
    scanned
}

fn scope_of(rel: &str) -> String {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.len() > 1 {
        parts[0].to_string()
    } else {
        String::new()
    }
}

#[test]
fn every_data_i18n_key_and_call_resolves_in_english_catalogue() {
    let root = repo_root();
    let suite_dir = root.join("botui/ui/suite");
    let locales_dir = root.join("botlib/locales");
    let mut files = Vec::new();
    collect_sources(&suite_dir, &mut files);
    assert!(
        files.len() > 100,
        "non-vacuity: expected >100 suite sources, found {}",
        files.len()
    );

    let valid_rx = compile(VALID_KEY_RE, "valid key");
    let data_rx = compile(DATA_I18N_RE, "data-i18n");
    let call_rx = compile(CALL_RE, "translation call");
    let scanned = used_keys(&files, &suite_dir, &valid_rx, &data_rx, &call_rx);
    assert!(
        scanned.data_count > 500,
        "non-vacuity: expected >500 data-i18n attributes, found {}",
        scanned.data_count
    );
    assert!(
        scanned.call_count > 500,
        "non-vacuity: expected >500 translation calls, found {}",
        scanned.call_count
    );
    assert!(
        scanned.used.len() > 1000,
        "non-vacuity: expected >1000 distinct keys, found {}",
        scanned.used.len()
    );

    let ftl_rx = compile(FTL_KEY_RE, "ftl key");
    let english = catalogue(&locales_dir, "en", &ftl_rx);
    assert!(
        english.len() > 1000,
        "non-vacuity: English catalogue has {} keys",
        english.len()
    );

    let dict_rx = compile(DICT_ENTRY_RE, "dictionary entry");
    let mut locals: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut checked = 0usize;
    let mut missing: Vec<String> = Vec::new();
    for (key, files_for_key) in &scanned.used {
        if key.ends_with('-') {
            continue;
        }
        let only_tests = files_for_key
            .iter()
            .all(|file| file.split('/').next() == Some("tests"));
        if only_tests {
            continue;
        }
        let all_local = files_for_key.iter().all(|file| {
            let scope = scope_of(file);
            if !locals.contains_key(&scope) {
                let keys = local_keys(&scope, &suite_dir, &dict_rx);
                locals.insert(scope.clone(), keys);
            }
            match locals.get(&scope) {
                Some(keys) => keys.contains(key),
                None => false,
            }
        });
        if all_local {
            continue;
        }
        checked += 1;
        if !english.contains(key) {
            let first = match files_for_key.iter().next() {
                Some(value) => value.as_str(),
                None => "",
            };
            missing.push(format!("{key} ({first})"));
        }
    }
    assert!(
        checked > 1000,
        "non-vacuity: expected >1000 keys checked against catalogue, found {checked}"
    );
    let known: HashSet<&str> = KNOWN_MISSING_KEYS.iter().copied().collect();
    assert_eq!(
        known.len(),
        KNOWN_MISSING_KEYS.len(),
        "known missing-key baseline has no duplicates"
    );
    missing.sort();
    let new_missing: Vec<&String> = missing
        .iter()
        .filter(|entry| {
            let key = match entry.find(" (") {
                Some(at) => &entry[..at],
                None => entry.as_str(),
            };
            !known.contains(key)
        })
        .collect();
    assert!(
        new_missing.is_empty(),
        "new suite keys absent from English catalogue ({checked} checked):\n  {}",
        new_missing
            .iter()
            .map(|entry| entry.as_str())
            .collect::<Vec<&str>>()
            .join("\n  ")
    );
}

#[test]
fn every_fixed_key_is_authored_in_all_eight_locale_catalogues() {
    assert_eq!(LOCALES.len(), 8, "all eight locales must be checked");
    assert!(ISSUE_KEYS.len() > 30, "full #2921 key set must be pinned");
    let unique: HashSet<&str> = ISSUE_KEYS.iter().copied().collect();
    assert_eq!(unique.len(), ISSUE_KEYS.len(), "pinned key list has no duplicates");

    let locales_dir = repo_root().join("botlib/locales");
    let ftl_rx = compile(FTL_KEY_RE, "ftl key");
    let mut catalogs: Vec<(String, BTreeSet<String>)> = Vec::new();
    for locale in LOCALES {
        let cat = catalogue(&locales_dir, locale, &ftl_rx);
        assert!(
            cat.len() > 1000,
            "non-vacuity: {locale} catalogue has {} keys",
            cat.len()
        );
        catalogs.push((locale.to_string(), cat));
    }

    let mut missing = Vec::new();
    for key in ISSUE_KEYS {
        for (locale, cat) in &catalogs {
            if !cat.contains(key) {
                missing.push(format!("{locale}: {key}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "#2921 keys missing from locale catalogues ({} keys x {} locales):\n  {}",
        ISSUE_KEYS.len(),
        LOCALES.len(),
        missing.join("\n  ")
    );
}

#[test]
fn failed_product_boot_discards_unversioned_translation_cache() {
    let src = super::support::suite("js/i18n.js");
    let block = span(
        &src,
        "let productVersion = null;",
        "const response = await fetch(\"/api/i18n/locales\")",
        "i18n product boot block",
    );
    require_text(&block, "if (productVersion)", "versioned path");
    require_text(&block, "cacheBuild = productVersion;", "versioned cache key");
    require_text(&block, "clearCache();", "stale dev cache invalidated");
    require_text(&block, "cacheBuild = \"dev\";", "offline fallback key");
    require_text(&src, "const CACHE_TTL_MS = 3600000;", "one-hour cache TTL");
    require_text(&src, "if (age < CACHE_TTL_MS)", "cached translation read");
}
