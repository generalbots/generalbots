use super::count_model::Translator;
use super::inspection_model::{
    add_observation, add_source, create_draft, find_source, mark_at, move_mark, normalize_rect,
    point_to_normalized, rotate_source, set_observation_review, update_observation, Draft, Mark,
    Source, STORAGE_PREFIX,
};
use super::inspection_storage::{
    load_draft, redo, remove_source, save_draft, set_source_review, undo, MemoryStorage,
};
use super::inspection_panel::PanelState;
use super::inspection_report::{
    filename, has_forbidden_key, print_document, receipt, render, role_label, summary, text_of,
    to_report,
};
use super::support::{all_captures, matches, read, suite, LOCALES};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const MODULES: [&str; 5] = [
    "26_vision_inspection",
    "28_vision_inspection_record",
    "27_vision_report",
    "29_vision_inspection_panel",
    "30_vision_inspection_view",
];

fn parse_map(rel: &str) -> BTreeMap<String, String> {
    let source = read(rel);
    let re = match Regex::new(r"^([a-z0-9-]+)\s*=\s*(.*)$") {
        Ok(value) => value,
        Err(_) => return BTreeMap::new(),
    };
    let mut map = BTreeMap::new();
    for line in source.split('\n') {
        let line = match line.strip_suffix('\r') {
            Some(value) => value,
            None => line,
        };
        if let Some(captures) = re.captures(line) {
            if let (Some(key), Some(value)) = (captures.get(1), captures.get(2)) {
                map.insert(key.as_str().to_string(), value.as_str().to_string());
            }
        }
    }
    map
}

fn field_str(value: &Value, key: &str) -> String {
    match value.get(key).and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

fn field_f64(value: &Value, key: &str) -> f64 {
    match value.get(key).and_then(Value::as_f64) {
        Some(number) => number,
        None => 0.0,
    }
}

fn build(fixture: &Value) -> (Draft, Vec<Source>, Vec<Mark>) {
    let mut draft = create_draft("insp-test", &field_str(fixture, "reference"), None);
    let mut sources: Vec<Source> = Vec::new();
    let mut views: Vec<Value> = Vec::new();
    if let Some(list) = fixture.get("views").and_then(Value::as_array) {
        for view in list {
            views.push(view.clone());
            let source = add_source(
                &mut draft,
                &field_str(view, "name"),
                &field_str(view, "role"),
                &field_str(view, "data_url"),
                field_f64(view, "width"),
                field_f64(view, "height"),
            );
            if let Some(value) = source {
                sources.push(value);
            }
        }
    }
    let mut marks: Vec<Mark> = Vec::new();
    if let Some(list) = fixture.get("marks").and_then(Value::as_array) {
        for mark in list {
            let role = field_str(mark, "view");
            let source_index = match views
                .iter()
                .position(|view| field_str(view, "role") == role)
            {
                Some(index) => index,
                None => continue,
            };
            let source_id = match sources.get(source_index) {
                Some(source) => source.id.clone(),
                None => continue,
            };
            let rect = match mark.get("rect") {
                Some(value) => value.clone(),
                None => Value::Null,
            };
            let options = json!({"label": field_str(mark, "label")});
            if let Some(created) = mark_at(&mut draft, &source_id, &rect, Some(&options)) {
                marks.push(created);
            }
        }
    }
    if let Some(list) = fixture.get("observations").and_then(Value::as_array) {
        for entry in list {
            let role = field_str(entry, "view");
            let source_index = match views
                .iter()
                .position(|view| field_str(view, "role") == role)
            {
                Some(index) => index,
                None => continue,
            };
            let source_id = match sources.get(source_index) {
                Some(source) => source.id.clone(),
                None => continue,
            };
            let mark_index = match entry.get("mark").and_then(Value::as_u64) {
                Some(value) => value as usize,
                None => continue,
            };
            let mark_id = match marks.get(mark_index) {
                Some(mark) => mark.id.clone(),
                None => continue,
            };
            let _ = add_observation(
                &mut draft,
                Some(&source_id),
                Some(&mark_id),
                &field_str(entry, "text"),
                "Receiver",
            );
        }
    }
    (draft, sources, marks)
}

fn placeholders(value: &str) -> String {
    let mut matches_found = all_captures(value, r"\{[a-z]+\}", 0);
    matches_found.sort();
    matches_found.join(",")
}

#[test]
fn inspection_model_review_history_rotation_removal_and_storage() {
    let fixture_text = read("botui/ui/suite/tests/fixtures/vision_4062_inspection.json");
    let fixture: Value = match serde_json::from_str(&fixture_text) {
        Ok(value) => value,
        Err(_) => {
            assert!(false, "fixture JSON parses");
            return;
        }
    };
    let en_map = parse_map("botlib/locales/en/suite-apps-extra.ftl");
    let translator = Translator::new(en_map.clone());
    let views_fixture = fixture.get("views").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(views_fixture.len(), 2);
    assert!(views_fixture
        .iter()
        .all(|view| field_str(view, "data_url").starts_with("data:image/")));
    let (mut draft, sources, marks) = build(&fixture);
    assert!(draft.sources.len() == 2 && sources[0].role == "front" && sources[1].role == "side");
    assert!(marks.len() == 2 && marks[0].source_id == sources[0].id);
    let clamped = mark_at(
        &mut draft,
        &sources[0].id,
        &json!({"x": -0.1, "y": 0.95, "width": 3, "height": 0.5}),
        None,
    );
    let clamped = match clamped {
        Some(value) => value,
        None => {
            assert!(false, "clamped mark exists");
            return;
        }
    };
    assert!(
        clamped.rect.x == 0.0 && clamped.rect.width <= 1.0 && clamped.rect.height <= 0.05,
        "out-of-range geometry is clamped into the image with a positive area"
    );
    assert_eq!(point_to_normalized(0.5, 0.5, 90.0).0, 0.5);
    let rotated_point = point_to_normalized(0.25, 0.5, 90.0);
    assert_eq!(rotated_point.0, 0.5);
    assert_eq!(rotated_point.1, 0.75);

    let pending_initial = super::inspection_storage::pending(&draft);
    let confirmed_initial = super::inspection_storage::confirmed(&draft);
    assert!(pending_initial.len() == 2 && confirmed_initial.is_empty());
    let first_id = draft.observations[0].id.clone();
    let _ = set_observation_review(&mut draft, &first_id, "confirmed");
    assert!(
        super::inspection_storage::pending(&draft).len() == 1
            && super::inspection_storage::confirmed(&draft).len() == 1
    );
    let _ = set_source_review(&mut draft, &sources[0].id, "reviewed");
    let mut state = summary(&draft);
    assert!(state.views_reviewed == 1 && !state.complete);
    let _ = set_observation_review(&mut draft, &first_id, "pending");
    let _ = update_observation(&mut draft, &first_id, "Corner is torn; tray visible.");
    assert!(
        super::inspection_storage::pending(&draft).len() == 2
            && draft.observations[0].review == "pending"
    );
    let _ = set_observation_review(&mut draft, &first_id, "confirmed");
    let second_id = draft.observations[1].id.clone();
    let _ = set_observation_review(&mut draft, &second_id, "confirmed");
    let _ = set_source_review(&mut draft, &sources[1].id, "reviewed");
    state = summary(&draft);
    assert!(state.complete && state.pending == 0 && state.confirmed == 2);

    let (mut move_draft, _, _) = build(&fixture);
    let move_mark_value = move_draft.marks[0].clone();
    let original_rect = move_mark_value.rect.clone();
    let original_pixels = move_draft.sources[0].data_url.clone();
    let _ = move_mark(
        &mut move_draft,
        &move_mark_value.id,
        &json!({"x": 0.1, "y": 0.1, "width": 0.1, "height": 0.1}),
    );
    assert!(move_draft.marks[0].rect.x == 0.1 && move_draft.marks[0].rect.y == 0.1);
    assert_eq!(move_draft.sources[0].data_url, original_pixels);
    assert!(undo(&mut move_draft));
    assert!(
        move_draft.marks[0].rect.x == original_rect.x
            && move_draft.marks[0].rect.y == original_rect.y
    );
    assert!(redo(&mut move_draft));
    assert_eq!(move_draft.marks[0].rect.x, 0.1);

    let (mut rotate_draft, rotate_sources, _) = build(&fixture);
    let anchored = rotate_draft.marks[0].rect.clone();
    let _ = rotate_source(&mut rotate_draft, &rotate_sources[0].id, 90.0);
    assert!(rotate_draft.sources[0].rotation == 90.0 && rotate_draft.marks[0].rect == anchored);
    let _ = rotate_source(&mut rotate_draft, &rotate_sources[0].id, 270.0);
    assert_eq!(rotate_draft.sources[0].rotation, 0.0);
    let resized = normalize_rect(&json!({
        "x": anchored.x, "y": anchored.y, "width": anchored.width, "height": anchored.height
    }));
    assert_eq!(resized, Some(anchored));

    let (mut remove_draft, remove_sources, _) = build(&fixture);
    let removed = remove_source(&mut remove_draft, &remove_sources[1].id);
    let removed = match removed {
        Some(value) => value,
        None => {
            assert!(false, "source removal result exists");
            return;
        }
    };
    assert!(removed.warning_observations == 1 && removed.warning_marks == 1);
    assert!(remove_draft.sources.len() == 1 && remove_draft.observations.len() == 1);
    assert!(undo(&mut remove_draft));
    assert!(
        remove_draft.sources.len() == 2
            && remove_draft.observations.len() == 2
            && remove_draft.observations[1].source_id == removed.source.id
    );

    let mut storage = MemoryStorage::new();
    let (mut save_draft_value, save_sources, _) = build(&fixture);
    let _ = rotate_source(&mut save_draft_value, &save_sources[0].id, 90.0);
    let saved = save_draft(&mut storage, &save_draft_value);
    let resumed = load_draft(&storage, &save_draft_value.id);
    assert!(saved.ok && resumed.is_some());
    if let Some(resumed) = &resumed {
        assert!(
            resumed.marks[0].source_id == resumed.sources[0].id
                && resumed.sources[0].rotation == 90.0
        );
    }
    let listed = super::inspection_storage::list_drafts(&storage);
    let latest = super::inspection_storage::latest_draft(&storage);
    assert!(
        listed.len() == 1 && latest.map(|item| item.id) == Some(save_draft_value.id.clone())
    );
    assert!(load_draft(&storage, "missing").is_none());
    let _ = storage.set_item(&format!("{STORAGE_PREFIX}{}", save_draft_value.id), "{broken");
    assert!(load_draft(&storage, &save_draft_value.id).is_none());
    let mut quota = MemoryStorage::fail_on(STORAGE_PREFIX);
    assert!(!save_draft(&mut quota, &save_draft_value).ok);

    let (mut report_draft, report_sources, _) = build(&fixture);
    let report_obs = report_draft.observations[0].id.clone();
    let _ = set_observation_review(&mut report_draft, &report_obs, "confirmed");
    let _ = set_source_review(&mut report_draft, &report_sources[0].id, "reviewed");
    let report = to_report(&report_draft, &translator);
    assert!(report.reviewed.len() == 1 && report.pending.len() == 1);
    let reviewed_first = match report.reviewed.first() {
        Some(value) => value,
        None => {
            assert!(false, "reviewed observation exists");
            return;
        }
    };
    assert!(
        reviewed_first.mark_number == Some(1) && reviewed_first.view == "Front view"
    );
    assert!(!report.complete && !report.analysis.available && report.analysis.manual);
    assert!(!has_forbidden_key(&report));
    let html = render(&report, &translator);
    assert!(html.contains("Needs review") && html.contains("Confirmed"));
    assert!(!matches(&html, r"(?i)no damage") && html.contains("No automatic analysis was used"));
    assert!(html.contains("Mark 1:") && html.contains("Front view"));
    assert!(html.contains("does not decide liability"));
    assert!(
        html.contains("Original")
            && html.contains("Annotated")
            && html.contains("data:image/png")
    );

    let (mut mixed, mixed_sources, _) = build(&fixture);
    let _ = mark_at(
        &mut mixed,
        &mixed_sources[0].id,
        &json!({"x": 0.1, "y": 0.1, "width": 0.1, "height": 0.1}),
        Some(&json!({"label": "Suggested corner", "origin": "suggestion"})),
    );
    let mixed_html = render(&to_report(&mixed, &translator), &translator);
    assert!(
        mixed_html.contains("Proposed automatically")
            && mixed_html.contains("Marked by a person")
    );

    let (mut escaped, escaped_sources, _) = build(&fixture);
    let _ = add_observation(
        &mut escaped,
        Some(&escaped_sources[0].id),
        None,
        "<script>alert(1)</script>",
        "",
    );
    let escaped_html = render(&to_report(&escaped, &translator), &translator);
    assert!(
        !escaped_html.contains("<script>alert(1)</script>")
            && escaped_html.contains("&lt;script&gt;")
    );
    let print_doc = print_document(&report, &translator);
    assert!(print_doc.starts_with("<!doctype html>") && print_doc.contains(r#"<img src="data:image/"#));
    assert!(!matches(&print_doc, r"(?i)<script\s+src=|https?://"));
    assert!(matches(
        &filename(&report),
        r"^inspection-[a-zA-Z0-9-]+-\d{4}-\d{2}-\d{2}\.html$"
    ));
    let receipt_text = receipt(&report, &translator);
    assert!(
        receipt_text.contains(&field_str(&fixture, "reference"))
            && receipt_text.contains("Confirmed:")
            && receipt_text.contains("Needs review:")
    );

    let mut panel = PanelState::new(MemoryStorage::new());
    assert!(panel.mounted && panel.template().contains(r#"id="visionInspection""#));
    panel.start();
    if let Some(draft_ref) = panel.draft_mut() {
        draft_ref.reference = field_str(&fixture, "reference");
    }
    for view in &views_fixture {
        if let Some(draft_ref) = panel.draft_mut() {
            let _ = add_source(
                draft_ref,
                &field_str(view, "name"),
                &field_str(view, "role"),
                &field_str(view, "data_url"),
                field_f64(view, "width"),
                field_f64(view, "height"),
            );
        }
    }
    if let Some(mark_list) = fixture.get("marks").and_then(Value::as_array) {
        for mark in mark_list {
            let role = field_str(mark, "view");
            let index = if role == "front" { 0 } else { 1 };
            if let Some(draft_ref) = panel.draft_mut() {
                let source_id = match draft_ref.sources.get(index) {
                    Some(source) => source.id.clone(),
                    None => continue,
                };
                let rect = match mark.get("rect") {
                    Some(value) => value.clone(),
                    None => Value::Null,
                };
                let _ = mark_at(
                    draft_ref,
                    &source_id,
                    &rect,
                    Some(&json!({"label": field_str(mark, "label")})),
                );
            }
        }
    }
    panel.refresh();
    if let Some(rendered) = &panel.rendered {
        assert!(
            rendered.views == 2
                && rendered.stages == 2
                && rendered.mark_labels == 2
                && rendered.callout_numbers == 2
        );
    } else {
        assert!(false, "panel rendered state exists");
    }
    panel.refresh();
    let panel_report = panel.report(&translator);
    assert!(match &panel_report {
        Some(value) => value.views.len() == 2 && !panel.status.is_empty(),
        None => false,
    });

    let mut used: BTreeSet<String> = BTreeSet::new();
    for name in MODULES {
        let source = read(&format!("botui/ui/suite/vision/modules/{name}.js"));
        for key in all_captures(&source, r"vision-inspect-[a-z-]+", 0) {
            used.insert(key);
        }
    }
    assert!(used.iter().all(|key| en_map.contains_key(key)));
    for locale in LOCALES {
        let table = parse_map(&format!("botlib/locales/{locale}/suite-apps-extra.ftl"));
        assert!(used.iter().all(|key| table.contains_key(key)), "{locale} defines every #4062 inspection key");
        for key in &used {
            if let (Some(localized), Some(english)) = (table.get(key), en_map.get(key)) {
                assert_eq!(placeholders(localized), placeholders(english), "{locale} keeps the same placeholders as English");
            }
        }
    }
    assert!(en_map.keys().all(|key| !key.starts_with("auto-")));
    assert!(used.iter().all(|key| match en_map.get(key) {
        Some(value) => !matches(value, r"\{\s*\$"),
        None => false,
    }));
    let pt_map = parse_map("botlib/locales/pt-BR/suite-apps-extra.ftl");
    assert!(pt_map.get("vision-inspect-status-pending").map(String::as_str) == Some("Precisa de revisão"));
    assert!(match pt_map.get("vision-inspect-remove-warning") {
        Some(value) => value.contains("{count}"),
        None => false,
    });

    let page = suite("vision/vision.html");
    for name in MODULES {
        assert!(page.contains(&format!("/suite/vision/modules/{name}.js")));
    }
    assert!(page.contains("/suite/vision/vision-inspection.css"));
    let view_at = page.find("30_vision_inspection_view.js");
    let boot_at = page.find("/suite/vision/vision.js");
    assert!(view_at.is_some() && boot_at.is_some() && view_at < boot_at);
    let model_source = format!(
        "{}{}{}",
        read("botui/ui/suite/vision/modules/26_vision_inspection.js"),
        read("botui/ui/suite/vision/modules/28_vision_inspection_record.js"),
        read("botui/ui/suite/vision/modules/27_vision_report.js")
    );
    assert!(!matches(&model_source, r"(?i)no damage") && !matches(&model_source, r"liability\s*:"));
    assert!(!model_source.contains(".unwrap(") && !model_source.contains("console.log"));
    let ui_source = format!(
        "{}{}",
        read("botui/ui/suite/vision/modules/29_vision_inspection_panel.js"),
        read("botui/ui/suite/vision/modules/30_vision_inspection_view.js")
    );
    assert!(!matches(&format!("{model_source}{ui_source}"), r"fetch\(|XMLHttpRequest|WebSocket"));
    assert!(matches(&ui_source, r"confirm\(warning\)"));
    assert!(read("botui/ui/suite/vision/modules/29_vision_inspection_panel.js").contains("api.undo("));
    assert!(matches(
        &read("botui/ui/suite/vision/vision-inspection.css"),
        r"min-height:\s*44px"
    ));
    assert_eq!(role_label("front", &translator), "Front view");
    assert!(!text_of(&report, &translator).is_empty());
    let _ = find_source(&draft, &sources[0].id);
}
