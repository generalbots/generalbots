use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::forms_controls::{control_create, ControlOptions};
use super::forms_merge::{auto_map, merge_load, merge_run, parse_csv, preview_record, to_records};
use super::forms_model::FormsModel;
use super::forms_security::{
    context_of, protection_disable, protection_enable, protection_guard, redaction_preview,
    should_block, signature_preview, Context,
};
use super::forms_state::Banner;
use super::forms_ui::{
    dialog_button, dialog_el, dialog_field, dialog_i18n, dialog_input, open_templates_dialog,
    BootModel, DialogShell, ShellOptions,
};

const CSV: &str = "name,email,note\r\nAda,ada@example.test,\"hello, world\"\r\n\
                   Bob,bob@example.test,\"line \"\"quoted\"\"\"\r\n\r\n";

fn simple_control(id: &str, label: &str, required: bool) -> super::forms_controls::Control {
    control_create(
        Some("text"),
        ControlOptions {
            id: Some(id.to_string()),
            label: Some(label.to_string()),
            required,
            ..ControlOptions::default()
        },
    )
}

fn parse_csv_records() -> Vec<BTreeMap<String, String>> {
    to_records(&parse_csv(CSV))
}

fn mapping_for_merge() -> BTreeMap<String, String> {
    let mut mapping = BTreeMap::new();
    mapping.insert("name".to_string(), "f1".to_string());
    mapping.insert("email".to_string(), "f2".to_string());
    mapping.insert("note".to_string(), "f3".to_string());
    mapping
}

fn bar_length(html: &str) -> usize {
    let pattern = Regex::new(r">([█]+)<");
    let regex = match pattern {
        Ok(regex) => regex,
        Err(_) => return 0,
    };
    match regex.captures(html).and_then(|caps| caps.get(1)) {
        Some(found) => found.as_str().chars().count(),
        None => 0,
    }
}

#[test]
fn parse_csv_handles_quoted_cells_escapes_crlf_and_blank_tail() {
    let parsed = parse_csv(CSV);
    assert_eq!(parsed.headers.join("|"), "name|email|note");
    assert_eq!(parsed.rows.len(), 2);
    assert_eq!(parsed.rows[0].get(2).map(String::as_str), Some("hello, world"));
    assert_eq!(parsed.rows[1].get(2).map(String::as_str), Some("line \"quoted\""));
    assert!(parse_csv("").headers.is_empty());
}

#[test]
fn to_records_maps_headers_to_cells_with_empty_defaults() {
    let records = parse_csv_records();
    assert_eq!(records[0].get("name").map(String::as_str), Some("Ada"));
    assert_eq!(
        records[1].get("email").map(String::as_str),
        Some("bob@example.test")
    );
    let short = to_records(&parse_csv("a,b\n1\n"));
    assert_eq!(short[0].get("a").map(String::as_str), Some("1"));
    assert_eq!(short[0].get("b").map(String::as_str), Some(""));
}

#[test]
fn auto_map_matches_field_labels_case_insensitively() {
    let fields = vec![
        simple_control("f1", "Name", false),
        simple_control("f2", "Email", false),
    ];
    let headers = vec![
        "name".to_string(),
        "email".to_string(),
        "note".to_string(),
    ];
    let mapping = auto_map(&headers, &fields);
    assert_eq!(mapping.get("name").map(String::as_str), Some("f1"));
    assert_eq!(mapping.get("email").map(String::as_str), Some("f2"));
    assert_eq!(mapping.get("note").map(String::as_str), Some(""));
}

#[test]
fn preview_record_clamps_navigation_and_handles_empty_source() {
    let records = vec![json!({"a": 1}), json!({"a": 2})];
    assert_eq!(preview_record(&records, 9).0, 1);
    assert_eq!(preview_record(&records, -4).0, 0);
    let (index, record) = preview_record(&records, 1);
    assert_eq!(index, 1);
    assert_eq!(record.map(|item| item["a"].clone()), Some(json!(2)));
    let empty: Vec<Value> = Vec::new();
    let (empty_index, empty_record) = preview_record(&empty, 0);
    assert_eq!(empty_index, 0);
    assert!(empty_record.is_none());
}

#[test]
fn merge_run_reports_per_record_missing_required_fields() {
    let fields = vec![
        simple_control("f1", "Name", false),
        simple_control("f2", "Email", false),
        simple_control("f3", "Note", true),
    ];
    let mut records = parse_csv_records();
    let mapping = mapping_for_merge();
    let outcome = merge_run(&records, &fields, &mapping);
    assert_eq!(outcome.count, 2);
    assert!(outcome.missing.is_empty());
    assert!(outcome.text.contains("Name: Ada"));
    assert!(outcome.text.contains("Note: hello, world"));
    assert_eq!(outcome.text.matches("Name:").count(), 2);
    if let Some(record) = records.get_mut(1) {
        record.insert("note".to_string(), String::new());
    }
    let with_gap = merge_run(&records, &fields, &mapping);
    assert_eq!(with_gap.missing.len(), 1);
    assert_eq!(with_gap.missing[0].index, 1);
    assert_eq!(with_gap.missing[0].label, "Note");
}

#[test]
fn merge_load_stores_csv_resets_navigation_and_auto_maps() {
    let mut model = FormsModel::new();
    model.make_article("doc-M");
    model.state.controls = vec![simple_control("f1", "Name", false)];
    model.state.record_index = 7;
    let loaded = match merge_load(&mut model, CSV) {
        Ok(load) => load,
        Err(_) => super::forms_merge::MergeLoad {
            records: Vec::new(),
            headers: Vec::new(),
        },
    };
    assert_eq!(loaded.records.len(), 2);
    assert_eq!(loaded.headers.len(), 3);
    assert_eq!(model.state.csv_text, CSV);
    assert_eq!(model.state.record_index, 0);
    assert_eq!(model.state.mapping.get("name").map(String::as_str), Some("f1"));
    assert!(model.storage.contains_key("docs2427:doc-M:state"));
}

#[test]
fn dialog_primitives_emit_data_i18n_metadata() {
    let element = dialog_el("div", "<cls>");
    assert_eq!(element.tag_name, "DIV");
    assert_eq!(element.class_name, "<cls>");
    let mut node = dialog_el("span", "");
    dialog_i18n(&mut node, "some.key", "<fallback>");
    assert_eq!(node.get_attribute("data-i18n").as_deref(), Some("some.key"));
    assert_eq!(node.text_content, "<fallback>");
    let button = dialog_button("some.key", "<close>", true);
    assert_eq!(button.get_attribute("type").as_deref(), Some("button"));
    assert_eq!(button.get_attribute("data-i18n").as_deref(), Some("some.key"));
    assert!(button.class_name.contains("gb-forms-btn-primary"));
    let input = dialog_input("textarea", "some.key", "<hint>", Some("<value>"));
    assert_eq!(
        input.get_attribute("data-i18n-placeholder").as_deref(),
        Some("some.key")
    );
    assert_eq!(input.placeholder, "<hint>");
    assert_eq!(input.value, "<value>");
    let field = dialog_field("some.key", "<label>", input);
    assert!(field.children.iter().any(|child| {
        child.tag_name == "TEXTAREA" && child.value == "<value>"
    }));
    assert_eq!(field.get_attribute("data-i18n").as_deref(), Some("some.key"));
}

#[test]
fn dialog_shell_is_accessible_focus_trapped_and_closable() {
    let mut shell = DialogShell::new(ShellOptions {
        title_key: "k",
        title_fallback: "<title>",
        preview: true,
    });
    assert_eq!(shell.root.get_attribute("role").as_deref(), Some("dialog"));
    assert_eq!(
        shell.root.get_attribute("aria-modal").as_deref(),
        Some("true")
    );
    assert_eq!(shell.heading.class_name, "gb-forms-dialog-title");
    let labelled_by = match shell.heading.attrs.get("id") {
        Some(id) => id.clone(),
        None => String::new(),
    };
    assert_eq!(
        shell.root.get_attribute("aria-labelledby").as_deref(),
        Some(labelled_by.as_str())
    );
    assert_eq!(shell.heading.text_content, "<title>");
    assert_eq!(
        shell.status.get_attribute("role").as_deref(),
        Some("status")
    );
    assert_eq!(
        shell.status.get_attribute("aria-live").as_deref(),
        Some("polite")
    );
    assert_eq!(shell.local_note_count, 1);
    assert_eq!(shell.preview_note_count, 1);
    assert_eq!(shell.backdrop_parent, Some("body"));
    shell.append_body_button("other");
    let buttons = shell.all_buttons();
    let close_button = match buttons.last() {
        Some(button) => button.clone(),
        None => String::new(),
    };
    shell.active_element = Some("other".to_string());
    shell.keydown("Tab", false);
    assert_eq!(shell.active_element.as_deref(), Some(close_button.as_str()));
    shell.keydown("Escape", false);
    assert!(shell.backdrop_parent.is_none());
}

#[test]
fn template_gallery_dialog_renders_real_template_cards() {
    let mut gallery = open_templates_dialog();
    assert_eq!(gallery.cards.len(), 5);
    assert_eq!(gallery.cards[0], "blank");
    gallery.close();
    assert!(gallery.cards.is_empty());
}

#[test]
fn signature_preview_escapes_signer_and_stays_labelled() {
    let html = signature_preview("<signer>");
    assert!(html.contains("gb-forms-signature"));
    assert!(html.contains("&lt;signer&gt;"));
    assert!(html.contains("gb-forms-preview-note"));
}

#[test]
fn redaction_preview_retains_original_text_and_caps_bars() {
    let html = redaction_preview("secret");
    assert!(html.contains("data-form-original=\"secret\""));
    assert!(html.contains("gb-forms-redaction"));
    assert_eq!(bar_length(&html), 6);
    let capped = redaction_preview("abcdefghijklmnopqrstuvwxyz");
    assert_eq!(bar_length(&capped), 16);
}

#[test]
fn protection_enable_disable_never_persists_password() {
    let mut model = FormsModel::new();
    model.make_article("doc-P");
    protection_enable(&mut model, "<secret-password>");
    assert!(model.state.protect.enabled);
    assert_eq!(model.state.protect.password_preview, "set");
    let stored = match model.storage.get("docs2427:doc-P:state") {
        Some(raw) => raw.as_str(),
        None => "",
    };
    assert!(!stored.contains("<secret-password>"));
    protection_disable(&mut model);
    assert!(!model.state.protect.enabled);
    assert_eq!(model.state.protect.password_preview, "");
}

#[test]
fn should_block_is_pure_form_and_comment_gating_contract() {
    assert!(should_block(true, Context { is_form: false, is_comment: false }));
    assert!(!should_block(true, Context { is_form: true, is_comment: false }));
    assert!(!should_block(true, Context { is_form: false, is_comment: true }));
    assert!(!should_block(true, Context { is_form: true, is_comment: true }));
    assert!(!should_block(false, Context { is_form: false, is_comment: false }));
}

#[test]
fn context_of_classifies_form_and_comment_targets() {
    let mut form_attrs = BTreeMap::new();
    form_attrs.insert("data-gb-form-control".to_string(), "1".to_string());
    let form = context_of(&form_attrs, &[]);
    assert!(form.is_form);
    assert!(!form.is_comment);
    let comment = context_of(&BTreeMap::new(), &["gb-comment"]);
    assert!(comment.is_comment);
    assert!(!comment.is_form);
    let plain = context_of(&BTreeMap::new(), &[]);
    assert!(!plain.is_form);
    assert!(!plain.is_comment);
}

#[test]
fn guard_prevents_ordinary_edits_and_announces_through_status() {
    let mut model = FormsModel::new();
    model.make_article("doc-G");
    protection_enable(&mut model, "<pw>");
    let ordinary = protection_guard(
        &mut model,
        Context {
            is_form: false,
            is_comment: false,
        },
    );
    assert!(ordinary.prevented);
    match model.status_region.as_ref() {
        Some(status) => {
            assert_eq!(status.role, "status");
            assert_eq!(status.aria_live, "polite");
            assert!(status.text.contains("protected"));
        }
        None => assert!(false, "status region created"),
    }
    let form = protection_guard(
        &mut model,
        Context {
            is_form: true,
            is_comment: false,
        },
    );
    assert!(!form.prevented);
}

#[test]
fn protect_banner_is_inserted_before_article_and_removed() {
    let mut model = FormsModel::new();
    model.make_article("doc-B");
    assert!(!super::forms_security::apply_protection_banner(&mut model));
    protection_enable(&mut model, "<pw>");
    let banner = match model.banner.as_ref() {
        Some(banner) => banner.clone(),
        None => Banner {
            id: String::new(),
            role: String::new(),
            aria_live: String::new(),
            text: String::new(),
        },
    };
    assert_eq!(banner.id, "docs-forms-protect-banner");
    assert_eq!(banner.role, "status");
    assert_eq!(banner.aria_live, "polite");
    let banner_position = model
        .top_children
        .iter()
        .position(|child| child == "docs-forms-protect-banner");
    let article_position = model.top_children.iter().position(|child| child == "article");
    match (banner_position, article_position) {
        (Some(banner_at), Some(article_at)) => {
            assert_eq!(banner_at + 1, article_at);
        }
        _ => assert!(false, "banner immediately precedes article"),
    }
    protection_disable(&mut model);
    assert!(model.banner.is_none());
}

#[test]
fn boot_installs_guards_and_delegates_every_forms_action() {
    let mut boot = BootModel::new(false, "loading");
    assert_eq!(boot.listener_count("click"), 0);
    boot.dom_content_loaded();
    assert_eq!(boot.listener_count("click"), 1);
    assert_eq!(boot.listener_count("beforeinput"), 1);
    assert_eq!(boot.listener_count("paste"), 1);
    assert_eq!(boot.toggle_aria_pressed, "false");
    for (action, open_name) in [
        ("templates", "openTemplates"),
        ("controls", "openControls"),
        ("merge", "openMerge"),
        ("sign", "openSign"),
        ("protect", "openProtect"),
    ] {
        boot.set_dialog_handler(open_name, action);
        let opened = boot.click_trigger(action);
        assert_eq!(opened.as_deref(), Some(action));
    }
}
