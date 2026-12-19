//! Product manifest checks carried over from the retired JavaScript sources
//! helper. The deleted JS helper only mapped shipped paths; Rust keeps the
//! product existence and locale checks.

use super::support::{exists, read, slides_module_names};

const RUST_PATHS: &[(&str, &str)] = &[
    ("import", "botserver/crates/botslides/src/pptx/import.rs"),
    ("elementOps", "botserver/crates/botslides/src/handlers/slides/element_ops.rs"),
    ("handlers", "botserver/crates/botslides/src/handlers/slides/mod.rs"),
    ("routes", "botserver/crates/botslides/src/routes.rs"),
    ("storage", "botserver/crates/botslides/src/storage.rs"),
    ("getBridge", "botserver/crates/botslides/src/ui_fragments/get_bridge.rs"),
    ("sidebars", "botserver/crates/botslides/src/ui_fragments/sidebars.rs"),
    ("panels", "botserver/crates/botslides/src/ui_fragments/panels.rs"),
    ("uploadPolicy", "botserver/crates/botsecurity-core/src/upload_policy.rs"),
    ("uploadTransport", "botserver/crates/botsecurity-core/src/upload_transport.rs"),
];

const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[test]
fn sources_manifest_lists_shipped_modules_and_rust_paths() {
    for (_key, rel) in RUST_PATHS {
        assert!(exists(rel), "mapped Rust source must exist: {rel}");
        assert!(
            !read(rel).is_empty(),
            "mapped Rust source is non-empty: {rel}"
        );
    }
    assert_eq!(RUST_PATHS.len(), 10, "expected ten mapped Rust sources");
}

#[test]
fn sources_locales_and_slide_module_directory() {
    assert_eq!(LOCALES.len(), 8, "expected eight locale catalogs");
    for locale in LOCALES {
        let rel = format!("botlib/locales/{locale}/slides-insert.ftl");
        assert!(exists(&rel), "locale catalog must exist: {rel}");
    }

    let names = slides_module_names();
    assert!(!names.is_empty(), "shipped slides module directory is non-empty");
    assert_eq!(names.len(), names.iter().filter(|n| n.ends_with(".js")).count());
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "01_sources lists modules in sorted order");
    for required in ["01_state.js", "13_delta.js"] {
        assert!(names.iter().any(|name| name.as_str() == required), "module present: {required}");
        assert!(!super::support::module(required).is_empty(), "module non-empty: {required}");
    }
}
