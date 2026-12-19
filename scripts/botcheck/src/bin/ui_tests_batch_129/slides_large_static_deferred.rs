//! Rust port of botui/ui/suite/tests/webtest-slides-large/14_static_deferred.js.

use super::support::{
    all_slides_js, count_matches, forbid_text, module, read, require_all,
    require_match, require_text,
};

const UPLOAD_POLICY_RS: &str = "botserver/crates/botsecurity-core/src/upload_policy.rs";
const UPLOAD_TRANSPORT_RS: &str = "botserver/crates/botsecurity-core/src/upload_transport.rs";
const ROUTES_RS: &str = "botserver/crates/botslides/src/routes.rs";
const IMPORT_RS: &str = "botserver/crates/botslides/src/pptx/import.rs";
const STORAGE_RS: &str = "botserver/crates/botslides/src/storage.rs";
const HANDLERS_RS: &str = "botserver/crates/botslides/src/handlers/slides/mod.rs";
const ELEMENT_OPS_RS: &str = "botserver/crates/botslides/src/handlers/slides/element_ops.rs";
const GET_BRIDGE_RS: &str = "botserver/crates/botslides/src/ui_fragments/get_bridge.rs";
const PANELS_RS: &str = "botserver/crates/botslides/src/ui_fragments/panels.rs";

const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[test]
fn import_cap_is_50mb_and_routes_share_presentation_import_body_limit() {
    let policy = read(UPLOAD_POLICY_RS);
    let transport = read(UPLOAD_TRANSPORT_RS);
    let routes = read(ROUTES_RS);
    require_text(
        &policy,
        "static SLIDES_IMPORT_LIMITS: UploadLimits",
        "slides import class exists",
    );
    require_text(&policy, "max_bytes: 50 * 1024 * 1024", "cap is 50 MB");
    require_text(
        &transport,
        "DefaultBodyLimit::max(max_bytes(class))",
        "body_limit resolves to that cap",
    );
    let limits = count_matches(&routes, "upload_policy::body_limit(");
    let classes = count_matches(&routes, "upload_policy::UploadClass::PresentationImport");
    assert!(
        limits >= 4 && classes >= 4,
        "save, element/add, element/update and import resolve PresentationImport body_limit"
    );
    // Note carried from JS: route.rs already applies a 50 MB PresentationImport
    // body_limit to save/element/import; the issue's 2 MB default claim is stale.
}

#[test]
fn only_shipped_size_claim_is_1mb_offline_image_insert() {
    // The JS test read 11_insert_dialog.js directly for the size-limit key.
    // The insert dialog was later split: the shipped claim lives in
    // 11b_insert_fields.js, so the port checks the combined dialog pair.
    let dialog = module("11_insert_dialog.js");
    let fields = module("11b_insert_fields.js");
    assert!(!dialog.is_empty(), "insert dialog module exists");
    let combined = format!("{dialog}\n{fields}");
    require_text(&combined, "slides-insert-file-too-large", "insert dialog uses size-limit key");
    require_text(&combined, "1 MB", "claim is 1 MB for offline insert");
    require_text(&fields, "slides-insert-file-too-large", "size-limit key in insert fields module");

    assert_eq!(LOCALES.len(), 8, "eight locale catalogs checked");
    for locale in LOCALES {
        let text = read(&format!("botlib/locales/{locale}/slides-insert.ftl"));
        require_match(
            &text,
            r"(?m)^slides-insert-file-too-large\s*=",
            &format!("{locale} defines the real catalog key"),
        );
    }
    // Note: no measured baseline table exists in the repo for 10/25/50 MB or
    // 50/150 slides; acceptance criterion 1 remains a CI/browser gap.
}

#[test]
fn media_out_of_model_and_lazy_migration_are_not_shipped() {
    let combined = format!("{}{}{}", read(IMPORT_RS), read(STORAGE_RS), all_slides_js());
    for marker in ["media_url", "object_ref", "store_media", "migrate_media", "lazy_migrate"] {
        forbid_text(&combined, marker, "criterion marker absent");
    }
}

#[test]
fn element_scoped_server_persistence_and_deck_manifest_are_not_shipped() {
    let combined = format!(
        "{}{}{}",
        read(HANDLERS_RS),
        read(ELEMENT_OPS_RS),
        read(STORAGE_RS)
    );
    for marker in ["deck_manifest", "patch_element", "per_element_write", "element_scoped_store"] {
        forbid_text(&combined, marker, "criterion marker absent");
    }
}

#[test]
fn windowed_thumbnails_and_keyed_preview_refresh_are_shipped() {
    let combined = format!("{}{}{}", all_slides_js(), read(GET_BRIDGE_RS), read(PANELS_RS));
    require_all(
        &combined,
        &[
            "NS.visibleRange",
            "NS.reconcile",
            "data-window-total",
            "NS.refreshSlide",
            "data-thumb-key",
        ],
        "window marker present",
    );
}

#[test]
fn element_delta_sync_import_progress_and_degradation_are_not_shipped() {
    let combined = format!("{}{}{}", all_slides_js(), read(ROUTES_RS), read(STORAGE_RS));
    for marker in [
        "element_delta",
        "delta_sync",
        "importProgress",
        "cancelImport",
        "abortImport",
        "slowDevice",
    ] {
        forbid_text(&combined, marker, "criterion marker absent");
    }
}
