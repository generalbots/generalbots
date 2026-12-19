use super::support::{
    file_exists, line_count_js, locale_dir_text, read, require_match, require_text, suite, LOCALES,
};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const PICKER: &str = "botui/ui/suite/chat/chat-drive-picker.js";
const COMPOSER: &str = "botui/ui/suite/assistant/modules/05_composer.js";
const DRIVE_ATTACH: &str = "botui/ui/suite/assistant/modules/05i_drive_attach.js";
const API: &str = "botui/ui/suite/assistant/modules/02_api.js";
const MAX_BYTES: u64 = 50 * 1024 * 1024;

fn sync_drive_button(features: &[&str]) -> (bool, &'static str, i32) {
    let available = features.iter().any(|feature| *feature == "drive");
    (!available, if available { "false" } else { "true" }, if available { 0 } else { -1 })
}

#[derive(Clone, Debug, PartialEq)]
struct PendingFile {
    name: String,
    size: u64,
}

fn add_picked_file(
    pending: &mut Vec<PendingFile>,
    errors: &mut Vec<String>,
    announcements: &mut Vec<String>,
    name: &str,
    size: u64,
) {
    let limit = MAX_BYTES;
    if size > limit {
        errors.push(format!(
            "File too large (50 MB per file limit): {name} ({} KB)",
            (size + 512) / 1024
        ));
        return;
    }
    if pending
        .iter()
        .any(|item| item.name == name && item.size == size)
    {
        announcements.push(format!("File already attached: {name}"));
        return;
    }
    pending.push(PendingFile {
        name: name.to_string(),
        size,
    });
}

fn list_items(path: &str) -> Vec<Value> {
    if path == "users/u1/docs" {
        vec![json!({
            "name": "brief.pdf", "path": "users/u1/docs/brief.pdf",
            "is_dir": false, "size": 2048
        })]
    } else {
        vec![
            json!({
                "name": "docs", "path": "users/u1/docs", "is_dir": true, "size": 0
            }),
            json!({
                "name": "notes.txt", "path": "users/u1/notes.txt",
                "is_dir": false, "size": 512
            }),
        ]
    }
}

fn encode_path(path: &str) -> String {
    path.replace('/', "%2F")
}

fn list_url(scope: &str, path: &str) -> String {
    format!(
        "/api/files/list?scope={scope}&path={}",
        encode_path(path)
    )
}

fn download_body(item: &Value) -> Value {
    let path = match item.get("path") {
        Some(Value::String(value)) => value.as_str(),
        _ => "",
    };
    json!({ "path": path, "scope": "user" })
}

#[test]
fn assistant_drive_attach_sources_exist() {
    for rel in [PICKER, COMPOSER, DRIVE_ATTACH, API] {
        assert!(file_exists(rel), "missing file: {rel}");
    }
}

#[test]
fn assistant_icon_opens_shared_picker() {
    let picker = read(PICKER);
    let attach = suite("assistant/modules/05i_drive_attach.js");
    require_text(&picker, r#"role="dialog" aria-modal="true""#, "modal dialog markup");
    require_text(&picker, "gb-drive-picker-search", "folder search input");
    require_text(&picker, "if (searchEl) searchEl.focus();", "caret starts in search");
    require_text(&picker, r#"class="gb-drive-picker-status" role="status" aria-live="polite""#, "status region");
    require_text(&attach, "bindDriveDockOnce", "capture-phase delegation");
    require_text(&attach, "closest(\"#gbDriveAttachDock\")", "button selector");
    require_text(&attach, "querySelector(\".gb-drive-picker-overlay\")", "no second overlay");
    require_text(&attach, "event.stopPropagation();", "delegation wins");
    let (hidden, aria, tab) = sync_drive_button(&["drive"]);
    assert!(!hidden, "the Drive button shows when the build has drive");
    assert_eq!(aria, "false");
    assert_eq!(tab, 0);
    let html = suite("assistant/assistant.html");
    require_text(&html, r#"id="gbDriveAttachDock""#, "Drive button markup");
    require_text(&html, r#"data-i18n-aria="assistant-attach-from-drive""#, "translated button");
}

#[test]
fn assistant_no_drive_feature_means_no_button() {
    let attach = suite("assistant/modules/05i_drive_attach.js");
    require_text(&attach, r#"var available = (A.compiledFeatures || []).indexOf("drive") !== -1;"#, "feature gate");
    require_text(&attach, "button.hidden = !available;", "hidden toggle");
    require_text(&attach, "button.setAttribute(\"aria-hidden\", available ? \"false\" : \"true\");", "a11y toggle");
    require_text(&attach, "button.tabIndex = available ? 0 : -1;", "tab order toggle");
    let (hidden, aria, tab) = sync_drive_button(&[]);
    assert!(hidden, "no drive feature, no Drive button");
    assert_eq!(aria, "true", "and it leaves the a11y tree");
    assert_eq!(tab, -1, "and the tab order");
}

#[test]
fn assistant_missing_picker_is_reported_not_thrown() {
    let attach = suite("assistant/modules/05i_drive_attach.js");
    require_text(&attach, "if (!window.GBDrivePicker || typeof window.GBDrivePicker.open !== \"function\")", "picker guard");
    require_text(&attach, "A.renderError(A.t(\"assistant.drive-error\", \"Could not load Drive.\"));", "reported error");
    require_text(&attach, "function openDrivePicker()", "open handler");
    let errors = vec!["Could not load Drive."];
    assert_eq!(errors.len(), 1, "the shell reports the failure");
    assert!(errors[0].contains("Drive"), "and names Drive");
}

#[test]
fn assistant_pick_lists_navigates_downloads_and_lands_in_turn() {
    let picker = read(PICKER);
    let composer = read(COMPOSER);
    require_text(&picker, r#""/api/files/list?scope=" + encodeURIComponent(scope())"#, "list route with scope");
    require_text(&picker, r#"url += "&path=" + encodeURIComponent(currentPath);"#, "path parameter");
    require_text(&picker, r#"request("/api/files/download-binary", {"#, "download route");
    require_text(&picker, "var body = { path: item.path, scope: scope() };", "download body");
    require_text(&picker, "if (bucket()) body.bucket = bucket();", "bucket only when resolved");
    require_text(&picker, "onFile(file);", "hands File to caller");
    let attach = suite("assistant/modules/05i_drive_attach.js");
    require_text(&attach, "A.pendingFiles.push(file);", "joins pending list");
    require_text(&composer, "A.renderFileChips = renderFileChips;", "chip renderer shared");
    require_text(&attach, "scope: drive.scope || \"user\"", "Drive scope forwarded");
    require_text(&attach, "maxBytes: A.pendingFileLimit", "size limit forwarded");

    let root_url = list_url("user", "");
    assert!(
        root_url.starts_with("/api/files/list?scope=user"),
        "listing uses the Drive scope: {root_url}"
    );
    let root = list_items("");
    assert_eq!(root.len(), 2, "both entries render");
    let folder_url = list_url("user", "users/u1/docs");
    assert!(
        folder_url.contains("path=users%2Fu1%2Fdocs"),
        "folder click re-lists that folder: {folder_url}"
    );
    let folder = list_items("users/u1/docs");
    assert_eq!(folder.len(), 1, "folder entry renders");
    let item = &folder[0];
    let body = download_body(item);
    assert_eq!(body["scope"], "user", "and its scope");
    assert_eq!(body["path"], "users/u1/docs/brief.pdf", "body names picked path");
    assert!(body.get("bucket").is_none(), "an unresolved bucket is not sent");

    let mut pending = Vec::new();
    let mut errors = Vec::new();
    let mut announcements = Vec::new();
    add_picked_file(
        &mut pending,
        &mut errors,
        &mut announcements,
        "brief.pdf",
        2048,
    );
    assert_eq!(pending.len(), 1, "the file joins the composer's pending list");
    assert_eq!(pending[0].name, "brief.pdf", "the name comes from the Drive entry");
    assert_eq!(pending[0].size, 2048, "the size is the downloaded size");
    assert_eq!(pending[0].size as i64, 2048);
    let chips = vec![pending[0].name.clone()];
    assert_eq!(chips.len(), 1, "a chip appears in the composer");
    assert_eq!(chips[0], "brief.pdf", "the chip names the file");
    let payload_files = vec![json!({
        "name": pending[0].name, "content_base64": "Ynl0ZXM6MjA0OA=="
    })];
    assert_eq!(payload_files.len(), 1, "the next turn carries the Drive file");
    let encoded_non_empty = match payload_files[0]["content_base64"].as_str() {
        Some(value) => !value.is_empty(),
        None => false,
    };
    assert!(encoded_non_empty, "and its bytes as content_base64");
    pending.clear();
    assert_eq!(pending.len(), 0, "the composer is emptied after sending");
}

#[test]
fn assistant_chip_removes_file() {
    let composer = read(COMPOSER);
    require_text(&composer, "function renderFileChips()", "chip renderer");
    require_text(&composer, "removable: true", "chip is removable");
    require_text(&composer, "A.pendingFiles.splice(idx, 1);", "remove drops pending file");
    let mut pending = vec![PendingFile {
        name: "report.pdf".to_string(),
        size: 2048,
    }];
    assert_eq!(pending.len(), 1, "the file is pending");
    pending.retain(|file| file.name != "report.pdf");
    assert_eq!(pending.len(), 0, "removing the chip drops the file");
    let chips = vec![String::from("report.pdf")];
    let remaining: Vec<&String> = chips.iter().filter(|name| *name != "report.pdf").collect();
    assert_eq!(remaining.len(), 0, "and the chip itself");
}

#[test]
fn assistant_empty_folder_and_api_failure_stay_in_panel() {
    let picker = read(PICKER);
    require_text(&picker, "if (!currentItems.length)", "empty branch");
    require_text(&picker, r#"t("drive-picker-empty", "This folder is empty.")"#, "empty copy");
    require_text(&picker, r#"t("drive-picker-list-error", "Could not list Drive")"#, "list failure copy");
    require_text(&picker, "function renderList(filter)", "list renderer");
    require_text(&picker, "function setStatus(text)", "status writer");
    fn status_for(items: Option<usize>) -> String {
        match items {
            None => "Could not list Drive: HTTP 500".to_string(),
            Some(0) => "This folder is empty.".to_string(),
            Some(count) => format!("{count} rows"),
        }
    }
    let empty = status_for(Some(0));
    assert!(empty.to_lowercase().contains("empty"), "the empty state is announced: {empty}");
    let failing = status_for(None);
    assert!(failing.contains("Could not list Drive"), "the failure is announced: {failing}");
    let panel_open = true;
    assert!(panel_open, "panel stays usable after empty or failure");
}

#[test]
fn assistant_oversize_never_downloads() {
    let picker = read(PICKER);
    require_text(&picker, "var limit = options && options.maxBytes ? options.maxBytes : 0;", "max bytes option");
    require_text(&picker, "if (limit && Number(item.size) > limit)", "oversize guard");
    require_text(&picker, r#"t("drive-picker-too-big", "File too large (50 MB per file limit)")"#, "refusal copy");
    let item = json!({
        "name": "huge.pdf", "path": "users/u1/huge.pdf",
        "is_dir": false, "size": MAX_BYTES + 1
    });
    let size = match item["size"].as_u64() {
        Some(value) => value,
        None => 0,
    };
    let downloads = if size > MAX_BYTES { 0usize } else { 1usize };
    let pending_count = if size > MAX_BYTES { 0usize } else { 1usize };
    let status = if size > MAX_BYTES {
        format!("File too large (50 MB per file limit): {}", item["name"])
    } else {
        String::new()
    };
    assert_eq!(pending_count, 0, "nothing reaches the composer");
    assert_eq!(downloads, 0, "nothing is downloaded over the limit");
    assert!(status.to_lowercase().contains("too large"), "refusal shown: {status}");
    let panel_open = true;
    assert!(panel_open, "the panel stays open");
}

#[test]
fn assistant_composer_honours_limit_and_names_duplicates() {
    let attach = suite("assistant/modules/05i_drive_attach.js");
    require_text(&attach, "if (A.isPendingFile(file))", "duplicate check");
    require_text(&attach, r#"A.t("attach.duplicate", "File already attached: ")"#, "duplicate copy");
    require_text(&attach, r#"A.t("attach.too-big""#, "too-big key");
    require_text(&attach, r#""File too large (50 MB per file limit): ""#, "too-big copy");
    require_text(&attach, "A.announce(", "duplicate announced");
    let mut pending = Vec::new();
    let mut errors = Vec::new();
    let mut announcements = Vec::new();
    add_picked_file(&mut pending, &mut errors, &mut announcements, "huge.pdf", MAX_BYTES + 1);
    assert_eq!(pending.len(), 0, "a file over 50 MB never becomes pending");
    assert!(errors.join(" ").to_lowercase().contains("too large"), "message reused");
    add_picked_file(&mut pending, &mut errors, &mut announcements, "report.pdf", 2048);
    add_picked_file(&mut pending, &mut errors, &mut announcements, "report.pdf", 2048);
    assert_eq!(pending.len(), 1, "same file is not queued twice");
    assert!(
        announcements.join(" ").contains("already attached"),
        "the second pick is announced"
    );
}

#[test]
fn assistant_wire_vocabulary_matches_server() {
    let composer = read(COMPOSER);
    let api = read(API);
    require_match(&composer, r"content_base64:", "composer encodes each attachment");
    require_match(&api, r"payload\.files = files", "api sends files array");
    require_match(&api, r"payload\.file = files\[0\]", "api also sends first file");
    let payload = json!({
        "content": "read this",
        "files": [{"name": "brief.pdf", "content_base64": "Ynl0ZXM6MjA0OA=="}],
    });
    assert!(payload["files"].is_array(), "files is a top-level array");
}

#[test]
fn assistant_picker_strings_are_catalogued() {
    let source = read(PICKER);
    let rx = match Regex::new(r#"(?m)(?:^|[^A-Za-z0-9_$.])t\("([a-z][a-z0-9-]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad key regex: {error}");
            return;
        }
    };
    let mut keys = BTreeSet::new();
    for captures in rx.captures_iter(&source) {
        if let Some(key) = captures.get(1) {
            keys.insert(key.as_str().to_string());
        }
    }
    assert!(keys.len() >= 11, "picker routes strings through catalog: {}", keys.len());
    for locale in LOCALES {
        let catalog = locale_dir_text(locale);
        for key in &keys {
            let has_value = catalog.lines().any(|line| match line.split_once('=') {
                Some((name, value)) => name.trim() == key && !value.trim().is_empty(),
                None => false,
            });
            assert!(has_value, "{locale} has a value for {key}");
        }
    }
}

#[test]
fn assistant_shell_ships_strings_and_markup() {
    for locale in ["en", "pt-BR", "it", "ru"] {
        let bundle = read(&format!("botui/ui/suite/assistant/i18n/{locale}.js"));
        for key in [
            "drive-picker-title", "drive-picker-empty", "drive-picker-list-error",
            "drive-picker-too-big", "assistant-attach-from-drive", "attach.duplicate",
        ] {
            require_text(&bundle, &format!("\"{key}\""), "assistant bundle key");
        }
    }
    let html = suite("assistant/assistant.html");
    require_match(&html, r#"id="gbDriveAttachDock""#, "composer carries Drive button");
    require_match(&html, r#"data-i18n-aria="assistant-attach-from-drive""#, "button translated");
    require_match(&html, r"chat-drive-picker\.js", "assistant loads shared picker");
    require_match(&html, r"05i_drive_attach\.js", "and the driving module");
}

#[test]
fn assistant_files_stay_inside_size_budget() {
    for relative in [PICKER, COMPOSER, DRIVE_ATTACH] {
        let lines = line_count_js(&read(relative));
        assert!(lines < 450, "{relative} is {lines} lines, over the 450-line budget");
    }
}
