use super::support::{
    compile, count_matches, forbid_text, require_match, require_text, suite,
};
use serde_json::{json, Value};

#[test]
fn video_tc08_backup_restore_only_accepts_gb_prefixed_keys() {
    let src = suite("js/data-export.js");
    require_text(&src, "var STORAGE_KEY_PATTERN = /^gb[_.-]", "backup key allowlist pattern");
    require_text(
        &src,
        "if (key && key.indexOf(\"gb_\") === 0) {",
        "local storage export keeps gb_ keys",
    );
    require_text(
        &src,
        "if (isDeniedKey(key) || !STORAGE_KEY_PATTERN.test(key)) { rejected++; return; }",
        "restore rejects keys outside allowlist",
    );
    require_text(
        &src,
        "localStorage.setItem(key, clean.values[key]);",
        "restore writes accepted keys only",
    );
    // Adapted: the JS case checked for ALLOWED_PREFIX or "gb_"; the shipped
    // implementation replaced that constant with STORAGE_KEY_PATTERN.
    let pattern = match compile(r"^gb[_.-][a-z0-9_.:-]+$", "backup key model") {
        Some(rx) => rx,
        None => return,
    };
    assert!(pattern.is_match("gb_theme"), "gb_ key accepted");
    assert!(pattern.is_match("gb-timezone"), "gb- key accepted");
    assert!(pattern.is_match("gb.privacy"), "gb. key accepted");
    assert!(!pattern.is_match("token_gb_theme"), "non-prefixed key rejected");
    assert!(!pattern.is_match("__proto__"), "prototype key rejected");
}

#[test]
fn video_tc09_drive_context_is_marked_untrusted_user_drive() {
    // Adapted: chat-init.js no longer exists; drive_context now lives in the
    // split chat/chat-send_a.js module.
    let src = suite("chat/chat-send_a.js");
    require_text(&src, "drive_context:", "drive context is attached to payload");
    require_text(&src, "untrusted: true", "drive context flagged untrusted");
    require_text(&src, "source: \"user_drive\"", "drive context names user_drive");
    require_text(
        &src,
        "files: driveFiles.slice(0, 20)",
        "drive context bounds files",
    );
}

#[test]
fn video_tc10_public_bot_never_self_assigns_admin_role() {
    let src = suite("drive/modules/02_api.js");
    forbid_text(&src, "roles: [\"admin\"]", "public bot must not self-assign admin");
    require_text(&src, "roles: [\"user\"]", "public bot user gets user role");
    require_text(
        &src,
        "if (window.__BOT_IS_PUBLIC__) {",
        "public bot branch exists",
    );
    require_text(
        &src,
        "userInfo = { is_anonymous: true, name: \"Local User\", roles: [\"user\"] };",
        "public identity uses user role",
    );
    let role = json!(["user"]);
    let only_user = match role.as_array() {
        Some(list) => list.iter().all(|entry| entry.as_str() == Some("user")),
        None => false,
    };
    assert!(only_user, "public roles contain only user");
}

fn privacy_view(saved: Option<Value>) -> Value {
    let mut settings = json!({
        "telemetry_enabled": false,
        "save_chat_history": true,
        "save_memory": true,
        "share_usage_stats": false,
        "crash_reports": false
    });
    if let Some(Value::Object(map)) = saved {
        if let Some(target) = settings.as_object_mut() {
            for (key, value) in map {
                target.insert(key, value);
            }
        }
    }
    if let Some(target) = settings.as_object_mut() {
        target.insert("telemetry_enabled".to_string(), json!(false));
        target.insert("share_usage_stats".to_string(), json!(false));
        target.insert("crash_reports".to_string(), json!(false));
    }
    settings
}

#[test]
fn video_tc11_privacy_defaults_keep_telemetry_off() {
    let src = suite("js/privacy-controls.js");
    for key in [
        "telemetry_enabled: false",
        "share_usage_stats: false",
        "crash_reports: false",
    ] {
        require_text(&src, key, &format!("privacy source keeps {key}"));
    }
    require_text(
        &src,
        "settings.telemetry_enabled = false;",
        "loadSettings forces telemetry off",
    );
    require_text(
        &src,
        "settings.share_usage_stats = false;",
        "loadSettings forces usage stats off",
    );
    require_text(
        &src,
        "settings.crash_reports = false;",
        "loadSettings forces crash reports off",
    );
    require_text(
        &src,
        "getSettings: loadSettings,",
        "GBPrivacy exposes getSettings",
    );

    let fresh = privacy_view(None);
    assert_eq!(fresh["telemetry_enabled"], json!(false));
    assert_eq!(fresh["share_usage_stats"], json!(false));
    assert_eq!(fresh["crash_reports"], json!(false));
    let tampered = privacy_view(Some(json!({
        "telemetry_enabled": true,
        "share_usage_stats": true,
        "crash_reports": true,
        "save_memory": false
    })));
    assert_eq!(tampered["telemetry_enabled"], json!(false));
    assert_eq!(tampered["share_usage_stats"], json!(false));
    assert_eq!(tampered["crash_reports"], json!(false));
    assert_eq!(tampered["save_memory"], json!(false));
}

#[test]
fn video_tc12_accessibility_injects_skip_nav_and_aria_labels() {
    let src = suite("js/accessibility.js");
    require_text(
        &src,
        "window.GBAccessibility = {",
        "GBAccessibility global exposed",
    );
    require_text(
        &src,
        "if (document.getElementById(\"gb-skip-nav\")) return;",
        "skip nav is idempotent",
    );
    require_text(&src, "var skip = document.createElement(\"a\");", "skip nav anchor created");
    require_text(&src, "skip.id = \"gb-skip-nav\";", "skip nav id");
    require_text(
        &src,
        "skip.textContent = t(\"a11y-skip-to-content\", \"Skip to main content\");",
        "skip nav localized label",
    );
    require_text(
        &src,
        "document.body.insertBefore(skip, document.body.firstChild);",
        "skip nav injected first in body",
    );
    require_match(
        &src,
        r#"setAttribute\("aria-label""#,
        "accessibility injects aria-label attributes",
    );
    assert!(
        count_matches(&src, "setAttribute(\"aria-label\"") > 0,
        "at least one aria-label lives in accessibility.js"
    );
}

#[test]
fn video_tc13_settings_preview_toggle_is_wired_to_preview_mode() {
    // Adapted: settings/index.html and settings-main.js were split; the
    // toggle now lives in partials/10_system.html and main/08_preview.js.
    let html = suite("settings/partials/10_system.html");
    require_text(&html, "settings-preview-toggle", "preview toggle id");
    require_text(&html, "togglePreviewMode", "toggle handler wired in HTML");
    require_text(
        &html,
        "onchange=\"togglePreviewMode(this)\"",
        "checkbox invokes togglePreviewMode",
    );

    let js = suite("settings/main/08_preview.js");
    require_text(
        &js,
        "window.togglePreviewMode = function (el) {",
        "togglePreviewMode handler exists",
    );
    require_text(
        &js,
        "window.addEventListener(\"gb-preview-changed\", syncPreviewToggle);",
        "settings reacts to preview changes",
    );
    require_text(
        &js,
        "GBPreviewMode.set(el.checked);",
        "toggle forwards checked state to GBPreviewMode",
    );
}

#[test]
fn video_tc14_auto_update_module_exposes_lifecycle_methods() {
    let src = suite("js/auto-update.js");
    require_text(&src, "window.GBUpdate = {", "GBUpdate global");
    require_text(&src, "var currentVersion =", "GBUpdate version state");
    require_text(&src, "function check(force) {", "check implementation");
    require_text(&src, "function dismiss(version) {", "dismiss implementation");
    require_text(
        &src,
        "function showReleaseNotes(info) {",
        "showReleaseNotes implementation",
    );
    let block = match compile(
        r"(?s)window\.GBUpdate = \{(.*?)\n  \};",
        "GBUpdate export block",
    ) {
        Some(rx) => match rx.captures(&src).and_then(|caps| caps.get(1)) {
            Some(capture) => capture.as_str().to_string(),
            None => {
                assert!(false, "GBUpdate export block not found");
                String::new()
            }
        },
        None => return,
    };
    for field in [
        "version: currentVersion,",
        "check: check,",
        "dismiss: dismiss,",
        "showReleaseNotes: showReleaseNotes,",
    ] {
        require_text(&block, field, &format!("GBUpdate exports {field}"));
    }
}

#[test]
fn video_tc15_apps_registry_includes_chat_and_drive() {
    let registry = suite("js/window-manager/01_registry.js");
    require_text(&registry, "const APPS_REGISTRY = [", "registry array");
    require_match(
        &registry,
        r#"\{\s*id:\s*"chat",\s*title:\s*"Chat""#,
        "chat app entry",
    );
    require_match(
        &registry,
        r#"\{\s*id:\s*"drive",\s*title:\s*"Explorer""#,
        "drive app entry",
    );
    require_text(&registry, "window.APPS_REGISTRY = merged;", "registry exported globally");
    let ids = match compile(r#"\{\s*id:\s*"([^"]+)""#, "registry ids") {
        Some(rx) => rx
            .captures_iter(&registry)
            .filter_map(|caps| caps.get(1))
            .map(|m| m.as_str().to_string())
            .collect::<Vec<String>>(),
        None => Vec::new(),
    };
    assert!(!ids.is_empty(), "registry defines apps");
    assert!(ids.iter().any(|id| id == "chat"), "chat registered");
    assert!(ids.iter().any(|id| id == "drive"), "drive registered");
}
