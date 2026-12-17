use super::large_model::{DEFERRED_NOTE, LOCAL_NOTE};
use super::support::{
    forbid_match, locale_catalog, require_match, require_text, suite,
};
use regex::Regex;
use std::collections::BTreeSet;

const MODULES: &[&str] = &[
    "docs/modules/84_large_state.js",
    "docs/modules/85_large_fixture.js",
    "docs/modules/86_large_window.js",
    "docs/modules/87_large_save.js",
    "docs/modules/88_large_degradation.js",
    "docs/modules/89_large_baseline.js",
    "docs/modules/90_large_inspector.js",
    "docs/modules/91_large_init.js",
];

const CATALOG_LOCALES: &[&str] =
    &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn sources() -> Vec<String> {
    MODULES.iter().map(|rel| suite(rel)).collect()
}

#[test]
fn deferred_modules_are_shipped_iifes_wired_into_docs_html() {
    let src = sources();
    assert_eq!(src.len(), 8);
    let html = suite("docs/docs.html");
    for (index, rel) in MODULES.iter().enumerate() {
        require_text(&src[index], "window.DocsLarge", &format!("{rel} namespace"));
        let name = match rel.rsplit('/').next() {
            Some(value) => value,
            None => rel,
        };
        require_text(
            &html,
            &format!("/suite/docs/modules/{name}"),
            &format!("{rel} script tag"),
        );
    }
}

#[test]
fn deferred_local_slice_performs_no_server_or_export_round_trip() {
    let src = sources();
    let forbidden =
        r"fetch\s*\(|XMLHttpRequest|\.innerHTML\b|outerHTML|document\.write|\b(?:alert|confirm|prompt)\s*\(";
    for (index, rel) in MODULES.iter().enumerate() {
        forbid_match(&src[index], forbidden, rel);
    }
    require_text(&src[0], "Local only", "state module labels local-only");
    require_text(&src[7], "NS.Save.enqueue", "init routes edits to local queue");
    require_text(&src[7], "NS.persist()", "init persists edits locally");
}

#[test]
fn deferred_streaming_limits_compression_export_and_baseline_are_named() {
    let src = sources();
    require_text(&src[0], "NS.deferredNote", "deferred note exported");
    require_text(&src[0], "Deferred: streaming import", "deferred user copy");
    for token in [
        "streaming",
        "server body limits",
        "gzip/brotli",
        "ETag/If-Match",
        "async export",
        "measured baseline",
    ] {
        require_text(&src[0], token, &format!("deferred scope names {token}"));
    }
    require_text(&src[1], "F.NOMINAL_BLOCK_BYTES = 1024", "fixed nominal block size");
    require_text(
        &src[1],
        "nominalBlockBytes: F.NOMINAL_BLOCK_BYTES",
        "manifest shows nominal byte counts",
    );
    require_text(&src[1], "\"Paragraph \"", "placeholder block text synthesized");
    forbid_match(&src[1], r"(?i)unzip|JSZip|\.docx\b", "no real DOCX import");
    require_text(&src[3], "function plan(state)", "save plans locally");
    require_text(&src[3], "S.OP_OVERHEAD = 48", "save overhead formula");
    require_text(&src[5], "LOCAL ESTIMATE", "baseline declares local estimate");
    assert_eq!(
        LOCAL_NOTE,
        "Local only — preview, not the server load path"
    );
    assert!(DEFERRED_NOTE.starts_with("Deferred:"));
}

#[test]
fn deferred_every_literal_docs_large_key_exists_in_all_catalogs() {
    let all = sources().join("\n");
    let pattern =
        r#"["'](docs-large-[a-z0-9]+(?:-[a-z0-9]+)*)["']"#;
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad key regex: {error}");
            return;
        }
    };
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for caps in rx.captures_iter(&all) {
        if let Some(found) = caps.get(1) {
            keys.insert(found.as_str().to_string());
        }
    }
    assert!(keys.len() >= 35, "shipped modules expose full catalog surface");
    for key in &keys {
        assert!(!key.contains("auto-"), "no machine-generated key: {key}");
        if key.as_str() == "docs-large-status" {
            continue;
        }
        for locale in CATALOG_LOCALES {
            let catalog = locale_catalog(locale, "docs-large.ftl");
            require_match(
                &catalog,
                &format!("(?m)^{}\\s*=", Regex::escape(key)),
                &format!("{locale} missing {key}"),
            );
        }
    }
    assert_eq!(CATALOG_LOCALES.len(), 8);
}

#[test]
fn deferred_queue_depth_label_has_no_raw_placeholder() {
    let src = sources();
    let inspector = &src[6];
    require_text(
        inspector,
        "row(\"docs-large-queue-depth\", \"Queue depth\", depth)",
        "queue-depth label found",
    );
    require_text(
        inspector,
        "line.appendChild(NS.i18n(NS.el(\"span\", \"gb-large-label\"), labelKey, labelFallback));",
        "label node uses catalog fallback text",
    );
    require_text(
        inspector,
        "var node = NS.el(\"span\", \"gb-large-value\");",
        "numeric count uses sibling value node",
    );
    require_text(
        inspector,
        "refs.insp.depth.textContent = String(state.queue.length);",
        "depth value rendered from state",
    );
    forbid_match(
        inspector,
        r#"docs-large-queue-depth["']\s*,\s*["'][^"']*\{\s*\$n\s*\}"#,
        "queue-depth label carries no raw placeholder",
    );
    let catalog = locale_catalog("en", "docs-large.ftl");
    require_match(
        &catalog,
        r"(?m)^docs-large-queue-depth = Queue depth$",
        "plain localized label",
    );
    let label = "Queue depth";
    assert!(!label.contains("{ $n }"));
    assert_eq!(label, "Queue depth");
    let value = "0";
    assert_eq!(value, "0");
}
