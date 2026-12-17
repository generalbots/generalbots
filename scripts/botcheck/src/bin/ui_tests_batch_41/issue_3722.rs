use super::support::OrAssert;
use super::issue_3722_policy::{
    action, classify_part, classify_relationship, classify_target, load_policy, str_list,
};
use super::support::{matches, read};
use serde_json::Value;
use std::collections::BTreeSet;

const MODULE_DIR: &str = "botserver/crates/botsecurity-core/src/office_active_content/";
const PREVIEW: &str = "botserver/crates/botdocs/src/preview/shell.rs";
const EXPORT: &str = "botserver/crates/botdocs/src/handlers_api/export.rs";
const EXPORT_HELPER: &str =
    "botserver/crates/botdocs/src/handlers_api/export_active_content.rs";

#[test]
fn matrix_covers_every_feature_surface_pair_without_duplicates() {
    let policy = load_policy();
    let features = str_list(&policy, "features");
    let surfaces = str_list(&policy, "surfaces");
    let rows = policy
        .get("policy")
        .and_then(Value::as_array)
        .or_assert("policy rows");
    let mut pairs = BTreeSet::new();
    let mut duplicate = String::new();
    for row in rows {
        let key = format!(
            "{}/{}",
            row.get("feature").and_then(Value::as_str).unwrap_or(""),
            row.get("surface").and_then(Value::as_str).unwrap_or("")
        );
        if !pairs.insert(key.clone()) && duplicate.is_empty() {
            duplicate = key;
        }
    }
    let expected = features.len() * surfaces.len();
    assert_eq!(pairs.len(), expected, "policy covers every feature/surface pair");
    assert!(duplicate.is_empty(), "policy has no duplicate pair: {duplicate}");
    assert!(
        features.len() >= 9 && surfaces.len() >= 7,
        "all four Office families share the table"
    );
    assert_eq!(
        policy.get("unknown").and_then(Value::as_str),
        Some("fail_closed"),
        "unknown policy is fail-closed"
    );
    for surface in &surfaces {
        assert_eq!(
            action(&policy, "unknown_type", surface),
            "fail_closed",
            "unknown_type fails closed on {surface}"
        );
    }
    let actions = [
        "preserve_inert",
        "strip",
        "neutralize",
        "refuse",
        "fail_closed",
    ];
    for row in rows {
        let name = row.get("action").and_then(Value::as_str).unwrap_or("");
        assert!(
            actions.contains(&name),
            "every action name is a Rust enum variant: {name}"
        );
    }
    let mut feature_rows: Vec<&Value> = rows.iter().collect();
    for key in ["part_rules", "relationship_rules"] {
        if let Some(list) = policy.get(key).and_then(Value::as_array) {
            feature_rows.extend(list.iter());
        }
    }
    for row in feature_rows {
        let name = row.get("feature").and_then(Value::as_str).unwrap_or("");
        assert!(
            features.iter().any(|feature| feature.as_str() == name),
            "every feature name is a Rust enum variant: {name}"
        );
    }
    for row in rows {
        let name = row.get("surface").and_then(Value::as_str).unwrap_or("");
        assert!(
            surfaces.iter().any(|surface| surface.as_str() == name),
            "every surface name is a Rust enum variant: {name}"
        );
    }
}

#[test]
fn classification_fixtures_match_part_rules() {
    let policy = load_policy();
    let fixtures = [
        ("xl/vbaProject.bin", "macro"),
        ("word/macrosheets/sheet1.xml", "macro"),
        ("word/embeddings/oleObject1.bin", "embedded_object"),
        ("ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx", "embedded_object"),
        ("xl/activeX/activeX1.xml", "embedded_object"),
        ("xl/externalLinks/externalLink1.xml", "external_link"),
        ("xl/connections.xml", "external_link"),
        ("xl/queryTables/queryTable1.xml", "external_link"),
        ("word/afchunk1.mht", "embedded_object"),
        ("Object 1/content.xml", "embedded_object"),
        ("customUI/customUI.xml", "interactive_field"),
        ("xl/calcChain.xml", "calculated_value"),
        ("customXml/item1.xml", "unsupported_metadata"),
        ("word/media/image1.svg", "script"),
        ("word/media/image1.png", "passive"),
        ("word/document.xml", "passive"),
        ("_rels/.rels", "passive"),
        ("META-INF/manifest.xml", "passive"),
        ("mimetype", "passive"),
        ("xl/worksheets/sheet1.bin", "passive"),
        ("xl/unknown.payload", "unknown"),
    ];
    for (name, expected) in fixtures {
        assert_eq!(
            classify_part(&policy, name),
            expected,
            "part {name} classification"
        );
    }
}

#[test]
fn target_fixtures_classify_schemes_and_entities() {
    let policy = load_policy();
    let fixtures = [
        ("https://example.invalid/report", "external"),
        ("//example.invalid/pixel.png", "external"),
        ("file:///C:/temp/a.xlsx", "local_file"),
        ("#bookmark", "internal"),
        ("media/image1.png", "internal"),
        ("mailto:someone@example.invalid", "external"),
        ("javascript:alert(1)", "script"),
        ("java\nscript:alert(1)", "script"),
        ("&#106;avascript:alert(1)", "script"),
        ("data:image/png;base64,iVBORw0KGgo=", "inline_data"),
        ("data:image/svg+xml,<svg onload=alert(1)>", "script"),
        ("data:text/html,<script>alert(1)</script>", "script"),
        ("ms-word:ofe|u|https://example.invalid", "unknown"),
    ];
    for (target, expected) in fixtures {
        assert_eq!(
            classify_target(&policy, target),
            expected,
            "target {} classification",
            target.replace('\n', "\\n")
        );
    }
}

#[test]
fn relationship_fixtures_match_relationship_rules() {
    let policy = load_policy();
    let fixtures = [
        ("hyperlink", "https://example.invalid", "external_link"),
        ("image", "http://example.invalid/pixel.png", "remote_image"),
        ("hyperlink", "#bookmark", "passive"),
        ("image", "media/image1.png", "passive"),
        ("oleObject", "file:///C:/temp/a.bin", "embedded_object"),
        ("altChunk", "https://example.invalid/a.html", "embedded_object"),
        ("hyperlink", "javascript:alert(1)", "script"),
        ("hyperlink", "ms-word:ofe|u|https://example.invalid", "unknown"),
        ("image", "data:image/png;base64,iVBORw0KGgo=", "passive"),
        ("image", "data:image/svg+xml,<svg onload=alert(1)>", "script"),
    ];
    for (rel, target, expected) in fixtures {
        assert_eq!(
            classify_relationship(&policy, rel, target),
            expected,
            "relationship {rel} classification"
        );
    }
}

#[test]
fn policy_actions_match_surface_contract() {
    let policy = load_policy();
    let surfaces = str_list(&policy, "surfaces");
    assert_eq!(action(&policy, "macro", "import"), "strip");
    for surface in &surfaces {
        assert_eq!(
            action(&policy, "macro", surface),
            "strip",
            "all surfaces strip macros ({surface})"
        );
        assert_eq!(
            action(&policy, "embedded_object", surface),
            "strip",
            "all surfaces strip embedded objects ({surface})"
        );
    }
    assert_eq!(action(&policy, "external_link", "import"), "refuse");
    assert_eq!(action(&policy, "external_link", "preview"), "neutralize");
    assert_eq!(action(&policy, "external_link", "export"), "neutralize");
    assert_eq!(action(&policy, "remote_image", "import"), "refuse");
    assert_eq!(action(&policy, "remote_image", "preview"), "strip");
    assert_eq!(
        action(&policy, "calculated_value", "preview"),
        "preserve_inert"
    );
    assert_eq!(
        action(&policy, "interactive_field", "preview"),
        "neutralize"
    );
}

#[test]
fn shipped_rust_wiring_exports_and_classifies_with_fail_closed_paths() {
    let mod_source = read(&format!("{MODULE_DIR}mod.rs"));
    let classify_source = read(&format!("{MODULE_DIR}classify.rs"));
    let html_source = read(&format!("{MODULE_DIR}html.rs"));
    let receipt_source = read(&format!("{MODULE_DIR}receipt.rs"));
    let tests_source = read(&format!("{MODULE_DIR}tests.rs"));
    let preview_source = read(PREVIEW);
    let export_source = read(EXPORT);
    let export_helper = read(EXPORT_HELPER);

    assert!(
        read("botserver/crates/botsecurity-core/src/lib.rs")
            .contains("pub mod office_active_content;"),
        "module exports the policy from lib.rs"
    );
    assert!(
        mod_source.contains("include_str!(\"office_active_content_policy.json\")"),
        "policy JSON is embedded by the module"
    );
    assert!(
        mod_source.contains("fail_closed_table") && mod_source.contains("FailClosed"),
        "policy load has a fail-closed fallback"
    );
    assert!(
        mod_source.contains("map_or(ContentAction::FailClosed"),
        "missing policy rows are fail-closed"
    );
    assert!(
        classify_source.contains("TargetClass::Unknown")
            && classify_source.contains("PartClass::Unknown"),
        "classifier has an explicit unknown target class"
    );
    assert!(
        classify_source.contains("ContentFeature::UnknownType"),
        "unknown inventory entries are refused by the assessment"
    );
    assert!(
        receipt_source.contains("MAX_REPORT_ITEMS")
            && receipt_source.contains("MAX_REPORT_NAME_CHARS"),
        "receipt names and counters are bounded"
    );
    assert!(
        receipt_source.contains("pub preserved")
            && receipt_source.contains("pub omitted")
            && receipt_source.contains("pub unsupported"),
        "receipt serializes a preserved/omitted/unsupported breakdown"
    );
    assert!(
        html_source.contains("ContentFeature::Script") && html_source.contains("event_prefix"),
        "HTML sanitizer has a script and event-handler gate"
    );
    assert!(
        html_source.contains("ContentFeature::RemoteImage"),
        "HTML sanitizer strips remote images"
    );
    assert!(
        html_source.contains("ContentFeature::ExternalLink"),
        "HTML sanitizer neutralizes external links"
    );
    assert!(
        html_source.contains("record_unsupported"),
        "HTML sanitizer has a fail-closed unknown-tag path"
    );
    for source in [&mod_source, &classify_source, &html_source, &receipt_source] {
        assert!(
            !matches(source, r"\b(reqwest|TcpStream|Command::new|std::net)\b"),
            "no network or command execution in the policy module"
        );
    }
    assert!(
        preview_source.contains("assess_office_bytes")
            && preview_source.contains("sanitize_html_fragment"),
        "preview runs the package assessment before conversion"
    );
    assert!(
        preview_source.contains("!assessment.is_allowed()")
            && preview_source.contains("active content policy refused"),
        "preview refuses a failed assessment"
    );
    assert!(
        preview_source.contains("receipt_note")
            && preview_source.contains("Conversion receipt"),
        "preview shows a receipt only when something changed"
    );
    assert!(
        export_helper.contains("sanitize_html_fragment")
            && export_source.contains("export_active_content::sanitize_html"),
        "HTML export sanitizes the document body"
    );
    assert!(
        export_helper.contains("html_to_markdown(&sanitized.html)")
            && export_source.contains("export_active_content::sanitize_markdown"),
        "Markdown export sanitizes before conversion"
    );
    assert!(
        export_helper.contains("html_comment()"),
        "HTML export keeps a bounded receipt comment"
    );

    let test_names = [
        "policy_matrix_covers_every_feature_and_surface",
        "macro_and_embedded_parts_are_classified_and_stripped",
        "external_relationships_are_refused_on_import_and_neutralized_for_preview",
        "remote_images_are_refused_on_import_and_stripped_from_preview",
        "unknown_parts_fail_closed",
        "unknown_target_schemes_fail_closed",
        "script_targets_are_never_treated_as_links",
        "receipt_items_are_bounded",
        "html_removes_scripts_handlers_and_embedded_objects",
        "html_neutralizes_external_links_and_keeps_anchors",
        "html_strips_remote_images_and_svg_data_images",
        "html_strips_remote_css_and_unknown_tags",
        "html_keeps_ordinary_formatting_and_receipt_is_empty",
        "inspecting_a_package_reads_relationships_without_fetching",
    ];
    let missing: Vec<&str> = test_names
        .iter()
        .copied()
        .filter(|name| !tests_source.contains(&format!("fn {name}")))
        .collect();
    assert!(
        missing.is_empty(),
        "Rust unit tests cover classification, reporting and sanitization: {missing:?}"
    );
    let count = tests_source.matches("#[test]").count();
    assert!(count >= 14, "Rust tests are present ({count})");
}
