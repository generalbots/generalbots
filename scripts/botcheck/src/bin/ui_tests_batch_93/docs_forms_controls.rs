use std::collections::BTreeMap;

use super::forms_controls::{
    control_attrs, control_create, control_render, control_to_attr_map, parse_from_attributes,
    sync_from_dom, type_name, validate, validate_all, ControlOptions, FormValue, OptionsInput,
    PatchValue, CONTROL_TYPES,
};
use super::forms_model::FormsModel;

#[test]
fn control_type_catalogue_and_type_name_fallback() {
    assert_eq!(
        CONTROL_TYPES
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>()
            .join("|"),
        "text|dropdown|date|checkbox|repeat"
    );
    assert_eq!(type_name("text"), "Plain text");
    assert_eq!(type_name("repeat"), "Repeating section");
    assert_eq!(type_name("<unknown>"), "<unknown>");
}

#[test]
fn create_normalizes_options_and_keeps_explicit_fields() {
    let descriptor = control_create(
        Some("dropdown"),
        ControlOptions {
            id: Some("d1".to_string()),
            label: Some("<lbl>".to_string()),
            options: Some(OptionsInput::Text("A, B\nC".to_string())),
            value: Some("B".to_string()),
            required: true,
            placeholder: Some("<ph>".to_string()),
        },
    );
    assert_eq!(descriptor.id, "d1");
    assert_eq!(descriptor.typ, "dropdown");
    assert_eq!(descriptor.options.join("|"), "A|B|C");
    assert_eq!(descriptor.value, "B");
    assert!(descriptor.required);
    assert_eq!(descriptor.placeholder, "<ph>");
    let plain = control_create(None, ControlOptions::default());
    assert!(plain.id.starts_with("ctl-"));
    assert_eq!(plain.typ, "text");
    assert!(plain.options.is_empty());
    assert!(!plain.required);
    assert_eq!(plain.value, "");
}

#[test]
fn attrs_and_render_carry_metadata_and_escape_labels() {
    let descriptor = control_create(
        Some("dropdown"),
        ControlOptions {
            id: Some("d1".to_string()),
            label: Some("<lbl>".to_string()),
            options: Some(OptionsInput::List(vec!["A".to_string(), "B".to_string()])),
            value: Some("B".to_string()),
            required: true,
            placeholder: None,
        },
    );
    let attrs_map = control_attrs(&descriptor);
    for token in [
        "data-gb-form-control=\"1\"",
        "data-form-id=\"d1\"",
        "data-form-type=\"dropdown\"",
        "data-form-label=\"&lt;lbl&gt;\"",
        "data-form-options=\"A,B\"",
        "data-form-default=\"B\"",
        "data-form-required=\"true\"",
    ] {
        assert!(attrs_map.contains(token), "missing attribute token: {token}");
    }
    let html = control_render(&descriptor);
    assert!(html.contains("gb-forms-control-dropdown"));
    assert!(html.contains("<span class=\"gb-forms-control-label\">"));
    assert!(html.contains("<span class=\"gb-forms-control-value\">B</span>"));
}

#[test]
fn display_picks_deterministic_sentinel_per_control_kind() {
    let checked = control_create(
        Some("checkbox"),
        ControlOptions {
            value: Some("true".to_string()),
            ..ControlOptions::default()
        },
    );
    assert!(control_render(&checked).contains(">[x]</span>"));
    let unchecked = control_create(
        Some("checkbox"),
        ControlOptions {
            value: Some("false".to_string()),
            ..ControlOptions::default()
        },
    );
    assert!(control_render(&unchecked).contains(">[ ]</span>"));
    assert!(control_render(&control_create(Some("repeat"), ControlOptions::default()))
        .contains(">\u{2026}</span>"));
    let text = control_create(
        Some("text"),
        ControlOptions {
            placeholder: Some("<ph>".to_string()),
            ..ControlOptions::default()
        },
    );
    assert!(control_render(&text).contains(">&lt;ph&gt;</span>"));
}

#[test]
fn parse_from_element_round_trips_rendered_control() {
    let original = control_create(
        Some("date"),
        ControlOptions {
            id: Some("c-9".to_string()),
            label: Some("<date>".to_string()),
            options: None,
            value: Some("2026-01-01".to_string()),
            required: true,
            placeholder: Some("<ph>".to_string()),
        },
    );
    let attrs_map = control_to_attr_map(&original);
    let parsed = match parse_from_attributes(&attrs_map) {
        Some(control) => control,
        None => control_create(None, ControlOptions::default()),
    };
    assert_eq!(parsed.id, "c-9");
    assert_eq!(parsed.typ, "date");
    assert_eq!(parsed.label, "<date>");
    assert_eq!(parsed.value, "2026-01-01");
    assert!(parsed.required);
    assert_eq!(parsed.placeholder, "<ph>");
}

#[test]
fn validate_rejects_empty_required_and_accepts_filled() {
    let required = control_create(
        Some("text"),
        ControlOptions {
            id: Some("r1".to_string()),
            label: Some("<name>".to_string()),
            required: true,
            ..ControlOptions::default()
        },
    );
    let empty = validate(&required, Some(FormValue::Text("   ".to_string())));
    assert!(!empty.ok);
    assert_eq!(empty.key, Some("docs-forms-control-missing-required"));
    assert_eq!(empty.label.as_deref(), Some("<name>"));
    assert!(validate(&required, Some(FormValue::Text("<filled>".to_string()))).ok);
    let box_control = control_create(
        Some("checkbox"),
        ControlOptions {
            id: Some("b1".to_string()),
            required: true,
            ..ControlOptions::default()
        },
    );
    assert!(!validate(&box_control, Some(FormValue::Text("false".to_string()))).ok);
    assert!(validate(&box_control, Some(FormValue::Text("true".to_string()))).ok);
    assert!(validate(
        &control_create(Some("text"), ControlOptions::default()),
        Some(FormValue::Text("  ".to_string()))
    )
    .ok);
    let mut values = BTreeMap::new();
    values.insert("r1".to_string(), FormValue::Text(String::new()));
    values.insert("b1".to_string(), FormValue::Bool(false));
    let errors = validate_all(&[required, box_control], &values);
    assert_eq!(errors.len(), 2);
}

#[test]
fn sync_from_dom_reads_controls_in_document_order() {
    let host = vec![
        control_to_attr_map(&control_create(
            Some("text"),
            ControlOptions {
                id: Some("c1".to_string()),
                label: Some("<one>".to_string()),
                ..ControlOptions::default()
            },
        )),
        control_to_attr_map(&control_create(
            Some("dropdown"),
            ControlOptions {
                id: Some("c2".to_string()),
                label: Some("<two>".to_string()),
                ..ControlOptions::default()
            },
        )),
    ];
    let found = sync_from_dom(&host);
    let mut model = FormsModel::new();
    model.state.controls = found.clone();
    assert_eq!(found.len(), 2);
    assert_eq!(model.state.controls.len(), 2);
    assert_eq!(found[0].id, "c1");
    assert_eq!(found[1].id, "c2");
}

#[test]
fn insert_records_control_html_and_persists_state() {
    let mut model = FormsModel::new();
    model.make_article("doc-ctl");
    let descriptor = match model.insert_control("date", true) {
        Some(control) => control,
        None => control_create(None, ControlOptions::default()),
    };
    assert_eq!(descriptor.typ, "date");
    let html = match model.insertions.first() {
        Some(pair) => pair.1.as_str(),
        None => "",
    };
    assert!(html.contains("data-form-type=\"date\""));
    assert!(model.storage.contains_key("docs2427:doc-ctl:state"));
    assert!(model.insert_control("text", false).is_none());
}

#[test]
fn update_in_dom_patches_attributes_through_render_path() {
    let mut model = FormsModel::new();
    let mut host = vec![control_to_attr_map(&control_create(
        Some("dropdown"),
        ControlOptions {
            id: Some("u1".to_string()),
            label: Some("<old>".to_string()),
            options: Some(OptionsInput::List(vec!["A".to_string()])),
            ..ControlOptions::default()
        },
    ))];
    let mut patch: BTreeMap<String, PatchValue> = BTreeMap::new();
    patch.insert("label".to_string(), PatchValue::Text("<x>".to_string()));
    patch.insert(
        "options".to_string(),
        PatchValue::Options(OptionsInput::List(vec!["A".to_string(), "B".to_string()])),
    );
    assert!(model.update_control_in_dom("u1", &patch, &mut host));
    assert_eq!(
        host[0].get("data-form-label").map(String::as_str),
        Some("<x>")
    );
    assert_eq!(model.state.controls[0].options.join("|"), "A|B");
    let empty: BTreeMap<String, PatchValue> = BTreeMap::new();
    assert!(!model.update_control_in_dom("missing", &empty, &mut host));
}

#[test]
fn update_in_dom_normalizes_string_options_patch() {
    let mut model = FormsModel::new();
    let mut host = vec![control_to_attr_map(&control_create(
        Some("dropdown"),
        ControlOptions {
            id: Some("u2".to_string()),
            label: Some("pick".to_string()),
            options: Some(OptionsInput::List(vec!["A".to_string()])),
            ..ControlOptions::default()
        },
    ))];
    let mut patch: BTreeMap<String, PatchValue> = BTreeMap::new();
    patch.insert(
        "options".to_string(),
        PatchValue::Options(OptionsInput::Text("B,C".to_string())),
    );
    assert!(model.update_control_in_dom("u2", &patch, &mut host));
    assert_eq!(model.state.controls[0].options.join("|"), "B|C");
}
