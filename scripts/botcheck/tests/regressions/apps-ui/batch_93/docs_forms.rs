use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::forms_model::FormsModel;
use super::forms_state::{
    default_state, esc, focus_move, load_state_value, state_to_string, substitute, tr, uid,
    FocusResult, Translator,
};
use super::forms_templates::{
    template_build_html, template_name, template_search, templates_all,
};
use super::support::{parse_json, require_match, require_text, suite};


#[test]
fn ten_real_modules_load_in_order_and_export_namespace() {
    let modules = [
        "docs/modules/58_forms_state.js",
        "docs/modules/59_forms_templates.js",
        "docs/modules/60_forms_controls.js",
        "docs/modules/61_forms_merge.js",
        "docs/modules/62_forms_dialog_shell.js",
        "docs/modules/63_forms_dialog_templates.js",
        "docs/modules/64_forms_dialog_merge.js",
        "docs/modules/65_forms_dialog_security.js",
        "docs/modules/66_forms_protection.js",
        "docs/modules/67_forms_init.js",
    ];
    let mut all = String::new();
    for module in modules {
        let source = suite(module);
        require_text(&source, "\"use strict\";", module);
        all.push_str(&source);
        all.push('\n');
    }
    require_text(&all, "var PREFIX = \"docs2427:\";", "DocsForms prefix");
    require_text(&all, "NS.PREFIX = PREFIX;", "DocsForms prefix export");
    for name in [
        "substitute", "tr", "esc", "uid", "readStore", "writeStore", "defaultState",
        "loadState", "persist", "ensureStatus", "status", "statusKey", "focusMove",
        "getArticle", "docId", "docKey", "localNote", "previewNote",
    ] {
        require_match(&all, &format!(r"NS\.{name}\s*="), "function export");
    }
    for name in [
        "templates", "controls", "merge", "dialog", "dialogs", "security", "protection",
    ] {
        require_text(
            &all,
            &format!("NS.{name} = NS.{name}"),
            "namespace object export",
        );
    }
}

#[test]
fn default_state_is_complete_deterministic_snapshot() {
    let a = default_state();
    let b = default_state();
    assert_eq!(state_to_string(&a), state_to_string(&b));
    assert_eq!(a.selected_template, "");
    assert_eq!(a.csv_text, "");
    assert_eq!(a.merged, "");
    assert!(a.controls.is_empty());
    assert!(a.redactions.is_empty());
    assert!(a.mapping.is_empty());
    assert_eq!(a.record_index, 0);
    assert!(a.signature.is_none());
    assert!(!a.protect.enabled);
    assert_eq!(a.protect.password_preview, "");
}

#[test]
fn esc_escapes_all_five_html_sensitive_characters() {
    assert_eq!(esc("a&<>\"'"), "a&amp;&lt;&gt;&quot;&#39;");
}

#[test]
fn substitute_handles_named_bare_and_whitespace_placeholders() {
    let mut both = BTreeMap::new();
    both.insert("label".to_string(), "<L>".to_string());
    both.insert("name".to_string(), "<N>".to_string());
    assert_eq!(substitute("{ $label }:{name}", Some(&both)), "<L>:<N>");
    let mut spaced = BTreeMap::new();
    spaced.insert("x".to_string(), "7".to_string());
    assert_eq!(substitute("{  $x  }", Some(&spaced)), "7");
    let mut other = BTreeMap::new();
    other.insert("other".to_string(), "1".to_string());
    assert_eq!(substitute("{missing}", Some(&other)), "{missing}");
    assert_eq!(substitute("{x}", None), "{x}");
    for value in ["$&", "$$", "$'"] {
        let mut literal = BTreeMap::new();
        literal.insert("x".to_string(), value.to_string());
        assert_eq!(substitute("{x}", Some(&literal)), value);
    }
}

#[test]
fn tr_prefers_gbt_and_applies_params_to_fallback() {
    assert_eq!(
        tr("k", "fb", None, Translator::Constant("<translated>")),
        "<translated>"
    );
    let mut params = BTreeMap::new();
    params.insert("v".to_string(), "<x>".to_string());
    assert_eq!(
        tr("k", "V={ $v }", Some(&params), Translator::EchoFallback),
        "V=<x>"
    );
    assert_eq!(
        tr("k", "fb", None, Translator::EchoFallback),
        "fb"
    );
    assert_eq!(tr("only-key", "", None, Translator::Missing), "only-key");
}

#[test]
fn uid_is_deterministic_with_stubbed_random_source() {
    assert_eq!(uid("ctl", true), "ctl-aaaaaaaa");
    assert_eq!(uid("red", true), "red-aaaaaaaa");
    assert_eq!(uid("ctl", false), uid("ctl", false));
    assert!(uid("ctl", false).starts_with("ctl-"));
}

#[test]
fn doc_id_and_doc_key_resolve_article_title_and_fallback() {
    let mut model = FormsModel::new();
    assert_eq!(model.doc_id(), "current");
    assert_eq!(model.doc_key("state"), "docs2427:current:state");
    model.make_article("doc-7");
    assert_eq!(model.doc_id(), "doc-7");
    assert_eq!(model.doc_key("state"), "docs2427:doc-7:state");
    model.title_value = Some("<title-value>".to_string());
    model.remove_article();
    assert_eq!(model.doc_id(), "<title-value>");
    assert!(model.article_detached);
}

#[test]
fn local_note_and_preview_note_resolve_through_translator() {
    let model = FormsModel::new();
    assert!(model.local_note().starts_with("Local only"));
    assert!(model.preview_note().starts_with("Preview only"));
}

#[test]
fn read_store_and_write_store_round_trip_scoped_key() {
    let mut model = FormsModel::new();
    model.make_article("doc-A");
    assert!(model.write_store("x", &json!({"a": 1})));
    assert_eq!(
        model.storage.get("docs2427:doc-A:x").map(String::as_str),
        Some("{\"a\":1}")
    );
    let value = model.read_store("x", None);
    assert_eq!(
        value.as_ref().map(|item| item["a"].clone()),
        Some(json!(1))
    );
    model.set_raw("x", "{malformed");
    assert_eq!(
        model.read_store("x", Some(json!("<fallback>"))),
        Some(json!("<fallback>"))
    );
}

#[test]
fn load_state_normalises_malformed_stored_fields() {
    let mut model = FormsModel::new();
    model.make_article("doc-N");
    model.set_stored_state(&json!({
        "selectedTemplate": 42,
        "controls": "not-an-array",
        "csvText": null,
        "mapping": [],
        "recordIndex": "x",
        "merged": 7,
        "signature": "signed",
        "redactions": {},
        "protect": {"enabled": "yes", "passwordPreview": 5}
    }));
    let state = model.load_state();
    assert_eq!(state.selected_template, "");
    assert_eq!(state.csv_text, "");
    assert_eq!(state.merged, "");
    assert!(state.controls.is_empty());
    assert!(state.redactions.is_empty());
    assert!(state.mapping.is_empty());
    assert_eq!(state.record_index, 0);
    assert!(state.signature.is_none());
    assert!(!state.protect.enabled);
    assert_eq!(state.protect.password_preview, "");
    model.set_stored_state(&json!({
        "selectedTemplate": "letter",
        "controls": [{"id": "c1"}],
        "recordIndex": 3,
        "protect": {"enabled": true, "passwordPreview": "set"}
    }));
    let valid = model.load_state();
    assert_eq!(valid.selected_template, "letter");
    assert_eq!(valid.controls.len(), 1);
    assert_eq!(valid.record_index, 3);
    assert!(valid.protect.enabled);
    assert_eq!(
        load_state_value(None).selected_template,
        default_state().selected_template
    );
}

#[test]
fn focus_move_closes_on_escape_and_wraps_tab() {
    let keys = ["a", "b", "c"];
    assert_eq!(
        focus_move(&keys, "a", "Escape", false),
        FocusResult::Close
    );
    assert_eq!(
        focus_move(&keys, "b", "Tab", false),
        FocusResult::Focus { index: 2, key: "c".to_string() }
    );
    assert_eq!(
        focus_move(&keys, "a", "Tab", true),
        FocusResult::Focus { index: 2, key: "c".to_string() }
    );
    assert_eq!(
        focus_move(&keys, "unknown", "Tab", false),
        FocusResult::Focus { index: 1, key: "b".to_string() }
    );
    assert_eq!(
        focus_move(&[], "a", "Tab", false),
        FocusResult::None
    );
    assert_eq!(
        focus_move(&keys, "a", "Enter", false),
        FocusResult::None
    );
}

#[test]
fn template_gallery_enumerates_and_searches_names() {
    let all = templates_all();
    assert_eq!(all.len(), 5);
    assert_eq!(
        all.iter().map(|item| item.id).collect::<Vec<_>>().join("|"),
        "blank|letter|meeting|report|invoice"
    );
    assert!(template_name(&all[0]).starts_with("Blank"));
    assert_eq!(template_search("").len(), 5);
    assert_eq!(
        template_search("LETTER")
            .iter()
            .map(|item| item.id)
            .collect::<Vec<_>>()
            .join(""),
        "letter"
    );
    assert!(template_search("<none>").is_empty());
    let fresh = templates_all();
    assert!(!std::ptr::eq(all.as_ptr(), fresh.as_ptr()));
}

#[test]
fn build_html_produces_structural_placeholders() {
    assert_eq!(template_build_html(None), "<p><br></p>");
    let all = templates_all();
    let letter = &all[1];
    let html = template_build_html(Some(letter));
    assert!(html.contains("<h2>"));
    assert_eq!(html.matches("data-gb-form-control=\"1\"").count(), 2);
    assert!(html.contains("<p>"));
}

#[test]
fn apply_inserts_placeholder_html_and_records_selection() {
    let mut model = FormsModel::new();
    let all = templates_all();
    let letter = all[1].clone();
    model.make_article("doc-9");
    assert!(model.apply_template(&letter));
    let (position, html) = match model.insertions.first() {
        Some(pair) => (pair.0.as_str(), pair.1.as_str()),
        None => ("", ""),
    };
    assert_eq!(position, "beforeend");
    assert_eq!(html, template_build_html(Some(&letter)));
    assert_eq!(model.state.selected_template, "letter");
    let stored = match model.storage.get("docs2427:doc-9:state") {
        Some(raw) => parse_json(raw),
        None => Value::Null,
    };
    assert_eq!(stored["selectedTemplate"], json!("letter"));
    let mut fresh = FormsModel::new();
    assert!(!fresh.apply_template(&letter));
}

