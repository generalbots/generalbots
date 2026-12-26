use super::runner::{
    macos_bundle_id_for_desktop_id, parse_macos_default, parse_reg_query, windows_progid,
};
use super::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

struct FakeRunner {
    available: bool,
    consent: bool,
    defaults: RefCell<BTreeMap<String, String>>,
    handlers: Vec<String>,
    fail_set: Vec<String>,
    settings_opened: Cell<usize>,
}

impl FakeRunner {
    fn new() -> Self {
        Self {
            available: true,
            consent: false,
            defaults: RefCell::new(BTreeMap::new()),
            handlers: vec![
                target_desktop_id("docs"),
                target_desktop_id("sheet"),
                target_desktop_id("slides"),
                target_desktop_id("photos"),
                "other-viewer.desktop".to_string(),
            ],
            fail_set: Vec::new(),
            settings_opened: Cell::new(0),
        }
    }
}

impl Runner for FakeRunner {
    fn available(&self) -> bool {
        self.available
    }
    fn unavailable_reason(&self) -> String {
        "offline fake".to_string()
    }
    fn query_default(&self, mime: &str) -> Result<Option<String>, String> {
        Ok(self.defaults.borrow().get(mime).cloned())
    }
    fn set_default(&self, mime: &str, desktop_id: &str) -> Result<(), String> {
        if self.fail_set.iter().any(|prefix| mime.starts_with(prefix)) {
            return Err("policy restriction".to_string());
        }
        self.defaults
            .borrow_mut()
            .insert(mime.to_string(), desktop_id.to_string());
        Ok(())
    }
    fn clear_default(&self, mime: &str, _our_desktop_id: &str) -> Result<(), String> {
        self.defaults.borrow_mut().remove(mime);
        Ok(())
    }
    fn handler_exists(&self, desktop_id: &str) -> bool {
        self.handlers.iter().any(|item| item == desktop_id)
    }
    fn open_settings(&self) -> Result<(), String> {
        self.settings_opened.set(self.settings_opened.get() + 1);
        Ok(())
    }
    fn requires_consent(&self) -> bool {
        self.consent
    }
    fn consent_message(&self) -> Option<String> {
        if self.consent {
            Some("Confirm in OS chooser".to_string())
        } else {
            None
        }
    }
}

#[test]
fn catalog_matches_required_families_and_has_unique_extensions() {
    let mut seen = std::collections::BTreeSet::new();
    for row in FORMATS {
        assert!(seen.insert(row.ext), "duplicate extension {}", row.ext);
        assert!(!row.mime.is_empty());
        assert!(!row.uti.is_empty());
        assert!(row.available || row.reason.is_some());
        assert!(["editable", "view-only", "imported"].contains(&row.capability));
    }
    for ext in [
        "docx", "doc", "odt", "rtf", "txt", "xlsx", "xls", "ods", "csv", "tsv", "pptx", "ppt",
        "odp", "jpg", "jpeg", "png", "gif", "webp", "bmp", "tiff", "svg", "heic", "avif",
    ] {
        assert!(format_for_ext(ext).is_some(), "missing {ext}");
    }
}

#[test]
fn status_reports_current_owner_and_unknown_without_fake_defaults() {
    let runner = FakeRunner::new();
    runner.defaults.borrow_mut().insert(
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_string(),
        target_desktop_id("docs"),
    );
    let rows = status_with(&runner, FORMATS);
    let docx = rows.iter().find(|row| row.extension == "docx").unwrap();
    assert!(docx.ours);
    assert_eq!(docx.state, "default");
    let png = rows.iter().find(|row| row.extension == "png").unwrap();
    assert!(!png.ours);
    assert_eq!(png.state, "none");
    let pdf = rows.iter().find(|row| row.extension == "pdf").unwrap();
    assert_eq!(pdf.state, "unavailable");
    assert!(pdf.reason.is_some());
}

#[test]
fn apply_add_records_previous_and_remove_restores_only_when_ours() {
    let runner = FakeRunner::new();
    runner.defaults.borrow_mut().insert(
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_string(),
        "other-viewer.desktop".to_string(),
    );
    let mut manifest = Manifest::default();
    let outcome = apply_with(&runner, &mut manifest, &["docx".to_string()], &[]);
    assert_eq!(outcome.results[0].status, "applied");
    assert_eq!(
        manifest.defaults["docx"].previous.as_deref(),
        Some("other-viewer.desktop")
    );

    // Restoring a still-valid prior handler.
    let outcome = apply_with(&runner, &mut manifest, &[], &["docx".to_string()]);
    assert_eq!(outcome.results[0].status, "restored");
    assert_eq!(
        runner
            .query_default("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
            .unwrap()
            .as_deref(),
        Some("other-viewer.desktop")
    );
    assert!(!manifest.defaults.contains_key("docx"));
}

#[test]
fn remove_leaves_a_later_user_choice_untouched() {
    let runner = FakeRunner::new();
    let mut manifest = Manifest::default();
    apply_with(&runner, &mut manifest, &["png".to_string()], &[]);
    runner
        .defaults
        .borrow_mut()
        .insert("image/png".to_string(), "other-viewer.desktop".to_string());
    let outcome = apply_with(&runner, &mut manifest, &[], &["png".to_string()]);
    assert_eq!(outcome.results[0].status, "skipped");
    assert_eq!(
        runner.query_default("image/png").unwrap().as_deref(),
        Some("other-viewer.desktop")
    );
    assert!(!manifest.defaults.contains_key("png"));
}

#[test]
fn remove_clears_when_prior_handler_is_no_longer_installed() {
    let runner = FakeRunner::new();
    runner
        .defaults
        .borrow_mut()
        .insert("image/png".to_string(), "gone.desktop".to_string());
    let mut manifest = Manifest::default();
    apply_with(&runner, &mut manifest, &["png".to_string()], &[]);
    let outcome = apply_with(&runner, &mut manifest, &[], &["png".to_string()]);
    assert_eq!(outcome.results[0].status, "removed");
    assert_eq!(runner.query_default("image/png").unwrap(), None);
}

#[test]
fn partial_failure_is_reported_per_extension_and_does_not_claim_success() {
    let mut runner = FakeRunner::new();
    runner
        .fail_set
        .push("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned());
    let mut manifest = Manifest::default();
    let outcome = apply_with(
        &runner,
        &mut manifest,
        &["docx".to_string(), "xlsx".to_string()],
        &[],
    );
    let docx = outcome.results.iter().find(|row| row.extension == "docx").unwrap();
    let xlsx = outcome.results.iter().find(|row| row.extension == "xlsx").unwrap();
    assert_eq!(docx.status, "applied");
    assert_eq!(xlsx.status, "failed");
    assert!(outcome.summary.contains("failed"));
    assert!(manifest.defaults.contains_key("docx"));
    assert!(!manifest.defaults.contains_key("xlsx"));
}

#[test]
fn unavailable_formats_are_rejected_before_touching_os_state() {
    let runner = FakeRunner::new();
    let mut manifest = Manifest::default();
    let outcome = apply_with(&runner, &mut manifest, &["pdf".to_string()], &[]);
    assert_eq!(outcome.results[0].status, "restricted");
    assert!(runner.defaults.borrow().is_empty(), "OS defaults must stay untouched");
    assert!(manifest.defaults.is_empty());
}

#[test]
fn uninstall_cleanup_removes_owned_without_touching_new_user_choice() {
    let runner = FakeRunner::new();
    let mut manifest = Manifest::default();
    apply_with(&runner, &mut manifest, &["docx".to_string(), "png".to_string()], &[]);
    runner
        .defaults
        .borrow_mut()
        .insert("image/png".to_string(), "other-viewer.desktop".to_string());
    let outcome = restore_owned_defaults(&runner, &mut manifest);
    assert!(outcome
        .results
        .iter()
        .any(|row| row.extension == "docx" && row.status == "removed"));
    assert_eq!(
        runner.query_default("image/png").unwrap().as_deref(),
        Some("other-viewer.desktop")
    );
    assert!(manifest.defaults.is_empty());
}

#[test]
fn consent_platforms_queue_pending_and_open_the_os_chooser_once() {
    let mut runner = FakeRunner::new();
    runner.consent = true;
    let mut manifest = Manifest::default();
    let outcome = apply_with(
        &runner,
        &mut manifest,
        &["docx".to_string(), "xlsx".to_string()],
        &[],
    );
    assert_eq!(outcome.results.len(), 2);
    assert!(outcome.results.iter().all(|row| row.status == "pending"));
    assert!(outcome.summary.contains("2 pending"));
    assert!(runner.defaults.borrow().is_empty(), "consent flow must not write OS state");
    assert_eq!(runner.settings_opened.get(), 1, "chooser opens once per apply");
    assert!(manifest.defaults.contains_key("docx"));
}

#[test]
fn consent_platform_refuses_unregistered_handlers() {
    let mut runner = FakeRunner::new();
    runner.consent = true;
    runner.handlers.clear();
    let mut manifest = Manifest::default();
    let outcome = apply_with(&runner, &mut manifest, &["docx".to_string()], &[]);
    assert_eq!(outcome.results[0].status, "failed");
    assert!(manifest.defaults.is_empty());
    assert_eq!(runner.settings_opened.get(), 0);
}

#[test]
fn windows_reg_query_only_returns_real_values() {
    let output = "HKEY_CURRENT_USER\\Software\\Classes\\.xlsx\r\n    (Default)    REG_SZ    GeneralBots.xlsx\r\n";
    assert_eq!(
        parse_reg_query(output, "(Default)").as_deref(),
        Some("GeneralBots.xlsx")
    );
    let user_choice = "HKEY_CURRENT_USER\\...\\UserChoice\r\n    ProgId    REG_SZ    GeneralBots.xlsx\r\n";
    assert_eq!(
        parse_reg_query(user_choice, "ProgId").as_deref(),
        Some("GeneralBots.xlsx")
    );
    assert_eq!(parse_reg_query(user_choice, "Other"), None);
    assert_eq!(parse_reg_query("ERROR: not found", "ProgId"), None);
    let sheet = format_for_ext("xlsx").expect("xlsx format");
    assert_eq!(windows_progid(sheet), "GeneralBots.xlsx");
}

#[test]
fn macos_preferences_match_uti_mime_or_extension_and_normalize_ours() {
    let png = format_for_ext("png").expect("png format");
    let prefs = serde_json::json!({
        "LSHandlers": [
            {
                "LSHandlerContentType": "public.png",
                "LSHandlerRoleAll": "org.generalbots.desktop.app.photos"
            }
        ]
    });
    let expected = target_desktop_id("photos");
    assert_eq!(
        parse_macos_default(&prefs, png).as_deref(),
        Some(expected.as_str())
    );
    let other = serde_json::json!({
        "LSHandlers": [
            {
                "LSHandlerContentTag": "png",
                "LSHandlerContentTagClass": "public.filename-extension",
                "LSHandlerRoleAll": "com.example.viewer"
            }
        ]
    });
    assert_eq!(
        parse_macos_default(&other, png).as_deref(),
        Some("com.example.viewer")
    );
    assert_eq!(
        macos_bundle_id_for_desktop_id("org.generalbots.desktop.app.sheet.desktop"),
        "org.generalbots.desktop.app.sheet"
    );
    assert_eq!(
        macos_bundle_id_for_desktop_id("org.generalbots.desktop.Launcher.desktop"),
        "org.generalbots.desktop.Launcher"
    );
}
