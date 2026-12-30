use super::mail_suggest_world::{position_panel, Rect, SuggestWorld, Suggestion, ROW};
use super::support::{regex, require_match, require_text, suite};

fn data_to() -> Vec<Suggestion> {
    vec![
        Suggestion::new("ana@x.com", "Ana Lima"),
        Suggestion::new("bia@y.com", "Bia Souza"),
    ]
}

fn data_cc() -> Vec<Suggestion> {
    vec![Suggestion::new("carla@z.com", "Carla Dias")]
}

fn data_ten() -> Vec<Suggestion> {
    (0..10)
        .map(|index| {
            Suggestion::new(
                &format!("person{index}@x.com"),
                &format!("Person {index}"),
            )
        })
        .collect()
}

#[test]
fn shipped_css_and_module_keep_suggestions_in_the_dialog_and_visual_viewport() {
    let css = suite("mail/mail/09_recipients.css");
    let rule_re = regex(r"\.recipient-suggestion\s*\{([^}]*)\}");
    let rule = rule_re
        .captures(&css)
        .and_then(|capture| capture.get(1))
        .map(|item| item.as_str().to_string())
        .unwrap_or_else(|| { assert!(false, "recipient-suggestion CSS rule"); unreachable!() });
    require_match(&rule, r"min-block-size:\s*44px", "rows are 44px");
    let module = suite("mail/modules/06_recipient_suggest.js");
    require_text(
        &module,
        "ownerDialog(input) || document.body",
        "panel host resolved from the field's own dialog",
    );
    require_text(
        &module,
        "window.visualViewport",
        "position is clamped to the visual viewport",
    );
    require_match(
        &module,
        r#"panel\.style\.zIndex = "2147483000""#,
        "panel owns its stacking order",
    );
    require_text(&module, "panel.style.pointerEvents = \"auto\"", "panel receives pointer events");
    require_text(&module, "panel.style.isolation = \"isolate\"", "panel owns a stacking context");
    require_text(&module, r#"field === "bcc""#, "Bcc never asks for suggestions");
    require_text(&module, r#"["compose-to", "compose-cc"].forEach"#, "only To and Cc are attached");
}

fn case_to(width: f64, height: f64) {
    let mut world = SuggestWorld::new(width, height);
    world.query("to", "an");
    assert_eq!(world.pending_requests, 1, "To asks the API");
    world.answer(&data_to(), true);
    let open = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    assert_eq!(open.row_rects.len(), 2, "two suggestions render");
    assert!(
        open.geometry.left >= world.dialog.left
            && open.panel_rect.right <= world.dialog.right,
        "{width}px: list clamped inside composer frame"
    );
    assert!(
        open.row_rects[0].top >= 250.0 && open.row_rects[0].left >= 26.0,
        "{width}px: row keeps the reported phone geometry"
    );
    assert!(world.expanded.contains("to"), "combobox is expanded");
    let (x, y) = open.row_rects[0].centre();
    assert!(
        world.status.contains(x, y),
        "{width}px: tap point overlaps status control"
    );
    assert_eq!(
        world.hit_id(x, y),
        "row-0",
        "{width}px: overlapping hit test resolves to suggestion row"
    );
    assert_ne!(world.hit_id(x, y), "status");
    assert!(world.tap_row(0), "{width}px: row receives the tap");
    assert_eq!(
        world.selected,
        vec![("to".to_string(), "ana@x.com".to_string())],
        "{width}px: exactly one address selected"
    );
    assert!(world.input_values[0].is_empty(), "query cleared after pick");
    assert!(world.status_text.contains("1 recipients selected"));
    assert_eq!(world.active, "to", "focus returns to recipient field");
    assert!(!world.panel_open, "list closes after selection");
    assert!(!world.expanded.contains("to"), "combobox collapses");
}

#[test]
fn to_field_works_at_all_phone_sizes() {
    case_to(320.0, 568.0);
    case_to(390.0, 844.0);
    case_to(360.0, 640.0);
}

#[test]
fn cc_list_hangs_off_cc_field_and_beats_subject_input() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("cc", "car");
    world.answer(&data_cc(), true);
    let open = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    assert_eq!(open.row_rects.len(), 1);
    assert!(
        open.geometry.top >= world.cc.bottom,
        "Cc list opens below its own field, not the To field"
    );
    assert!(world.expanded.contains("cc"));
    let (x, y) = open.row_rects[0].centre();
    assert!(world.subject.contains(x, y), "tap overlaps subject underneath");
    assert_eq!(world.hit_id(x, y), "row-0");
    assert!(world.tap_row(0));
    assert_eq!(
        world.selected,
        vec![("cc".to_string(), "carla@z.com".to_string())]
    );
    assert!(world.input_values[0].is_empty(), "To is untouched by Cc pick");
    assert!(world.input_values[1].is_empty(), "Cc query cleared");
    assert_eq!(world.active, "cc");
    assert!(!world.panel_open);
    assert!(!world.expanded.contains("cc"));
}

#[test]
fn one_result_is_tappable_inside_the_frame() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("to", "an");
    world.answer(&data_to()[..1], true);
    let open = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    assert_eq!(open.row_rects.len(), 1);
    assert!(open.panel_rect.bottom <= world.dialog.bottom - 8.0);
    assert!(open.panel_rect.top >= world.to.bottom);
    assert!(world.tap_row(0));
    assert_eq!(
        world.selected,
        vec![("to".to_string(), "ana@x.com".to_string())]
    );
    assert!(!world.panel_open);
}

#[test]
fn ten_results_are_capped_and_clipped_rows_cannot_be_tapped() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("to", "pe");
    world.answer(&data_ten(), true);
    let open = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    assert_eq!(open.row_rects.len(), 10);
    assert!(open.geometry.max_height <= 280.0, "list capped at 280px");
    assert!(open.panel_rect.bottom <= world.dialog.bottom - 8.0);
    assert!(open.panel_rect.bottom <= world.height - 8.0);
    let visible: Vec<usize> = open
        .row_rects
        .iter()
        .enumerate()
        .filter(|(_, rect)| rect.bottom <= open.panel_rect.bottom)
        .map(|(index, _)| index)
        .collect();
    assert!(visible.len() >= 4, "capped list still shows several rows");
    assert!(open.row_rects[9].bottom > open.panel_rect.bottom);
    let clipped = open.row_rects[9].centre();
    assert_ne!(world.hit_id(clipped.0, clipped.1), "row-9");
    let last_visible = *visible.last().unwrap_or_else(|| { assert!(false, "visible row"); unreachable!() });
    assert!(world.tap_row(last_visible));
    assert_eq!(
        world.selected,
        vec![(
            "to".to_string(),
            format!("person{last_visible}@x.com")
        )]
    );
}

#[test]
fn zero_results_closes_list_without_swallowing_next_tap() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("to", "zz");
    world.answer(&[], true);
    assert!(!world.panel_open);
    assert!(!world.expanded.contains("to"));
    assert!(world.suggestions.is_empty());
    let stale = (world.to.left + 20.0, world.to.bottom + 4.0 + ROW / 2.0);
    assert_ne!(world.hit_id(stale.0, stale.1), "panel");
    assert_eq!(world.hit_id(stale.0, stale.1), "status");
    assert!(!world.tap_point(stale.0, stale.1));
    assert!(world.selected.is_empty());
}

#[test]
fn late_response_is_discarded_and_cannot_reopen_dismissed_list() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("to", "an");
    world.query("to", "ana");
    assert_eq!(world.pending_requests, 2);
    world.answer(&data_to()[..1], true);
    assert_eq!(world.suggestions[0].email, "ana@x.com");
    world.answer(&data_ten(), false);
    assert_eq!(world.suggestions.len(), 1, "late answer never replaces live list");
    assert_eq!(world.suggestions[0].email, "ana@x.com");
    assert!(world.panel_open);
    world.press_escape();
    assert!(!world.panel_open);
    world.query("to", "an");
    let outside = (world.width / 2.0, world.body.bottom - 20.0);
    assert!(!world.tap_point(outside.0, outside.1));
    assert!(!world.panel_open);
    world.answer(&data_to(), false);
    assert!(!world.panel_open, "late answer cannot reopen dismissed list");
    assert!(!world.expanded.contains("to"));
    assert!(world.selected.is_empty());
}

#[test]
fn rotation_reclamps_open_list_and_keeps_rows_tappable() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("to", "an");
    world.answer(&data_to(), true);
    let portrait = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    assert!(portrait.panel_rect.right <= world.dialog.right);
    world.resize(844.0, 390.0);
    world.reposition();
    assert!(world.panel_open);
    let landscape = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    assert!(landscape.panel_rect.right <= world.dialog.right);
    assert!(landscape.panel_rect.bottom <= world.dialog.bottom - 8.0);
    assert!(landscape.panel_rect.top >= world.to.bottom - 4.0);
    assert!(world.tap_row(0));
    assert_eq!(
        world.selected,
        vec![("to".to_string(), "ana@x.com".to_string())]
    );
}

#[test]
fn keyboard_resize_reclamps_above_visual_viewport() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("to", "pe");
    world.answer(&data_ten(), true);
    let before = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    assert!(before.panel_rect.bottom > 492.0);
    world.visual_height = Some(500.0);
    world.reposition();
    let after = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    assert!(after.panel_rect.bottom <= 500.0 - 8.0);
    assert!(after.geometry.max_height <= 500.0 - 8.0 - world.to.bottom - 4.0);
    let visible: Vec<usize> = after
        .row_rects
        .iter()
        .enumerate()
        .filter(|(_, rect)| rect.bottom <= after.panel_rect.bottom)
        .map(|(index, _)| index)
        .collect();
    assert!(visible.len() >= 3);
    let first = visible[0];
    assert!(world.tap_row(first));
    assert_eq!(
        world.selected,
        vec![("to".to_string(), format!("person{first}@x.com"))]
    );
}

#[test]
fn outside_tap_dismisses_and_escape_closes_first() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("to", "an");
    world.answer(&data_to(), true);
    assert!(world.tap_row(0));
    let picked = world.selected.len();
    world.query("to", "an");
    world.answer(&data_to(), true);
    let reopened = world.panel.clone().unwrap_or_else(|| { assert!(false, "panel open"); unreachable!() });
    let outside_y = reopened.panel_rect.bottom + 40.0;
    assert!(outside_y < world.height);
    assert!(!world.tap_point(world.width / 2.0, outside_y));
    assert!(!world.panel_open);
    assert_eq!(world.selected.len(), picked);
    world.query("to", "an");
    world.answer(&data_to(), true);
    assert_eq!(world.suggestions.len(), 2);
    world.press_escape();
    assert!(!world.panel_open);
    assert!(!world.expanded.contains("to"));
}

#[test]
fn bcc_never_requests_or_opens_suggestions() {
    let mut world = SuggestWorld::new(390.0, 844.0);
    world.query("bcc", "an");
    assert_eq!(world.pending_requests, 0);
    assert!(!world.expanded.contains("bcc"));
    assert!(!world.panel_open);
}

#[test]
fn direct_geometry_helpers_agree_with_position_contract() {
    let dialog = Rect::new(8.0, 8.0, 312.0, 560.0);
    let to = Rect::new(26.0, 194.0, 279.0, 242.0);
    let geometry = position_panel(to, dialog, 320.0, 568.0, None, 0.0);
    assert!(geometry.left >= dialog.left);
    assert!(geometry.left + geometry.width <= dialog.right);
    assert!(geometry.top >= to.bottom);
    assert!(geometry.max_height <= 280.0);
}
