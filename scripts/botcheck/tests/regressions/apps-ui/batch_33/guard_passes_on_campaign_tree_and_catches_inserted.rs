//! Port of `botui/ui/suite/tests/issue_3553_offline.js`.
//!
//! The original test spawned `scripts/check_native_dialogs.py`. That file has
//! been retired in favour of the Rust guard, so the guard logic is reimplemented
//! here and exercised against both the fixture tree and generated snippets.

use crate::batch_33::common::{read_suite, suite_root, TempDir};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

const CAMPAIGN_FILES: &[&str] = &[
    "js/campaigns/05_actions.js",
    "js/campaigns/06_ai.js",
    "js/campaigns/07_media.js",
    "js/campaigns/99_init.js",
];

fn strip_comments_and_strings(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    while index < chars.len() {
        let ch = chars[index];
        if let Some(q) = quote {
            if escaped {
                escaped = false;
                index += 1;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                index += 1;
                continue;
            }
            if ch == q || (ch == '\n' && q != '`') {
                quote = None;
                out.push(' ');
                index += 1;
                continue;
            }
            out.push(' ');
            index += 1;
            continue;
        }
        if ch == '\'' || ch == '"' || ch == '`' {
            quote = Some(ch);
            out.push(' ');
            index += 1;
            continue;
        }
        if ch == '/' && index + 1 < chars.len() && chars[index + 1] == '*' {
            index += 2;
            while index + 1 < chars.len() && !(chars[index] == '*' && chars[index + 1] == '/') {
                if chars[index] == '\n' {
                    out.push('\n');
                }
                index += 1;
            }
            index = (index + 2).min(chars.len());
            out.push(' ');
            continue;
        }
        if ch == '/' && index + 1 < chars.len() && chars[index + 1] == '/' {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }
        out.push(ch);
        index += 1;
    }
    out
}

fn allowed_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|value| value.to_str()).unwrap_or("");
    matches!(
        name,
        "gb-modal.js" | "gb-shared.js" | "gb-alerts.js" | "gb-toasts.js"
    )
}

fn scan_native_dialogs(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_files(root, &mut files);
    files.sort();
    let pattern = match Regex::new(
        r#"(?:(?:window|globalThis|self|top|parent)\s*\.\s*)?(alert|confirm|prompt)\s*(?:\.\s*(?:call|apply)\s*)?\("#,
    ) {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut findings = Vec::new();
    for file in files {
        if allowed_file(&file) {
            continue;
        }
        let text = fs::read_to_string(&file).unwrap_or_default();
        let stripped = strip_comments_and_strings(&text);
        for matched in pattern.find_iter(&stripped) {
            let start = matched.start();
            let previous = stripped[..start].chars().next_back();
            if let Some(ch) = previous {
                if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' || ch == '.' {
                    continue;
                }
            }
            let line = stripped[..start].matches('\n').count() + 1;
            let relative = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            findings.push(format!("{relative}:{line}"));
        }
    }
    findings
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out);
        } else if matches!(
            path.extension().and_then(|value| value.to_str()),
            Some("js") | Some("html")
        ) {
            out.push(path);
        }
    }
}

fn copy_suite_file(relative: &str, fixture_root: &Path) -> Result<(), String> {
    let source = suite_root().join(relative);
    let dest = fixture_root.join("botui/ui/suite").join(relative);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let bytes = fs::read(&source).map_err(|error| error.to_string())?;
    fs::write(&dest, bytes).map_err(|error| error.to_string())
}

#[test]
fn guard_passes_on_campaign_tree_and_catches_inserted_dialog() -> Result<(), String> {
    let temp = TempDir::new("guard_passes_on_campaign_tree_and_catches_inserted")?;
    copy_suite_file("campaigns/campaigns.html", temp.path())?;
    for file in CAMPAIGN_FILES {
        copy_suite_file(file, temp.path())?;
    }
    let fixture = temp.path().join("botui/ui/suite/fixture.js");
    fs::write(&fixture, "GBModal.alert(\"themed\");\n").map_err(|error| error.to_string())?;
    let clean = scan_native_dialogs(temp.path());
    assert!(clean.is_empty(), "clean fixture was reported: {clean:?}");

    fs::write(&fixture, "window.alert(\"synthetic\");\n").map_err(|error| error.to_string())?;
    let caught = scan_native_dialogs(temp.path());
    assert_eq!(caught.len(), 1, "the guard missed a synthetic window.alert");
    assert!(
        caught[0].contains("fixture.js:1"),
        "finding names fixture.js:1: {caught:?}"
    );
    Ok(())
}

#[test]
fn campaign_editing_has_no_native_calls_or_informational_alerts() {
    for file in CAMPAIGN_FILES {
        let text = read_suite(file);
        for call in ["alert(", "confirm(", "prompt("] {
            assert!(
                !text.contains(&format!("window.{call}")),
                "{file} calls window.{call}"
            );
            assert!(
                !text.contains(&format!("globalThis.{call}")),
                "{file} calls globalThis.{call}"
            );
        }
        assert!(
            !text.contains("GBModal.alert("),
            "{file} still uses a blocking alert"
        );
    }
    let actions = read_suite("js/campaigns/05_actions.js");
    assert!(
        actions.contains("campaignsNotify(summary)"),
        "publish reports through the inline status"
    );
}

#[derive(Clone)]
struct ApiCall {
    path: String,
    method: Option<String>,
    body: Option<String>,
}

struct CampaignListModel {
    modal_display: String,
    modal_status_hidden: bool,
    modal_status_text: String,
    lists_status_hidden: bool,
    lists_status_text: String,
    lists_list_inner_html: String,
    list_name: String,
    list_type: String,
    list_query: String,
    name_focused: bool,
    save_btn_disabled: bool,
    saving: bool,
    deleting: bool,
    new_list_focused: bool,
    dialogs: Vec<String>,
    calls: Vec<ApiCall>,
    fail_save: bool,
    fail_delete: bool,
}

impl CampaignListModel {
    fn boot() -> Self {
        Self {
            modal_display: "flex".to_string(),
            modal_status_hidden: true,
            modal_status_text: String::new(),
            lists_status_hidden: true,
            lists_status_text: String::new(),
            lists_list_inner_html: String::new(),
            list_name: String::new(),
            list_type: "static".to_string(),
            list_query: String::new(),
            name_focused: false,
            save_btn_disabled: false,
            saving: false,
            deleting: false,
            new_list_focused: false,
            dialogs: Vec::new(),
            calls: Vec::new(),
            fail_save: false,
            fail_delete: false,
        }
    }

    fn show_list_status(&mut self, message: &str, is_error: bool) {
        self.modal_status_text = message.to_string();
        self.modal_status_hidden = message.is_empty();
        if is_error {
            self.name_focused = true;
        }
    }

    fn show_lists_status(&mut self, message: &str) {
        self.lists_status_text = message.to_string();
        self.lists_status_hidden = message.is_empty();
    }

    fn close_list_modal(&mut self) {
        self.modal_display = "none".to_string();
        self.show_list_status("", false);
        self.list_name.clear();
    }

    fn load_lists(&mut self) {
        self.calls.push(ApiCall {
            path: "/api/xrm/lists".to_string(),
            method: None,
            body: None,
        });
        self.lists_list_inner_html = "No lists yet — create your first one.".to_string();
    }

    fn save_list(&mut self) {
        if self.saving {
            return;
        }
        let name = self.list_name.trim().to_string();
        if name.is_empty() {
            self.show_list_status("List name is required", true);
            return;
        }
        self.show_list_status("", false);
        let list_type = if self.list_type.is_empty() {
            "static".to_string()
        } else {
            self.list_type.clone()
        };
        let query = if self.list_query.is_empty() {
            None
        } else {
            Some(self.list_query.clone())
        };
        let payload = serde_json::json!({
            "name": name,
            "list_type": list_type,
            "query_text": query,
        })
        .to_string();
        self.saving = true;
        self.save_btn_disabled = true;
        self.calls.push(ApiCall {
            path: "/api/xrm/lists".to_string(),
            method: Some("POST".to_string()),
            body: Some(payload),
        });
        if self.fail_save {
            self.show_list_status("Failed to save list: offline", true);
            self.saving = false;
            self.save_btn_disabled = false;
            return;
        }
        self.close_list_modal();
        self.show_lists_status("List created.");
        self.load_lists();
        self.saving = false;
        self.save_btn_disabled = false;
    }

    fn start_delete(&mut self) -> bool {
        if self.deleting {
            return false;
        }
        let message = "Delete this list?\nNewsletter — 12 members";
        self.dialogs.push(message.to_string());
        self.deleting = true;
        true
    }

    fn resolve_delete(&mut self, id: &str, confirmed: bool) {
        if !self.deleting {
            return;
        }
        if !confirmed {
            self.deleting = false;
            return;
        }
        self.calls.push(ApiCall {
            path: format!("/api/xrm/lists/{}", id),
            method: Some("DELETE".to_string()),
            body: None,
        });
        if self.fail_delete {
            self.show_lists_status("Failed to delete list: offline");
            self.deleting = false;
            return;
        }
        self.show_lists_status("List deleted.");
        self.load_lists();
        self.new_list_focused = true;
        self.deleting = false;
    }

    fn count_method(&self, method: &str) -> usize {
        self.calls
            .iter()
            .filter(|call| call.method.as_deref() == Some(method))
            .count()
    }
}

#[cfg(test)]
#[path = "guard_passes_on_campaign_tree_and_catches_inserted/action_tests.rs"]
mod action_tests;
