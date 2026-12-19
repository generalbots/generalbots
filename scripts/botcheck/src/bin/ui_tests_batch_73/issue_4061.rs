use super::count_model::{
    accept_pending, add_marker, create_session, redo, reject, select, suggestions_from, undo,
    Translator, STATE_ACCEPTED,
};
use super::count_review::{
    counts, pan_by, receipt, reset_view, set_expected, set_view, summary_text,
    toggle_annotations, unresolved, zoom_in, zoom_out,
};
use super::count_render::{render_list, render_overlay, render_panel, style_for};
use super::support::{
    all_captures, catalog_file, matches, read, suite, LOCALES,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const MODULES: [&str; 3] = [
    "botui/ui/suite/vision/modules/24_count_markers.js",
    "botui/ui/suite/vision/modules/25_count_review.js",
    "botui/ui/suite/vision/modules/26_count_markers_ui.js",
];

fn parse_count_ftl(locale: &str) -> BTreeMap<String, String> {
    let source = catalog_file(locale, "vision-count.ftl");
    let mut map = BTreeMap::new();
    for raw in source.split('\n') {
        let line = raw.trim();
        if line.is_empty() || !line.contains('=') {
            continue;
        }
        if let Some(at) = line.find('=') {
            let key = line[..at].trim();
            let value = line[at + 1..].trim();
            map.insert(key.to_string(), value.to_string());
        }
    }
    map
}

fn count_occurrences(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

struct Fixture {
    suggestions: Value,
    missing: Value,
}

fn fixture() -> Fixture {
    let mut slots: Vec<(f64, f64)> = Vec::new();
    for row in 0..3 {
        for col in 0..4 {
            slots.push((0.125 + col as f64 * 0.25, 0.18 + row as f64 * 0.32));
        }
    }
    let mut suggestions: Vec<Value> = slots
        .iter()
        .take(11)
        .map(|(x, y)| {
            json!({"region": {"x": x - 0.06, "y": y - 0.06, "width": 0.12, "height": 0.12}})
        })
        .collect();
    if let Some(duplicate) = suggestions.get(4).cloned() {
        suggestions.push(duplicate);
    }
    let missing = match slots.get(11) {
        Some((x, y)) => json!({"x": x, "y": y}),
        None => Value::Null,
    };
    Fixture {
        suggestions: Value::Array(suggestions),
        missing,
    }
}

#[test]
fn carton_count_catalogs_model_and_panel() {
    let modules: Vec<String> = MODULES.iter().map(|file| read(file)).collect();
    let mut used: BTreeSet<String> = BTreeSet::new();
    for source in &modules {
        for key in all_captures(source, r#"t\("(vision-count-[a-z0-9-]+)""#, 1) {
            used.insert(key);
        }
        for key in all_captures(source, r#"button\("[a-z-]+", "(vision-count-[a-z0-9-]+)""#, 1) {
            used.insert(key);
        }
    }
    assert_eq!(used.len(), 53, "module uses 53 catalog keys");
    let mut raw_catalogs: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut translators: BTreeMap<String, Translator> = BTreeMap::new();
    for locale in LOCALES {
        let map = parse_count_ftl(locale);
        let missing: Vec<&String> = used.iter().filter(|key| !map.contains_key(*key)).collect();
        assert!(missing.is_empty(), "{locale} catalog covers every key: {missing:?}");
        translators.insert((*locale).to_string(), Translator::new(map.clone()));
        raw_catalogs.insert((*locale).to_string(), map);
    }
    let en_map = match raw_catalogs.get("en") {
        Some(value) => value,
        None => {
            assert!(false, "en catalog exists");
            return;
        }
    };
    let pt_map = match raw_catalogs.get("pt-BR") {
        Some(value) => value,
        None => {
            assert!(false, "pt catalog exists");
            return;
        }
    };
    let en = match translators.get("en") {
        Some(value) => value,
        None => {
            assert!(false, "en translator exists");
            return;
        }
    };
    let pt_translator = match translators.get("pt-BR") {
        Some(value) => value,
        None => {
            assert!(false, "pt translator exists");
            return;
        }
    };
    let pt_hint = pt_map.get("vision-count-hint").map(String::len).unwrap_or(0);
    assert!(pt_hint > 20, "pt-BR hint is long");
    assert!(
        pt_map.get("vision-count-hint") != en_map.get("vision-count-hint"),
        "pt-BR hint is translated"
    );

    let boxes = fixture();
    let mut session = create_session(&json!({
        "sourceId": "delivery-A17",
        "expectedQuantity": 12,
        "detectionAvailable": true,
        "suggestions": boxes.suggestions
    }));
    let mut summary = counts(&session);
    assert_eq!(session.markers.len(), 12, "twelve suggestions seeded");
    assert!(summary.suggested == 12 && summary.accepted == 0, "nothing is reviewed yet");
    assert_eq!(summary.proposed, Some(12), "proposed total is distinct from accepted");
    assert_eq!(summary.difference, None, "no difference while suggestions are pending");
    assert!(!summary.reconciled, "unreviewed list never claims reconciliation");
    assert_eq!(summary.suggested_duplicates.len(), 1, "the duplicate suggestion is flagged");
    let mut text = receipt(&session, en);
    assert!(text.contains("delivery-A17"), "receipt carries the source identifier");
    assert!(text.contains("Pending review: 12"), "receipt states the pending review");
    assert!(!text.contains("Reconciled:"), "receipt does not claim a reconciled delivery");
    assert!(text.contains("No stock or order was changed."), "receipt states no stock change");

    assert!(accept_pending(&mut session));
    summary = counts(&session);
    assert!(
        summary.accepted_markers == 12 && summary.accepted == 11,
        "duplicate inflates raw markers only"
    );
    assert_eq!(summary.duplicates.len(), 1, "duplicate accepted markers are reported");
    assert!(
        summary.difference == Some(-1) && !summary.reconciled,
        "twelve accepted markers are required"
    );
    text = receipt(&session, en);
    assert!(text.contains("Duplicate accepted markers: 1"), "receipt names the duplicate");
    assert!(text.contains("Expected but unmarked: 1"), "receipt names the omission");

    let duplicate_ids = match counts(&session).duplicates.first() {
        Some(value) => value.clone(),
        None => {
            assert!(false, "duplicate ids exist");
            return;
        }
    };
    assert!(reject(&mut session, &duplicate_ids[1]));
    let added = match add_marker(&mut session, &boxes.missing, None) {
        Some(value) => value,
        None => {
            assert!(false, "manual marker added");
            return;
        }
    };
    summary = counts(&session);
    assert!(
        added.origin == "manual" && added.state == STATE_ACCEPTED,
        "a manual point is accepted immediately"
    );
    assert!(
        summary.accepted == 12 && summary.accepted_markers == 12,
        "exactly twelve accepted markers"
    );
    assert!(
        summary.duplicates.is_empty() && summary.difference == Some(0),
        "no duplicates and no difference"
    );
    assert!(summary.reconciled, "the corrected delivery reconciles");
    assert_eq!(unresolved(&session).total, 0, "nothing unresolved after the correction");
    text = receipt(&session, en);
    assert!(
        text.contains("Reconciled: 12 reviewed of 12 expected"),
        "receipt shows the reviewed quantity"
    );
    assert!(added.id.starts_with("m:delivery-A17:"), "manual marker id is stable and scoped");
    assert!(undo(&mut session), "undo applies to the last correction");
    summary = counts(&session);
    assert!(
        summary.accepted == 11 && summary.difference == Some(-1),
        "undo restores the omission"
    );
    assert!(redo(&mut session), "redo reapplies the correction");
    summary = counts(&session);
    assert!(
        summary.accepted == 12 && summary.reconciled,
        "redo restores twelve unique markers"
    );

    let mut duplicated = create_session(&json!({
        "sourceId": "delivery-dup",
        "expectedQuantity": 12,
        "detectionAvailable": true,
        "suggestions": boxes.suggestions
    }));
    assert!(accept_pending(&mut duplicated));
    summary = counts(&duplicated);
    assert!(
        summary.accepted == 11 && summary.duplicates.len() == 1,
        "duplicate carton counted once"
    );
    assert!(!summary.reconciled, "a duplicate blocks reconciliation");

    let mut manual = create_session(&json!({
        "sourceId": "walk-in",
        "expectedQuantity": 3,
        "detectionAvailable": false
    }));
    summary = counts(&manual);
    assert_eq!(summary.proposed, None, "proposed total is null without a detector");
    assert!(
        summary.suggested == 0 && summary.accepted == 0,
        "no markers exist yet"
    );
    assert!(
        summary_text(&manual, en).contains("Manual marking"),
        "manual mode is announced"
    );
    text = receipt(&manual, en);
    assert!(
        text.contains("Automatic detection is unavailable"),
        "receipt says detection is unavailable"
    );
    assert!(
        !text.contains("Unreviewed suggestions: 0"),
        "manual mode never reports zero suggestions"
    );
    let manual_mark = add_marker(&mut manual, &json!({"x": 0.4, "y": 0.6}), None);
    assert!(
        manual_mark.is_some() && counts(&manual).accepted == 1,
        "manual marking works without a detector"
    );

    let caption = suggestions_from(
        Some(&json!({"findings": [{"label": "twelve cartons", "text": "12 cartons", "confidence": 0.91}]})),
        Some("caption"),
        true,
    );
    assert!(
        caption.markers.is_empty() && caption.skipped == 1,
        "caption-only finding is skipped"
    );
    let region = suggestions_from(
        Some(&json!({"detections": [{"region": {"x": 0.2, "y": 0.3, "width": 0.2, "height": 0.2}}]})),
        Some("region"),
        true,
    );
    assert_eq!(region.markers.len(), 1, "region detection yields one marker");
    assert!(
        (region.markers[0].x - 0.3).abs() < 1e-9 && (region.markers[0].y - 0.4).abs() < 1e-9,
        "region centre becomes the point"
    );
    let string_region = suggestions_from(
        Some(&json!({"detections": [{"region": "top-left"}]})),
        Some("string"),
        true,
    );
    assert!(string_region.markers.is_empty(), "a region string is not a coordinate");

    let mut view = create_session(&json!({
        "sourceId": "view",
        "expectedQuantity": 2,
        "detectionAvailable": false
    }));
    let _ = add_marker(&mut view, &json!({"x": 0.125, "y": 0.2}), None);
    let before = serde_json::to_string(
        &view
            .markers
            .iter()
            .map(|marker| json!({"id": marker.id, "x": marker.x, "y": marker.y}))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_default();
    let style = match view.markers.first() {
        Some(marker) => style_for(marker),
        None => String::new(),
    };
    assert!(set_view(
        &mut view,
        &json!({"zoom": 2.5, "panX": 40, "panY": -15, "rotation": 90})
    ));
    let after = serde_json::to_string(
        &view
            .markers
            .iter()
            .map(|marker| json!({"id": marker.id, "x": marker.x, "y": marker.y}))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_default();
    assert_eq!(before, after, "zoom/pan/rotation do not move markers");
    let style_after = match view.markers.first() {
        Some(marker) => style_for(marker),
        None => String::new(),
    };
    assert_eq!(style_after, style, "marker style is still relative to the photo");
    assert_eq!(style, "left:12.50%;top:20.00%", "markers use normalized percentages");
    let panel = render_panel(&view, en);
    assert!(
        panel.contains("scale(2.5)") && panel.contains("rotate(90deg)"),
        "view transform reaches the panel"
    );
    let _ = zoom_in(&mut view);
    let _ = zoom_out(&mut view);
    let _ = pan_by(&mut view, 10.0, 10.0);
    let _ = reset_view(&mut view);
    let final_style = match view.markers.first() {
        Some(marker) => style_for(marker),
        None => String::new(),
    };
    assert_eq!(final_style, style, "zoom controls keep the marker anchored");

    let first_id = match session.markers.first() {
        Some(marker) => marker.id.clone(),
        None => String::new(),
    };
    assert!(select(&mut session, &first_id));
    let marker_row = render_list(&session, en);
    let overlay = render_overlay(&session, en);
    assert!(marker_row.contains(r#"aria-current="true""#), "selected row is announced");
    assert_eq!(count_occurrences(&marker_row, r#"aria-pressed="true""#), 1, "one selected row");
    assert_eq!(count_occurrences(&overlay, r#"aria-pressed="true""#), 1, "one selected marker");
    let second_id = match session.markers.get(1) {
        Some(marker) => marker.id.clone(),
        None => String::new(),
    };
    assert!(select(&mut session, &second_id));
    assert!(
        render_overlay(&session, en).contains(&format!(r#"data-marker-id="{first_id}""#)),
        "ids stay stable"
    );
    for action in [
        "add", "accept", "reject", "remove", "accept-all", "undo", "redo", "toggle",
        "zoom-in", "zoom-out", "zoom-reset", "pan-left", "pan-right", "pan-up", "pan-down",
        "copy",
    ] {
        assert!(panel.contains(&format!(r#"data-count-action="{action}""#)), "panel exposes {action}");
    }
    assert!(
        panel.contains(r#"aria-live="polite""#) && panel.contains("data-count-expected"),
        "status and expected input exist"
    );
    assert!(
        panel.contains(r#"data-count="proposed""#)
            && panel.contains(r#"data-count="accepted""#)
            && panel.contains(r#"data-count="expected""#)
            && panel.contains(r#"data-count="difference""#),
        "proposed, accepted, expected and difference stay distinct"
    );

    let accepted_before = counts(&session).accepted;
    assert!(!toggle_annotations(&mut session), "annotations can be hidden");
    assert!(render_overlay(&session, en).contains(" hidden"), "hidden markers leave the overlay");
    assert_eq!(counts(&session).accepted, accepted_before, "hiding marks keeps the count");
    assert!(toggle_annotations(&mut session), "annotations can be shown again");
    assert!(!render_overlay(&session, en).contains(" hidden"), "shown markers return");

    let mut unique = create_session(&json!({"sourceId": "ids", "detectionAvailable": false}));
    let one = add_marker(&mut unique, &json!({"x": 0.5, "y": 0.5}), Some(&json!({"id": "manual-1"})));
    let two = add_marker(&mut unique, &json!({"x": 0.5, "y": 0.5}), Some(&json!({"id": "manual-1"})));
    let one_id = one.as_ref().map(|marker| marker.id.clone()).unwrap_or_default();
    let two_id = two.as_ref().map(|marker| marker.id.clone()).unwrap_or_default();
    assert_ne!(one_id, two_id, "a repeated preferred id is made unique");
    let clamped = add_marker(&mut unique, &json!({"x": 1.4, "y": -0.3}), None);
    assert!(
        match &clamped {
            Some(marker) => marker.x == 1.0 && marker.y == 0.0,
            None => false,
        },
        "points clamp into the image box"
    );
    assert!(
        add_marker(&mut unique, &json!({"x": "nope", "y": 0.2}), None).is_none(),
        "a non-numeric point is rejected"
    );
    assert!(set_expected(&mut unique, &json!("3")));
    assert_eq!(counts(&unique).expected, Some(3), "expected quantity is editable");
    assert!(set_expected(&mut unique, &json!("not a number")));
    assert_eq!(counts(&unique).expected, None, "an invalid expected quantity clears");

    let mut pt = create_session(&json!({
        "sourceId": "entrega-9",
        "expectedQuantity": 12,
        "detectionAvailable": true,
        "suggestions": boxes.suggestions
    }));
    let pt_receipt = receipt(&pt, pt_translator);
    assert!(
        pt_receipt.contains("Revisão pendente: 12 não revisados"),
        "pt-BR receipt interpolates"
    );
    let css = suite("vision/vision-count.css");
    assert!(
        css.contains("min-block-size: 44px") && css.contains("inline-size: 44px"),
        "44px touch targets"
    );
    assert!(
        css.contains("@container") && css.contains("min-inline-size: 0"),
        "narrow panes can reflow"
    );
    for (file, source) in MODULES.iter().zip(modules.iter()) {
        assert!(!matches(source, r"\bfetch\s*\("), "{file} makes no request");
        assert!(!source.contains("XMLHttpRequest"), "{file} has no XHR");
        assert!(!source.contains("localStorage"), "{file} stores no session token");
    }
    let _ = &mut pt;
}
