use super::slides_delivery_model::{assert_field_wrappers, DeliveryWorld};
use super::support::{matches, require_absent, require_match, require_text, suite};

fn modules() -> Vec<String> {
    [
        "slides/modules/51_delivery_state.js",
        "slides/modules/52_delivery_console.js",
        "slides/modules/53_delivery_shows.js",
        "slides/modules/54_delivery_sections.js",
        "slides/modules/55_delivery_captions.js",
        "slides/modules/56_delivery_rehearsal.js",
        "slides/modules/57_delivery_handouts.js",
        "slides/modules/58_delivery_recording.js",
        "slides/modules/59_delivery_init.js",
    ]
    .iter()
    .map(|rel| suite(rel))
    .collect()
}

#[test]
fn delivery_modules_never_assign_readonly_label_control() {
    let sources = modules();
    for (index, source) in sources.iter().enumerate().take(8) {
        assert!(
            !matches(source, r"\.control\s*=(?!=)"),
            "module {} still assigns label.control",
            index + 51
        );
    }
    require_text(
        &sources[3],
        "D.associate = function (label, control)",
        "associate helper",
    );
    require_text(
        &sources[3],
        "label.controlNode = label.control || control",
        "controlNode",
    );
    require_text(&sources[8], "slides-delivery-section-handouts", "menu entry");
    let css = suite("slides/slides-delivery.css");
    require_match(&css, r"\.sd-field\{[^}]*display:\s*grid", "delivery fields grid");
    require_match(
        &css,
        r"\.sd-field :is\(input,select,textarea\)\{[^}]*min-height:\s*44px",
        "delivery control min-height",
    );
    require_match(
        &css,
        r"\.sd-field :is\(input,select,textarea\)\{[^}]*max-width:\s*100%",
        "delivery control max-width",
    );
    require_match(
        &css,
        r"\.sd-caption-controls \.sd-field input\[type=color\]\{[^}]*height:\s*44px",
        "caption colour swatch height",
    );
    require_match(&css, r"\.sd-field-label\{", "caption span style hook");
    require_absent(&css, r"@import", "no external styles");
}

#[test]
fn custom_shows_renders_name_and_play_order_fields() {
    let mut world = DeliveryWorld::new();
    let root = world.open_tool("slides-delivery-section-shows");
    assert_field_wrappers(&root, "Custom shows");
    assert_eq!(root.fields.len(), 2);
    assert_eq!(
        root.fields
            .iter()
            .filter(|field| field.control.tag == "INPUT")
            .count(),
        2
    );
    let keys: Vec<&str> = root
        .fields
        .iter()
        .map(|field| field.caption_key.as_str())
        .collect();
    assert_eq!(
        keys.join(","),
        "slides-delivery-name,slides-delivery-shows-order"
    );
    assert_eq!(
        root.fields[1].control.placeholder_key.as_deref(),
        Some("slides-delivery-shows-order-placeholder")
    );
    world.close_dialog(&root);
}

#[test]
fn sections_renders_name_and_start_slide_fields() {
    let mut world = DeliveryWorld::new();
    let root = world.open_tool("slides-delivery-section-sections");
    assert_field_wrappers(&root, "Sections");
    assert_eq!(root.fields.len(), 2);
    let start = &root.fields[1].control;
    assert_eq!(start.input_type, "number");
    assert_eq!((start.min.as_str(), start.max.as_str()), ("1", "6"));
    assert!(root
        .extra_keys
        .iter()
        .any(|key| key == "slides-delivery-sections-jump"));
    world.close_dialog(&root);
}

#[test]
fn captions_renders_colour_background_and_size_fields() {
    let mut world = DeliveryWorld::new();
    let root = world.open_tool("slides-delivery-section-captions");
    assert_field_wrappers(&root, "Captions");
    assert_eq!(root.fields.len(), 3);
    assert_eq!(root.fields[0].control.input_type, "color");
    assert_eq!(root.fields[1].control.input_type, "color");
    let size = &root.fields[2].control;
    assert_eq!(size.input_type, "number");
    assert_eq!((size.min.as_str(), size.max.as_str()), ("10", "48"));
    assert!(root
        .buttons
        .iter()
        .any(|button| button.key == "slides-delivery-captions-toggle"));
    world.close_dialog(&root);
}

#[test]
fn rehearsal_renders_target_field_and_practice_timer() {
    let mut world = DeliveryWorld::new();
    let root = world.open_tool("slides-delivery-section-rehearsal");
    assert_field_wrappers(&root, "Rehearsal");
    assert_eq!(root.fields.len(), 1);
    let target = &root.fields[0].control;
    assert_eq!(target.input_type, "number");
    assert_eq!(target.min, "0");
    assert_eq!(
        target.placeholder_key.as_deref(),
        Some("slides-delivery-rehearsal-target-placeholder")
    );
    assert!(root
        .extra_classes
        .iter()
        .any(|class| class == "sd-rehearsal-timer"));
    assert!(root
        .extra_keys
        .iter()
        .any(|key| key == "slides-delivery-rehearsal-none"));
    world.close_dialog(&root);
}

#[test]
fn handouts_renders_select_without_duplicate_write() {
    let mut world = DeliveryWorld::new();
    let root = world.open_tool("slides-delivery-section-handouts");
    assert_field_wrappers(&root, "Handouts");
    assert_eq!(root.fields.len(), 1);
    let select = &root.fields[0].control;
    assert_eq!(select.tag, "SELECT");
    assert_eq!(select.options.join(","), "1,2,4,6");
    assert_eq!(select.value, "4");
    assert_eq!(
        select.aria_label.as_deref(),
        Some("slides-delivery-handouts-per-page")
    );
    assert!(root.ids.iter().any(|id| id == "sd-handout-count"));
    let source = suite("slides/modules/57_delivery_handouts.js");
    require_absent(&source, r"\.control\s*=(?!=)", "handouts select swap");
    world.close_dialog(&root);
}

#[test]
fn every_delivery_command_opens_labelled_dialog_without_stale_overlay() {
    let mut world = DeliveryWorld::new();
    let menu = [
        ("slides-delivery-section-shows", "Custom shows"),
        ("slides-delivery-section-sections", "Sections"),
        ("slides-delivery-section-captions", "Captions"),
        ("slides-delivery-section-rehearsal", "Rehearsal"),
        ("slides-delivery-section-handouts", "Handouts"),
    ];
    for (key, label) in menu {
        let root = world.open_tool(key);
        assert_eq!(root.role, "dialog", "{label} root is not a dialog");
        assert_eq!(root.aria_modal, "true", "{label} root is not modal");
        assert!(
            !root.aria_labelledby.is_empty(),
            "{label} has no aria-labelledby"
        );
        assert_eq!(root.title_tag, "H2");
        assert!(!root.title_text.trim().is_empty(), "{label} title is empty");
        world.close_dialog(&root);
    }
    assert_eq!(world.overlay_count(), 0);
}

#[test]
fn present_actions_are_discoverable_in_delivery_tools() {
    let mut world = DeliveryWorld::new();
    let root = world.open_tools();
    assert_eq!(root.role, "dialog");
    for key in [
        "slides-present-from-beginning",
        "slides-present-from-current",
        "slides-present-view",
        "slides-present-exit",
    ] {
        assert!(
            root.buttons.iter().any(|button| button.key == key),
            "Delivery tools has no {key} entry"
        );
    }
    world.close_dialog(&root);
}

#[test]
fn escape_dismisses_dialog_and_restores_focus() {
    let mut world = DeliveryWorld::new();
    let root = world.open_tools();
    assert_eq!(root.role, "dialog");
    assert_eq!(world.active_element, "first-dialog-button");
    world.escape();
    assert_eq!(world.overlay_count(), 0, "Escape did not dismiss dialog");
    assert_eq!(world.active_element, "slDeliveryToolsBtn");
}
