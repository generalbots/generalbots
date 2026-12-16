use crate::capacity;
use crate::common;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn task(id: &str, extra: Value) -> Value {
    let mut map = match json!({"id": id, "status": "todo"}) {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    if let Value::Object(extra_map) = extra {
        for (key, value) in extra_map {
            map.insert(key, value);
        }
    }
    Value::Object(map)
}

fn catalog(locale: &str) -> BTreeMap<String, String> {
    let source = common::read(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
    let mut map = BTreeMap::new();
    for (key, value) in common::ftl_lines(&source) {
        if key.starts_with("tasks-capacity")
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            map.insert(key, value);
        }
    }
    map
}

#[test]
fn tasks_capacity_4111() {
    let example = capacity::compute(&json!({
        "weekStart": "2026-12-14", "workingHours": 32, "timeOffHours": 8,
        "tasks": [
            task("known", json!({"estimated_hours": 20, "due_date": "2026-12-16"})),
            task("unknown", json!({"estimated_hours": null, "due_date": "2026-12-16"})),
        ],
        "proposal": {"hours": 6},
    }));
    assert_eq!(example.totals.capacity, 24.0);
    assert_eq!(example.totals.committed, 20.0);
    assert_eq!(example.totals.free, 4.0);
    assert_eq!(example.totals.projected, 26.0);
    assert_eq!(example.totals.over, 2.0);
    assert_eq!(example.totals.unknown_count, 1);
    assert_eq!(example.totals.committed, 20.0);

    let recurrence = capacity::compute(&json!({
        "weekStart": "2026-12-14", "workingHours": 40,
        "tasks": [
            task("r1", json!({"occurrence_id": "occ-1", "estimated_hours": 10, "due_date": "2026-12-15"})),
            task("r2", json!({"occurrence_id": "occ-1", "estimated_hours": 10, "due_date": "2026-12-15"})),
        ],
    }));
    assert_eq!(recurrence.totals.committed, 10.0);
    assert_eq!(
        capacity::task_identity(&json!({"recurrence_id": "s1", "due_date": "2026-12-15"})),
        capacity::task_identity(&json!({"recurrence_id": "s1", "due_date": "2026-12-15"}))
    );
    assert_ne!(
        capacity::task_identity(&json!({"recurrence_id": "s1", "due_date": "2026-12-15"})),
        capacity::task_identity(&json!({"recurrence_id": "s1", "due_date": "2026-12-22"}))
    );

    assert_eq!(capacity::weekly_hours_for(&json!({"custom_fields": {"weekly_hours": 20}})), 20.0);
    assert_eq!(capacity::weekly_hours_for(&json!({})), 40.0);
    let part_time = capacity::compute(&json!({"weekStart": "2026-12-14", "workingHours": 20}));
    assert_eq!(part_time.totals.capacity, 20.0);
    let holiday = capacity::compute(&json!({
        "weekStart": "2026-12-14", "workingHours": 40, "personId": "p1",
        "timeOff": [{"person_id": "p1", "status": "approved", "date": "2026-12-16", "hours": 8}],
    }));
    assert_eq!(holiday.totals.capacity, 32.0);
    let long_leave = capacity::compute(&json!({
        "weekStart": "2026-12-14", "weeks": 2, "workingHours": 40, "personId": "p1",
        "timeOff": [{"person_id": "p1", "status": "approved", "start_date": "2026-12-14",
            "end_date": "2026-12-25", "hours_requested": 80}],
    }));
    assert_eq!(long_leave.weeks[0].capacity, 0.0);
    assert_eq!(long_leave.weeks[1].capacity, 0.0);
    let carryover = capacity::compute(&json!({
        "weekStart": "2026-12-14", "workingHours": 24, "carryoverHours": 6,
        "tasks": [task("c1", json!({"estimated_hours": 10, "due_date": "2026-12-15"}))],
    }));
    assert_eq!(carryover.totals.committed, 16.0);

    let spanning = capacity::compute(&json!({
        "weekStart": "2026-12-14", "weeks": 2, "workingHours": 24,
        "tasks": [task("s1", json!({"estimated_hours": 20, "due_date": "2026-12-15"}))],
        "proposal": {"hours": 12, "weeks": 2},
    }));
    assert_eq!(spanning.weeks.len(), 2);
    assert_eq!(spanning.weeks[0].projected, 26.0);
    assert_eq!(spanning.weeks[0].over, 2.0);
    assert_eq!(spanning.weeks[1].proposed, 6.0);
    assert_eq!(spanning.weeks[1].over, 0.0);
    assert_eq!(spanning.totals.over, 2.0);
    let per_week = capacity::compute(&json!({
        "weekStart": "2026-12-14", "weeks": 2, "workingHours": 24,
        "proposal": {"perWeek": [6, 4]},
    }));
    assert_eq!(per_week.weeks[0].proposed, 6.0);
    assert_eq!(per_week.weeks[1].proposed, 4.0);

    let blocked = capacity::compute(&json!({
        "weekStart": "2026-12-14", "workingHours": 8,
        "tasks": [task("b1", json!({"estimated_hours": 4, "status": "blocked"}))],
    }));
    assert_eq!(blocked.totals.blocked, 4.0);
    assert_eq!(blocked.totals.blocked_count, 1);
    assert_eq!(blocked.totals.committed, 4.0);
    let excluded = capacity::compute(&json!({
        "weekStart": "2026-12-14", "workingHours": 8, "blockedPolicy": "exclude",
        "tasks": [task("b2", json!({"estimated_hours": 4, "status": "blocked"}))],
    }));
    assert_eq!(excluded.totals.blocked, 4.0);
    assert_eq!(excluded.totals.committed, 0.0);
    let unassigned = capacity::compute(&json!({
        "weekStart": "2026-12-14", "workingHours": 40,
        "unassignedTasks": [
            task("u1", json!({"estimated_hours": 5, "due_date": "2026-12-16"})),
            task("u2", json!({"estimated_hours": null, "due_date": "2026-12-16"})),
        ],
    }));
    assert_eq!(unassigned.unassigned.count, 2);
    assert_eq!(unassigned.unassigned.hours, 5.0);
    assert_eq!(unassigned.unassigned.unknown_count, 1);

    let lines = capacity::describe(&example, true);
    let week = match lines.iter().find(|line| line.kind == "week") {
        Some(line) => line,
        None => {
            assert!(false, "week line");
            return;
        }
    };
    let metrics = week.metrics.join(" ");
    assert!(metrics.contains("24h available"));
    assert!(metrics.contains("20h committed"));
    assert!(metrics.contains("4h free"));
    assert!(week.projection.contains("2h over"));
    assert!(week.unknown.contains("1 task(s) without estimate"));
    assert!(lines.iter().any(|line| line.kind == "unassigned"));

    let candidates = vec![capacity::Candidate {
        id: "bob".to_string(),
        label: "Bob".to_string(),
        free: 4.0,
        over: 2.0,
        unknown_count: 0,
    }];
    let rendered = capacity::render(&example, true, &candidates);
    for needle in [
        "24h available", "20h committed", "4h free", "2h over",
        "1 task(s) without estimate", "0 unassigned task(s)",
    ] {
        assert!(rendered.text.contains(needle), "rendered missing {needle}");
    }
    assert_eq!(rendered.candidate_roles.first().map(String::as_str), Some("listitem"));
    assert_eq!(rendered.click_candidate(0).as_deref(), Some("bob"));

    catalogs_and_wiring();
}

fn catalogs_and_wiring() {
    let english = catalog("en");
    let keys: Vec<String> = english.keys().cloned().collect();
    assert_eq!(keys.len(), 24, "capacity catalogue key count");
    for locale in common::LOCALES {
        let map = catalog(locale);
        let locale_keys: Vec<String> = map.keys().cloned().collect();
        assert_eq!(locale_keys, keys, "{locale} key parity");
        for key in &keys {
            let value = match map.get(key) {
                Some(value) => value,
                None => {
                    assert!(false, "{locale} missing {key}");
                    continue;
                }
            };
            assert!(!value.trim().is_empty(), "{locale} non-empty {key}");
            let expected = match english.get(key) {
                Some(value) => value,
                None => "",
            };
            assert_eq!(
                common::placeholders_lower(value),
                common::placeholders_lower(expected),
                "{locale} placeholders {key}"
            );
        }
    }
    assert!(english.get("tasks-capacity-conflict").map(|text| text.chars().count() > 60).unwrap_or(false));
    let pt = catalog("pt-BR");
    assert!(pt.get("tasks-capacity-conflict").map(|text| text.chars().count() > 60).unwrap_or(false));

    let capacity_source = common::suite("tasks/tasks-assignees-capacity.js");
    let view_source = common::suite("tasks/tasks-assignees-capacity-view.js");
    let assignees = common::suite("tasks/tasks-assignees.js");
    let decisions = common::suite("tasks/tasks-scoped-decisions.js");
    let edit_save = common::suite("tasks/tasks-edit-save.js");
    let css = common::suite("tasks/tasks-assignees-capacity.css");
    let html = common::suite("tasks/tasks.html");

    assert!(!common::matches(&view_source, r#"(?i)method:\s*["'](POST|PATCH|PUT|DELETE)["']"#));
    assert!(!common::matches(&view_source, r"assignee_id\s*="));
    assert!(assignees.contains("GBTasksCapacityView.mount"));
    assert!(assignees.contains("estimated_hours"));
    assert!(decisions.contains("editingTaskRevision"));
    assert!(edit_save.contains("estimated_hours"));
    assert!(edit_save.contains("confirmEditConflict"));
    assert!(html.contains("tasks-edit-save.js"));
    common::require_match(&view_source, r#"setAttribute\("role", "status"\)"#, "status region");
    assert!(view_source.contains("aria-live"));
    assert!(view_source.contains("aria-atomic"));
    assert!(html.contains("tasks-assignees-capacity.js"));
    assert!(html.contains("tasks-assignees-capacity-view.js"));
    assert!(html.contains("tasks-assignees-capacity.css"));
    common::require_match(&css, r"min-height:\s*44px", "44 px target");
    assert!(css.contains("--id-"));
    common::require_match(&css, r"max-width:\s*100%", "max width");
    assert!(css.contains("@media (max-width: 550px)"));
    assert!(css.contains("@media (max-width: 390px)"));

    let types = common::read("botserver/crates/bottasks/src/types.rs");
    let engine = common::read("botserver/crates/bottasks/src/task_api/engine.rs");
    let handlers = common::read("botserver/crates/bottasks/src/task_api/handlers.rs");
    assert!(types.contains("pub estimated_hours: Option<f64>"));
    assert!(types.contains("Option<Option<f64>>"));
    assert!(engine.contains("new_estimated_hours"));
    assert!(handlers.contains("payload.estimated_hours"));
    assert!(capacity_source.contains("window.GBTasksCapacity"));
}
