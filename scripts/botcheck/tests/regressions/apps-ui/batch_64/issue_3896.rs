use super::slides_analytics_model::{
    assert_field_set, by_tag, export_dialog, polls_dialog, qa_dialog, redraw, DialogApi,
};
use super::support::{matches, require_match, require_text, suite};

#[test]
fn analytics_modules_never_assign_readonly_label_control() {
    for rel in [
        "slides/modules/71_analytics_dialog.js",
        "slides/modules/72_analytics_panels_a.js",
        "slides/modules/73_analytics_panels_b.js",
    ] {
        let source = suite(rel);
        assert!(
            !matches(&source, r"\.control\s*=(?!=)"),
            "{rel} still assigns label.control"
        );
    }
    let dialog = suite("slides/modules/71_analytics_dialog.js");
    require_text(
        &dialog,
        "label.controlNode = label.control || control",
        "controlNode",
    );
    require_text(&dialog, "A.field = function", "field builder");
    let panels_a = suite("slides/modules/72_analytics_panels_a.js");
    require_text(&panels_a, "A.redraw = function (api, render)", "redraw contract");
    require_text(&panels_a, "api.body.textContent = \"\"", "redraw clears body");
    require_text(&panels_a, "No questions here yet.", "queue empty state");
    require_text(&panels_a, "No approved questions yet.", "approved empty state");
    require_text(&panels_a, "No answered questions yet.", "archive empty state");
    let panels_b = suite("slides/modules/73_analytics_panels_b.js");
    require_text(&panels_b, "No polls yet.", "polls empty state");
    require_text(&panels_b, "Apply retention", "export retention action");
    require_text(&panels_b, "Export viewers CSV", "export viewers action");
    require_text(&panels_b, "Export summary CSV", "export summary action");
    let css = suite("slides/slides-analytics.css");
    require_match(
        &css,
        r"\.sa-field input[^{]*\{[^}]*min-height:\s*44px",
        "text field min-height",
    );
    require_match(
        &css,
        r"\.sa-field input[^{]*\{[^}]*max-width:\s*100%",
        "text field max-width",
    );
    require_match(
        &css,
        r"\.sa-check[^{]*\{[^}]*min-height:\s*44px",
        "checkbox row min-height",
    );
}

#[test]
fn qa_dialog_renders_name_email_device_policy_and_question_fields() {
    let dialog = qa_dialog();
    assert_field_set(&dialog, "Q&A");
    let inputs = by_tag(&dialog, "INPUT");
    let selects = by_tag(&dialog, "SELECT");
    let areas = by_tag(&dialog, "TEXTAREA");
    assert_eq!(inputs.len(), 3);
    assert_eq!(selects.len(), 1);
    assert_eq!(areas.len(), 1);
    assert_eq!(
        areas[0].placeholder_key.as_deref(),
        Some("slides-analytics-qa-question-placeholder")
    );
    assert!(areas[0].wrapper_text.contains("Question"));
    let mut kinds: Vec<String> = dialog
        .fields
        .iter()
        .map(|field| match &field.wrapper_class {
            Some(class) => class.clone(),
            None => String::new(),
        })
        .collect();
    kinds.sort();
    assert_eq!(
        kinds.join(","),
        "sa-field,sa-field,sa-field,sa-field,sa-field"
    );
}

#[test]
fn qa_lists_carry_explicit_empty_states() {
    let dialog = qa_dialog();
    let text = dialog.extra_texts.join(" ");
    assert!(text.contains("No questions here yet."));
    assert!(text.contains("No approved questions yet."));
    assert!(text.contains("No answered questions yet."));
}

#[test]
fn polls_dialog_renders_question_type_and_options_fields() {
    let dialog = polls_dialog();
    assert_field_set(&dialog, "Polls");
    let inputs = by_tag(&dialog, "INPUT");
    let selects = by_tag(&dialog, "SELECT");
    let areas = by_tag(&dialog, "TEXTAREA");
    assert_eq!(inputs.len(), 1);
    assert_eq!(selects.len(), 1);
    assert_eq!(selects[0].options.len(), 2);
    assert_eq!(areas.len(), 1);
    assert_eq!(
        areas[0].placeholder_key.as_deref(),
        Some("slides-analytics-polls-options-placeholder")
    );
    assert!(dialog.extra_texts.iter().any(|line| line == "No polls yet."));
}

#[test]
fn export_dialog_renders_anonymise_retention_and_export_choices() {
    let dialog = export_dialog();
    assert_field_set(&dialog, "Export");
    let inputs = by_tag(&dialog, "INPUT");
    assert_eq!(inputs.len(), 2);
    let checkbox = inputs
        .iter()
        .find(|field| field.input_type == "checkbox");
    let retention = inputs.iter().find(|field| field.input_type == "number");
    let checkbox = match checkbox {
        Some(field) => *field,
        None => {
            assert!(false, "anonymise checkbox missing");
            return;
        }
    };
    assert!(checkbox.checked, "anonymise checkbox should start checked");
    assert_eq!(checkbox.wrapper_class.as_deref(), Some("sa-check"));
    assert!(checkbox.wrapper_text.contains("anonymise"));
    let retention = match retention {
        Some(field) => *field,
        None => {
            assert!(false, "retention number input missing");
            return;
        }
    };
    assert_eq!(retention.value, "90");
    assert!(retention.wrapper_text.contains("Retention"));
    let texts: Vec<&str> = dialog.buttons.iter().map(|item| item.text.as_str()).collect();
    let keys: Vec<&str> = dialog.buttons.iter().map(|item| item.key.as_str()).collect();
    assert!(keys.contains(&"slides-analytics-export-apply"));
    for name in ["Apply retention", "Export viewers CSV", "Export summary CSV"] {
        assert!(texts.contains(&name), "Export lacks the {name:?} action");
    }
}

#[test]
fn every_audience_dialog_has_labelled_dialog_container() {
    for (name, dialog) in [
        ("qa", qa_dialog()),
        ("polls", polls_dialog()),
        ("export", export_dialog()),
    ] {
        assert_eq!(dialog.role, "dialog", "{name} root is not a dialog");
        assert_eq!(dialog.aria_modal, "true", "{name} root is not modal");
        assert!(!dialog.aria_labelledby.is_empty());
        assert_eq!(dialog.title_id, dialog.aria_labelledby);
        assert!(!dialog.title_text.trim().is_empty());
        assert!(
            dialog.body_children_count > 1,
            "{name} body holds only a notice"
        );
    }
}

#[test]
fn redraw_receives_dialog_api_not_bare_body_element() {
    let mut dialog = DialogApi::new(7);
    let target_id = dialog.id;
    let mut seen_same = false;
    let mut has_members = false;
    redraw(&mut dialog, |api| {
        seen_same = api.id == target_id;
        has_members = api.body.is_some() && api.set_status_present;
        api.set_status("");
    });
    assert!(
        seen_same,
        "redraw passes the body element instead of dialog API"
    );
    assert!(has_members, "redraw target has body/setStatus members");
}
