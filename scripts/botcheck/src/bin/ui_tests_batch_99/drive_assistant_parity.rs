//! Port of `botui/ui/suite/tests/webtest-drive-assistant-parity.js`.

use super::support::{
    key_value, locale_all, read, require_text, suite, DRIVE_LOCALES,
};
use regex::Regex;

const JS_KEYS: &[&str] = &[
    "sidebar-conversations",
    "email-attachments",
    "chat-no-conversations-yet",
    "drive-state-no-recent-files",
    "action-download",
    "drive-loading-files",
    "chat-parity-attach-download-failed",
    "drive-list-error-title",
];

fn assert_key_in_all(key: &str, where_: &str) {
    for locale in DRIVE_LOCALES {
        let catalog = locale_all(locale);
        assert!(
            key_value(&catalog, key).is_some(),
            "{where_}: missing i18n key {key} in {locale}"
        );
    }
}

fn badge_label_tone(name: &str, is_dir: bool) -> (String, String, String) {
    let mut ext = String::new();
    if !is_dir && name.contains('.') && !name.starts_with('.') {
        if let Some(dot) = name.rfind('.') {
            ext = name[dot + 1..].to_lowercase();
        }
    }
    let label = if is_dir {
        "\u{25A2}".to_string()
    } else {
        let known = match ext.as_str() {
            "docx" | "doc" => Some("DOC"),
            "odt" => Some("ODT"),
            "txt" => Some("TXT"),
            "md" => Some("MD"),
            "xlsx" | "xls" => Some("XLS"),
            "ods" => Some("ODS"),
            "csv" => Some("CSV"),
            "pptx" | "ppt" => Some("PPT"),
            "jpeg" | "jpg" => Some("JPG"),
            "png" => Some("PNG"),
            "gif" => Some("GIF"),
            "webp" => Some("WEB"),
            "svg" => Some("SVG"),
            "pdf" => Some("PDF"),
            _ => None,
        };
        match known {
            Some(value) => value.to_string(),
            None => {
                let short: String = ext.chars().take(4).collect();
                let upper = short.to_uppercase();
                if upper.is_empty() { "\u{00B7}".to_string() } else { upper }
            }
        }
    };
    let tone = if is_dir {
        String::new()
    } else {
        match ext.as_str() {
            "pdf" => "danger".to_string(),
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" => "image".to_string(),
            "doc" | "odt" | "txt" | "md" => "ink".to_string(),
            "xls" | "ods" | "csv" | "ppt" | "pptx" => "ok".to_string(),
            _ => String::new(),
        }
    };
    (label, tone, ext)
}

fn badge_html(name: &str, is_dir: bool) -> String {
    let (label, tone, _) = badge_label_tone(name, is_dir);
    let mut class = "drive-file-badge".to_string();
    if is_dir {
        class.push_str(" drive-file-badge-dir");
    }
    if !tone.is_empty() {
        class.push_str(&format!(" drive-file-badge-{tone}"));
    }
    format!(r#"<span class="{class}" aria-hidden="true">{label}</span>"#)
}

fn conversation_title(folder: &str) -> String {
    let id_rx = match Regex::new(r"(?i)-[0-9a-f]{8}$") {
        Ok(rx) => rx,
        Err(_) => return String::new(),
    };
    let name = id_rx.replace(folder, "").to_string();
    let conv_rx = match Regex::new(r"(?i)^conversation$") {
        Ok(rx) => rx,
        Err(_) => return String::new(),
    };
    let name = conv_rx.replace(&name, "").to_string();
    if name.is_empty() {
        "Conversations".to_string()
    } else {
        name.replace('-', " ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FakeDriveButton {
    hidden: bool,
    tab_index: i32,
    attrs: Vec<(String, String)>,
}

impl FakeDriveButton {
    fn new() -> Self {
        Self {
            hidden: false,
            tab_index: 0,
            attrs: Vec::new(),
        }
    }

    fn set_attr(&mut self, key: &str, value: &str) {
        self.attrs.retain(|(existing, _)| existing != key);
        self.attrs.push((key.to_string(), value.to_string()));
    }

    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(existing, _)| existing == key)
            .map(|(_, value)| value.as_str())
    }
}

fn sync_drive_button(features: &[&str]) -> Option<FakeDriveButton> {
    let mut button = FakeDriveButton::new();
    let available = features.contains(&"drive");
    button.hidden = !available;
    button.set_attr("aria-hidden", if available { "false" } else { "true" });
    button.tab_index = if available { 0 } else { -1 };
    Some(button)
}

#[test]
fn drive_parity_catalogs_and_navigation_contracts() {
    for key in JS_KEYS {
        assert_key_in_all(key, "JS");
    }
    let html = read("botui/ui/suite/drive/drive.html");
    for key in ["sidebar-conversations", "email-attachments"] {
        require_text(
            &html,
            &format!("data-i18n=\"{key}\""),
            &format!("HTML data-i18n for {key}"),
        );
        assert_key_in_all(key, "HTML");
    }
    let loader = read("botui/ui/suite/drive/drive-module-loader.js");
    require_text(&loader, "/suite/drive/modules/06_file_badge.js", "loader: badge module");
    require_text(
        &loader,
        "/suite/drive/modules/05_files_conversation.js",
        "loader: conversation module",
    );
    let events = suite("drive/modules/07_events.js");
    require_text(&events, "case \"conversations\":", "click: opens conversations tab");
    require_text(&events, "case \"attachments\":", "click: opens attachments tab");
    let init = suite("drive/modules/99_init.js");
    require_text(&init, "case \"conversations\":", "init: restores conversations tab");
    require_text(&init, "case \"attachments\":", "init: restores attachments tab");
}

#[test]
fn drive_parity_badges_and_conversation_titles() {
    let badge_src = read("botui/ui/suite/drive/modules/06_file_badge.js");
    for needle in [
        "var DRIVE_BADGE_LABEL",
        "var DRIVE_BADGE_TONE",
        "function driveFileBadge(name, isDir) {",
        "driveFileBadge(row.getAttribute(\"data-name\") || \"\", row.getAttribute(\"data-type\") === \"folder\");",
    ] {
        require_text(&badge_src, needle, "file badge source");
    }
    assert!(badge_html("report.docx", false).contains("DOC"), "docx badge says DOC");
    assert!(badge_html("plan.xlsx", false).contains("XLS"), "xlsx badge says XLS");
    assert!(badge_html("a.pdf", false).contains("PDF"), "pdf badge says PDF");
    assert!(badge_html("a.pdf", false).contains("drive-file-badge-danger"), "pdf tone");
    assert!(badge_html("pic.png", false).contains("drive-file-badge-image"), "image tone");
    assert!(badge_html("folder", true).contains("drive-file-badge-dir"), "folder badge");
    assert!(!badge_html("noext", false).contains("undefined"), "no undefined in badge");

    let conv_src = suite("drive/modules/05_files_conversation.js");
    require_text(&conv_src, "function driveConversationTitle(folder) {", "title source");
    require_text(
        &conv_src,
        r#"/list?" + driveListParams(root)"#,
        "conversation folders use /api/files/list",
    );
    require_text(&conv_src, "/api/chat/history/sessions?", "attachments use chat history");
    require_text(
        &conv_src,
        "/api/chat/attachments/preview?download=1",
        "inbox download uses chat preview",
    );
    assert_eq!(
        conversation_title("quarterly-report-1a2b3c4d"),
        "quarterly report",
        "slug + id8"
    );
    assert_eq!(
        conversation_title("conversation-1a2b3c4d"),
        "Conversations",
        "id-only falls back to tab label"
    );
    assert_eq!(conversation_title("budget-2026"), "budget 2026", "slug without id");
}

#[test]
fn assistant_drive_action_fails_closed_and_exposes_gate_contract() {
    let composer = suite("assistant/modules/05_composer.js");
    require_text(&composer, "A.syncDriveButton(driveBtn);", "composer binds drive gate");
    // Gap note: the original JS test extracted `function syncDriveButton` from
    // 05_composer.js; that function now lives in 05i_drive_attach.js.
    let attach = suite("assistant/modules/05i_drive_attach.js");
    for needle in [
        "function syncDriveButton(button) {",
        "var available = (A.compiledFeatures || []).indexOf(\"drive\") !== -1;",
        "button.hidden = !available;",
        "button.setAttribute(\"aria-hidden\", available ? \"false\" : \"true\");",
        "button.tabIndex = available ? 0 : -1;",
        "A.syncDriveButton = syncDriveButton;",
    ] {
        require_text(&attach, needle, "assistant composer Drive feature gate");
    }
    let unavailable = match sync_drive_button(&[]) {
        Some(value) => value,
        None => {
            assert!(false, "fake button");
            return;
        }
    };
    assert!(unavailable.hidden, "Drive action hidden without compiled Drive feature");
    assert_eq!(unavailable.tab_index, -1, "unavailable Drive action removed from tab order");
    assert_eq!(
        unavailable.attr("aria-hidden"),
        Some("true"),
        "unavailable Drive action is aria-hidden"
    );
    let available = match sync_drive_button(&["drive"]) {
        Some(value) => value,
        None => {
            assert!(false, "fake button");
            return;
        }
    };
    assert!(!available.hidden, "Drive action visible with compiled Drive feature");
    assert_eq!(available.tab_index, 0, "available Drive action is keyboard reachable");
    assert_eq!(
        available.attr("aria-hidden"),
        Some("false"),
        "available Drive action is exposed to assistive tech"
    );
    require_text(
        &composer,
        "driveBtn.addEventListener(\"click\", A.openDrivePicker);",
        "composer binds click listener",
    );
}
