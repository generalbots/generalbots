//! Rust port of botui/ui/suite/tests/webtest-slides-large/01_sources.js.
//! The JavaScript support module resolves the shipped slides modules and
//! server source paths. The port pins the same manifest and helper table.

use super::support::{
    exists, require_all, require_text, slides_module_names, suite,
};

const SOURCES_JS: &str = "tests/webtest-slides-large/01_sources.js";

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
    let src = suite(SOURCES_JS);
    require_all(
        &src,
        &[
            "var MODULE_DIR = h.path.join(h.SUITE_DIR, \"slides\", \"modules\");",
            "return \"slides/modules/\" + name;",
            "function readModule(name) {",
            "return h.readFile(\"slides/modules/\" + name);",
            "return h.readRepo(RUST[key]);",
            "function allJs() {",
            "return text.split(needle).length - 1;",
            "return text.indexOf(needle) >= 0;",
            "function modulePathByName(name) {",
            "  return \"slides/modules/\" + name;",
        ],
        "01_sources helper contract",
    );
    require_all(
        &src,
        &[
            "module.exports = {",
            "  SLIDES_MODULES,",
            "  RUST,",
            "  LOCALES,",
            "  readModule,",
            "  rust,",
            "  allJs,",
            "  count,",
            "  has,",
            "  modulePathByName,",
        ],
        "01_sources exports",
    );

    for (key, rel) in RUST_PATHS {
        require_text(
            &src,
            &format!("{key}: \"{rel}\","),
            "01_sources RUST map",
        );
        assert!(exists(rel), "mapped Rust source must exist: {rel}");
        assert!(
            !super::support::read(rel).is_empty(),
            "mapped Rust source is non-empty: {rel}"
        );
    }
    assert_eq!(RUST_PATHS.len(), 10, "expected ten mapped Rust sources");
}

#[test]
fn sources_locales_and_slide_module_directory() {
    let src = suite(SOURCES_JS);
    require_text(
        &src,
        "var LOCALES = [\"en\", \"pt-BR\", \"es\", \"fr\", \"de\", \"ja\", \"ko\", \"zh-CN\"];",
        "01_sources locale table",
    );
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
    require_text(&src, ".filter(function (name) { return name.slice(-3) === \".js\"; })", "JS extension filter");
    require_text(&src, ".sort()", "module sort");
    for required in ["01_state.js", "13_delta.js"] {
        assert!(names.iter().any(|name| name.as_str() == required), "module present: {required}");
        assert!(!super::support::module(required).is_empty(), "module non-empty: {required}");
    }
}
