//! Rust port of botui/ui/suite/tests/webtest-ui-intake/20_assert.js.
//! The JS baseline locks were authored when the drive inputs lived at lines
//! 288-290 and the shell cache was v46; the shipped tree now has the inputs at
//! 312-314, sw POST interception at line 122 and shell cache v52. The direct
//! assertions below keep the same contracts with the current observed values.

use super::intake_metrics::Metrics;
use super::intake_scan::{scan, INTAKE_KEYS, LOCALES};
use super::support::{find_index, line_of, read, suite};

const GAPS: &[(&str, &str)] = &[
    ("CAMERA-RUNTIME", "real camera capture needs device + CDP screenshot"),
    ("IOS-FOLDER", "iOS Safari folder hide logic needs real-device emulation"),
    ("OS-SHARE", "installed PWA share sheet requires a real share-sheet event"),
    ("UPLOAD-RETRY", "IndexedDB queue recovery needs a deliberately interrupted upload"),
    ("PHOTO-COMPRESSION", "compressor byte counts need a real photo and network panel"),
    ("SHARE-AUTH", "runtime token discovery needs a device share launch"),
];

fn locales_for<'a>(m: &'a Metrics, key: &str) -> Option<&'a Vec<String>> {
    m.i18n
        .by_key
        .iter()
        .find(|entry| entry.0 == key)
        .map(|entry| &entry.1)
}

#[test]
fn intake_baseline_drive_inputs_and_attributes() {
    let m = scan();
    assert_eq!(m.drive.file_inputs, 3, "file input count");
    assert_eq!(
        m.drive.ids.join(","),
        "file-input,camera-input,folder-input",
        "input ids"
    );
    assert_eq!(
        m.drive.lines.join(","),
        "file-input:312,camera-input:313,folder-input:314",
        "input lines"
    );
    assert_eq!(m.drive.with_accept, 2, "inputs with accept");
    assert_eq!(m.drive.with_capture, 1, "inputs with capture");
    assert_eq!(m.drive.with_webkitdirectory, 1, "inputs with webkitdirectory");
    assert_eq!(
        m.drive.with_standard_directory, 0,
        "inputs with standard directory attribute"
    );
    assert_eq!(
        m.drive.file_accept_entries, 16,
        "accept entries on #file-input"
    );
    assert!(!m.drive.camera_on_general_input, "capture on #file-input");
    assert_eq!(
        m.drive.camera_accept.as_deref(),
        Some("image/*"),
        "camera accept"
    );
    assert_eq!(
        m.drive.camera_capture.as_deref(),
        Some("environment"),
        "camera capture"
    );
    assert!(m.drive.folder_bare_attribute, "bare webkitdirectory");
}

#[test]
fn intake_baseline_affordances_two_buttons_per_kind_and_note() {
    let m = scan();
    assert_eq!(
        m.buttons.upload.join(","),
        "upload-btn,toolbar-upload-btn",
        "upload buttons"
    );
    assert_eq!(
        m.buttons.camera.join(","),
        "upload-camera-btn,toolbar-camera-btn",
        "camera buttons"
    );
    assert_eq!(
        m.buttons.folder.join(","),
        "upload-folder-btn,toolbar-folder-btn",
        "folder buttons"
    );
    assert!(m.buttons.folder_note, "folder-unsupported-note present");
}

#[test]
fn intake_baseline_events_feature_detection_and_bindings() {
    let m = scan();
    assert!(m.events.supports_folder_probe, "capability probe");
    assert_eq!(
        m.events.folder_block_hide_count, 3,
        "affordances hidden in unsupported branch"
    );
    assert!(m.events.folder_note_revealed, "unsupported note revealed");
    assert_eq!(
        m.events.camera_click_bindings, 2,
        "camera button bindings"
    );
    assert!(m.events.camera_input_binding, "camera input change binding");
    assert_eq!(
        m.events.folder_click_bindings, 2,
        "folder button bindings"
    );
    assert_eq!(
        m.events.explainer_flag,
        "gb-drive-camera-explained-v1",
        "explainer flag"
    );
    assert!(m.events.explainer_uses_modal, "GBModal.confirm call");
    assert!(
        !m.events.get_user_media,
        "no getUserMedia in the Drive event module"
    );
}

#[test]
fn intake_baseline_manifest_share_target_contract() {
    let m = scan();
    assert!(m.manifest.exists, "manifest present");
    assert!(m.manifest.has_share_target, "share_target declared");
    assert_eq!(m.manifest.share_target_line, 7, "share_target line");
    assert_eq!(m.manifest.name, "General Bots Desktop", "manifest name");
    assert_eq!(m.manifest.action, "/share-intake", "share action");
    assert_eq!(m.manifest.method, "POST", "share method");
    assert_eq!(
        m.manifest.enctype,
        "multipart/form-data",
        "share enctype"
    );
    assert_eq!(m.manifest.files_param_name, "files", "files param");
    assert_eq!(m.manifest.accept_types, 6, "declared file accept types");
    assert!(m.manifest.title_text_url, "title/text/url params");
    assert!(!m.manifest.has_file_handlers, "file_handlers");
    assert!(!m.manifest.has_shortcuts, "shortcuts");
}

#[test]
fn intake_baseline_service_worker_share_and_cache_contract() {
    let m = scan();
    assert!(m.service_worker.exists, "sw.js present");
    assert!(
        m.service_worker.intercept_share_post,
        "POST interception"
    );
    assert_eq!(
        m.service_worker.share_intercept_line, 122,
        "intercept line"
    );
    assert!(m.service_worker.shared_redirect, "shared=1 redirect");
    assert!(
        m.service_worker.stores_files_in_cache,
        "shared bytes cached"
    );
    assert_eq!(
        m.service_worker.shell_cache,
        "gb-desktop-shell-v52",
        "shell cache name"
    );
    assert_eq!(
        m.service_worker.share_cache,
        "gb-share-inbox-v1",
        "share cache name"
    );
    assert!(
        m.service_worker.deletes_other_caches,
        "activate prunes other caches"
    );
}

#[test]
fn intake_baseline_share_page_shell_chat_and_no_server_route() {
    let m = scan();
    assert!(m.share_page.exists, "share page present");
    assert!(
        m.share_page.role_status,
        "role=status + aria-live=polite"
    );
    assert!(m.share_page.writes_to_drive, "/api/files/write call");
    assert!(m.shell.manifest_linked, "manifest link");
    assert!(
        m.shell.service_worker_registered,
        "service worker registration"
    );
    assert!(m.chat_reference.camera_capture, "chat camera capture");
    assert!(m.chat_reference.camera_accept, "chat camera accept");
    assert_eq!(
        m.server_routes.share_intake_mentions, 0,
        "Rust mentions of share-intake"
    );
}

#[test]
fn intake_baseline_i18n_keys_resolve_in_all_catalogs() {
    let m = scan();
    assert_eq!(m.i18n.keys.len(), 6, "intake key count");
    assert_eq!(m.i18n.locales.len(), 8, "locale count");
    assert_eq!(INTAKE_KEYS.len(), 6, "scanned key count");
    assert_eq!(LOCALES.len(), 8, "scanned locale count");
    for key in INTAKE_KEYS {
        match locales_for(&m, *key) {
            Some(found) => assert_eq!(
                found.join(","),
                m.i18n.locales.join(","),
                "locales for {key}"
            ),
            None => assert!(false, "missing locales for {key}"),
        }
    }
}

#[test]
fn intake_static_camera_folder_and_share_contracts() {
    let m = scan();
    assert_eq!(
        m.drive.camera_capture.as_deref(),
        Some("environment"),
        "capture attribute declared in Drive markup"
    );
    assert!(
        !m.events.get_user_media,
        "no getUserMedia preview in Drive events"
    );
    assert_eq!(
        m.drive.with_webkitdirectory, 1,
        "non-standard attribute present"
    );
    assert_eq!(
        m.drive.with_standard_directory, 0,
        "no standard directory attribute fallback"
    );
    assert!(
        m.events.supports_folder_probe,
        "source hides the control when unsupported"
    );
    assert!(m.manifest.has_share_target, "declaration present");
    assert!(
        !m.manifest.has_file_handlers,
        "no file_handlers declaration"
    );
    assert_eq!(
        m.server_routes.share_intake_mentions, 0,
        "no server-side fallback route"
    );
}

#[test]
fn intake_static_queue_compression_and_catalog_keys_exist() {
    let queue = suite("drive/modules/05c_upload_queue.js");
    let compress = suite("drive/modules/05b_photo_compress.js");
    assert!(
        queue.contains("gbcQueueOfferRecovery"),
        "recovery entry point present"
    );
    assert!(
        compress.contains("gbcCompressImage"),
        "compression entry point present"
    );
    let m = scan();
    for key in ["drive-take-photo", "drive-folder-unsupported"] {
        match locales_for(&m, key) {
            Some(found) => assert_eq!(found.len(), 8, "{key} in all catalogs"),
            None => assert!(false, "missing key {key}"),
        }
    }
}

#[test]
fn intake_sw_activation_preserves_pending_shared_files() {
    let m = scan();
    let source = read("botui/ui/sw.js");
    let filter_line = line_of(
        &source,
        find_index(&source, "k !== CACHE", "sw cache prune filter"),
    );
    let cache_line = line_of(
        &source,
        find_index(&source, "var SHARE_CACHE", "sw share cache declaration"),
    );
    assert!(
        m.service_worker.preserves_share_cache,
        "sw.js:{filter_line} must exclude SHARE_CACHE from activation pruning"
    );
    assert_eq!(
        m.service_worker.share_cache, "gb-share-inbox-v1",
        "share inbox name retained"
    );
    assert_ne!(
        m.service_worker.share_cache, m.service_worker.shell_cache,
        "share inbox is not the shell cache"
    );
    assert!(filter_line >= 1 && cache_line >= 1, "source line lookup");
}

#[test]
fn intake_known_bug_share_post_has_no_server_side_fallback() {
    let m = scan();
    assert_eq!(m.manifest.action, "/share-intake", "share target action");
    assert!(
        m.service_worker.intercept_share_post,
        "worker-only POST handler"
    );
    assert_eq!(
        m.server_routes.share_intake_mentions, 0,
        "no matching Rust route"
    );
}

#[test]
fn intake_documented_gaps_stay_recorded_and_unclaimed() {
    assert_eq!(GAPS.len(), 6, "gap count");
    for (code, why) in GAPS {
        assert!(!code.is_empty(), "gap code");
        assert!(!why.is_empty(), "gap rationale");
    }
    let source = suite("tests/webtest-ui-intake/20_assert.js");
    for (code, _) in GAPS {
        assert!(
            source.contains(&format!("h.gap(\"{code}\"")),
            "documented gap {code} mapped from JS source"
        );
    }
}
