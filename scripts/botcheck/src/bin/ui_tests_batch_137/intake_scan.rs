//! Rust port of botui/ui/suite/tests/webtest-ui-intake/10_scan.js.
//! Scans the shipped drive/manifest/service-worker/shell sources with
//! std/regex/serde_json only; no Node or Python process is spawned.

use super::support::{
    count_regex, exists, find_index, ftl_has_key, line_of, quoted, require_match, rust_mentions,
    suite, repo_root,
};
use super::intake_metrics::{
    ButtonsMetric, ChatReferenceMetric, DriveMetric, EventsMetric, I18nMetric, ManifestMetric,
    Metrics, ServerRoutesMetric, ServiceWorkerMetric, SharePageMetric, ShellMetric,
};
use regex::Regex;
use serde_json::Value;

pub const INTAKE_KEYS: &[&str] = &[
    "drive-upload",
    "drive-take-photo",
    "drive-upload-folder",
    "drive-folder-unsupported",
    "drive-camera-permission-title",
    "drive-camera-permission-explainer",
];

pub const LOCALES: &[&str] = &[
    "en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

struct DriveInput {
    id: Option<String>,
    accept: Option<String>,
    capture: Option<String>,
    webkitdirectory: Option<String>,
    directory: Option<String>,
    line: usize,
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let valued = format!(
        r#"\b{}\s*=\s*"([^"]*)""#,
        Regex::escape(name)
    );
    let rx = match Regex::new(&valued) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad attribute regex {valued}: {error}");
            return None;
        }
    };
    if let Some(value) = rx.captures(tag).and_then(|caps| caps.get(1)) {
        return Some(value.as_str().to_string());
    }
    let bare = format!(r"\b{}\b", Regex::escape(name));
    let bare_rx = match Regex::new(&bare) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad bare regex {bare}: {error}");
            return None;
        }
    };
    if bare_rx.is_match(tag) {
        return Some(String::new());
    }
    None
}

fn present_ids(html: &str, ids: &[&str]) -> Vec<String> {
    ids.iter()
        .filter(|id| html.contains(&format!("id=\"{id}\"")))
        .map(|id| (*id).to_string())
        .collect()
}

fn input_by_id<'a>(inputs: &'a [DriveInput], id: &str) -> Option<&'a DriveInput> {
    inputs
        .iter()
        .find(|entry| entry.id.as_deref() == Some(id))
}

fn json_string(value: Option<&Value>) -> String {
    match value.and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

fn string_at(value: &Value, key: &str) -> String {
    json_string(value.get(key))
}

fn bool_present(value: &Value, key: &str) -> bool {
    match value.get(key) {
        Some(inner) => !inner.is_null(),
        None => false,
    }
}

pub fn scan() -> Metrics {
    let html = suite("drive/drive.html");
    let mut inputs = Vec::new();
    let input_rx = match Regex::new(r"<input\b[^>]*>") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad input regex: {error}");
            return Metrics::default();
        }
    };
    for tag_match in input_rx.find_iter(&html) {
        let tag = tag_match.as_str();
        if attribute(tag, "type").as_deref() != Some("file") {
            continue;
        }
        inputs.push(DriveInput {
            id: attribute(tag, "id"),
            accept: attribute(tag, "accept"),
            capture: attribute(tag, "capture"),
            webkitdirectory: attribute(tag, "webkitdirectory"),
            directory: attribute(tag, "directory"),
            line: line_of(&html, tag_match.start()),
        });
    }
    let general = input_by_id(&inputs, "file-input");
    let camera = input_by_id(&inputs, "camera-input");
    let folder = input_by_id(&inputs, "folder-input");
    let file_accept_entries = match general.and_then(|entry| entry.accept.as_deref()) {
        Some(accept) => accept.split(',').count(),
        None => 1,
    };
    let drive = DriveMetric {
        file_inputs: inputs.len(),
        ids: inputs
            .iter()
            .map(|entry| match &entry.id {
                Some(id) => id.clone(),
                None => String::new(),
            })
            .collect(),
        with_accept: inputs.iter().filter(|entry| entry.accept.is_some()).count(),
        with_capture: inputs.iter().filter(|entry| entry.capture.is_some()).count(),
        with_webkitdirectory: inputs
            .iter()
            .filter(|entry| entry.webkitdirectory.is_some())
            .count(),
        with_standard_directory: inputs
            .iter()
            .filter(|entry| entry.directory.is_some())
            .count(),
        file_accept_entries,
        camera_accept: camera.and_then(|entry| entry.accept.clone()),
        camera_capture: camera.and_then(|entry| entry.capture.clone()),
        camera_on_general_input: match general {
            Some(entry) => entry.capture.is_some(),
            None => false,
        },
        folder_bare_attribute: folder
            .and_then(|entry| entry.webkitdirectory.as_deref())
            == Some(""),
        lines: inputs
            .iter()
            .map(|entry| {
                format!(
                    "{}:{}",
                    match &entry.id {
                        Some(id) => id.as_str(),
                        None => "",
                    },
                    entry.line
                )
            })
            .collect(),
    };

    let buttons = ButtonsMetric {
        upload: present_ids(&html, &["upload-btn", "toolbar-upload-btn"]),
        camera: present_ids(&html, &["upload-camera-btn", "toolbar-camera-btn"]),
        folder: present_ids(&html, &["upload-folder-btn", "toolbar-folder-btn"]),
        folder_note: html.contains("id=\"folder-unsupported-note\""),
    };

    let events = suite("drive/modules/07_events.js");
    let folder_start = find_index(&events, "if (!supportsFolder) {", "events folder branch");
    let folder_end_rel = match events
        .get(folder_start..)
        .and_then(|tail| tail.find("} else {"))
    {
        Some(rel) => rel,
        None => {
            assert!(false, "events folder branch missing else marker");
            0
        }
    };
    let folder_block = match events.get(folder_start..folder_start + folder_end_rel) {
        Some(block) => block,
        None => "",
    };
    let events_metric = EventsMetric {
        supports_folder_probe: matches!(
            Regex::new(r#""webkitdirectory"\s+in\s+document\.createElement\(\s*"input"\s*\)"#),
            Ok(rx) if rx.is_match(&events)
        ),
        hide_none_count: count_regex(
            &events,
            r#"\.style\.display\s*=\s*"none""#,
            "events hide none",
        ),
        folder_block_hide_count: count_regex(
            folder_block,
            r#"\.style\.display\s*=\s*"none""#,
            "folder branch hide none",
        ),
        folder_note_revealed: match Regex::new(r"folderNote\.hidden\s*=\s*false") {
            Ok(rx) => rx.is_match(&events),
            Err(_) => false,
        },
        camera_click_bindings: count_regex(
            &events,
            r#"addEventListener\("click",\s*triggerCameraUpload\)"#,
            "camera click bindings",
        ),
        camera_input_binding: matches!(
            Regex::new(r#"getElementById\("camera-input"\)"#),
            Ok(rx) if rx.is_match(&events)
        ) && events.contains("handleCameraInputChange"),
        folder_click_bindings: count_regex(
            &events,
            r#"addEventListener\("click",\s*triggerFolderUpload\)"#,
            "folder click bindings",
        ),
        explainer_flag: quoted(&events, "explainedKey"),
        explainer_uses_modal: matches!(
            Regex::new(r"GBModal\.confirm\(msg, title, proceed"),
            Ok(rx) if rx.is_match(&events)
        ),
        get_user_media: match Regex::new(r"getUserMedia") {
            Ok(rx) => rx.is_match(&events),
            Err(_) => false,
        },
    };

    let manifest_raw = super::support::read("botui/ui/manifest.webmanifest");
    let manifest_value: Value = match serde_json::from_str(&manifest_raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "manifest.webmanifest did not parse: {error}");
            Value::Null
        }
    };
    let share_target = manifest_value.get("share_target");
    let params = share_target.and_then(|target| target.get("params"));
    let files = params
        .and_then(|value| value.get("files"))
        .and_then(Value::as_array);
    let first_file = files.and_then(|list| list.first());
    let manifest = ManifestMetric {
        exists: exists("botui/ui/manifest.webmanifest"),
        name: string_at(&manifest_value, "name"),
        has_share_target: matches!(share_target, Some(value) if value.is_object()),
        share_target_line: line_of(
            &manifest_raw,
            find_index(&manifest_raw, "\"share_target\"", "manifest share_target"),
        ),
        action: json_string(share_target.and_then(|target| target.get("action"))),
        method: json_string(share_target.and_then(|target| target.get("method"))),
        enctype: json_string(share_target.and_then(|target| target.get("enctype"))),
        files_param_name: match first_file {
            Some(file) => string_at(file, "name"),
            None => String::new(),
        },
        accept_types: match first_file
            .and_then(|file| file.get("accept"))
            .and_then(Value::as_array)
        {
            Some(list) => list.len(),
            None => 0,
        },
        title_text_url: match params {
            Some(value) => ["title", "text", "url"]
                .iter()
                .all(|key| value.get(*key).and_then(Value::as_str).is_some()),
            None => false,
        },
        has_file_handlers: bool_present(&manifest_value, "file_handlers"),
        has_shortcuts: bool_present(&manifest_value, "shortcuts"),
    };

    let sw = super::support::read("botui/ui/sw.js");
    let sw_metric = ServiceWorkerMetric {
        exists: exists("botui/ui/sw.js"),
        intercept_share_post: matches!(
            Regex::new(
                r#"e\.request\.method\s*===\s*"POST"\s*&&\s*url\.pathname\s*===\s*"/share-intake""#,
            ),
            Ok(rx) if rx.is_match(&sw)
        ),
        share_intercept_line: line_of(
            &sw,
            find_index(&sw, "e.request.method === \"POST\"", "sw POST intercept"),
        ),
        shell_cache: quoted(&sw, "CACHE"),
        share_cache: quoted(&sw, "SHARE_CACHE"),
        deletes_other_caches: matches!(Regex::new(r"k !== CACHE"), Ok(rx) if rx.is_match(&sw)),
        preserves_share_cache: matches!(
            Regex::new(r"k !== CACHE\s*&&\s*k !== SHARE_CACHE"),
            Ok(rx) if rx.is_match(&sw)
        ),
        shared_redirect: matches!(
            Regex::new(r"share-intake\.html\?shared=1"),
            Ok(rx) if rx.is_match(&sw)
        ),
        stores_files_in_cache: matches!(
            Regex::new(r"cache\.put\(new Request\(key\)"),
            Ok(rx) if rx.is_match(&sw)
        ),
    };

    let share_page = suite("drive/share-intake.html");
    let share_page_metric = SharePageMetric {
        exists: exists("botui/ui/suite/drive/share-intake.html"),
        role_status: matches!(Regex::new(r#"role="status""#), Ok(rx) if rx.is_match(&share_page))
            && matches!(
                Regex::new(r#"aria-live="polite""#),
                Ok(rx) if rx.is_match(&share_page)
            ),
        writes_to_drive: matches!(Regex::new(r"/api/files/write"), Ok(rx) if rx.is_match(&share_page)),
    };

    let desktop = suite("desktop.html");
    let registration = suite("desktop-inline/05_offline_shell.js");
    let shell = ShellMetric {
        manifest_linked: matches!(
            Regex::new(r#"rel="manifest"\s+href="/manifest\.webmanifest""#),
            Ok(rx) if rx.is_match(&desktop)
        ),
        service_worker_registered: matches!(
            Regex::new(r#"navigator\.serviceWorker\.register\("/sw\.js"\)"#),
            Ok(rx) if rx.is_match(&registration)
        ),
    };

    let root = repo_root();
    let server_routes = ServerRoutesMetric {
        share_intake_mentions: rust_mentions(&root.join("botui").join("src"), "share-intake")
            + rust_mentions(&root.join("botserver").join("src"), "share-intake"),
    };

    let chat = suite("partials/chat.html");
    let chat_reference = ChatReferenceMetric {
        camera_capture: matches!(
            Regex::new(r#"id="cameraFileInput"[^>]*capture="environment""#),
            Ok(rx) if rx.is_match(&chat)
        ),
        camera_accept: matches!(
            Regex::new(r#"id="cameraFileInput"[^>]*accept="image/\*""#),
            Ok(rx) if rx.is_match(&chat)
        ),
    };

    let mut by_key = Vec::new();
    for key in INTAKE_KEYS {
        let found: Vec<String> = LOCALES
            .iter()
            .copied()
            .filter(|locale| ftl_has_key(locale, *key))
            .map(str::to_string)
            .collect();
        by_key.push((*key, found));
    }
    let i18n = I18nMetric {
        keys: INTAKE_KEYS.to_vec(),
        locales: LOCALES.to_vec(),
        by_key,
    };

    Metrics {
        drive,
        buttons,
        events: events_metric,
        manifest,
        service_worker: sw_metric,
        share_page: share_page_metric,
        shell,
        server_routes,
        chat_reference,
        i18n,
    }
}

#[test]
fn intake_scan_drive_html_exposes_exactly_three_file_inputs() {
    let m = scan();
    assert_eq!(m.drive.file_inputs, 3, "observed file input count");
    for id in &m.drive.ids {
        assert!(!id.is_empty(), "input without id");
    }
}

#[test]
fn intake_scan_manifest_is_valid_json_with_share_target_object() {
    let manifest_raw = super::support::read("botui/ui/manifest.webmanifest");
    let parsed: Value = match serde_json::from_str(&manifest_raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "manifest did not parse: {error}");
            Value::Null
        }
    };
    assert!(parsed.is_object(), "manifest did not parse as an object");
    assert!(
        matches!(parsed.get("share_target"), Some(value) if value.is_object()),
        "manifest missing top-level share_target object"
    );
}

#[test]
fn intake_scan_every_intake_i18n_key_resolves_in_all_eight_catalogs() {
    let m = scan();
    for key in INTAKE_KEYS {
        let found = m
            .i18n
            .by_key
            .iter()
            .find(|entry| entry.0 == *key)
            .map(|entry| entry.1.len());
        match found {
            Some(count) => assert_eq!(
                count,
                LOCALES.len(),
                "locales for {key}"
            ),
            None => assert!(false, "missing i18n metric for {key}"),
        }
    }
    require_match(
        &super::support::read("botui/ui/suite/tests/webtest-ui-intake/10_scan.js"),
        r"function ftlHasKey\(locale, key\) \{",
        "scan helper contract",
    );
}
