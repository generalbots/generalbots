#[path = "capacity_model.rs"]
mod capacity_model;
use capacity_model::{
    compute, describe_lines, task_identity, Input, Proposal, Task, TimeOff,
};
use super::support::{
    locale_catalog, require_match, require_no_match, require_text, read, suite, LOCALES,
};
use regex::Regex;
use std::collections::BTreeMap;

fn assert_hours(actual: f64, expected: f64, label: &str) {
    assert!((actual - expected).abs() < 1e-9, "{label}: got {actual}, expected {expected}");
}

fn catalog(locale: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let rx = match Regex::new(r"^(tasks-capacity[\w-]*)\s*=\s*(.*)$") {
        Ok(rx) => rx,
        Err(_) => return map,
    };
    for line in locale_catalog(locale, "ui-productivity.ftl").lines() {
        if let Some(caps) = rx.captures(line) {
            if let (Some(key), Some(value)) = (caps.get(1), caps.get(2)) {
                map.insert(key.as_str().to_string(), value.as_str().to_string());
            }
        }
    }
    map
}

fn placeholders(value: &str) -> String {
    let rx = match Regex::new(r"\{[a-z]+\}") {
        Ok(rx) => rx,
        Err(_) => return String::new(),
    };
    let mut tokens: Vec<String> = rx.find_iter(value).map(|m| m.as_str().to_string()).collect();
    tokens.sort();
    tokens.join(",")
}

#[test]
fn edge_4111_capacity_preview_stays_offline_and_localized() {
    let mut example_input = Input::new(32.0);
    example_input.time_off_hours = 8.0;
    let known = Task {
        estimated_hours: Some(20.0),
        ..Task::new("known")
    };
    let unknown = Task::new("unknown");
    example_input.tasks = vec![known, unknown];
    example_input.proposal = Some(Proposal { hours: 6.0, weeks: 1, per_week: None });
    let example = compute(&example_input);
    assert_hours(example.totals.capacity, 24.0, "capacity = working hours - time off");
    assert_hours(example.totals.committed, 20.0, "known effort is committed");
    assert_hours(example.totals.free, 4.0, "free = capacity - committed");
    assert_hours(example.totals.projected, 26.0, "projected adds proposal");
    assert_hours(example.totals.over, 2.0, "overage after assignment");
    assert_eq!(example.totals.unknown_count, 1);
    assert_hours(example.weeks[0].unknown_count as f64, 1.0, "unknown counted separately");

    let mut recurrence_input = Input::new(40.0);
    recurrence_input.tasks = vec![
        Task {
            occurrence_id: Some("occ-1".to_string()),
            estimated_hours: Some(10.0),
            due_date: Some("2026-12-15".to_string()),
            ..Task::new("r1")
        },
        Task {
            occurrence_id: Some("occ-1".to_string()),
            estimated_hours: Some(10.0),
            due_date: Some("2026-12-15".to_string()),
            ..Task::new("r2")
        },
    ];
    assert_hours(compute(&recurrence_input).totals.committed, 10.0, "recurrence counted once");
    let a = Task {
        recurrence_id: Some("s1".to_string()),
        due_date: Some("2026-12-15".to_string()),
        ..Task::new("")
    };
    let b = Task {
        recurrence_id: Some("s1".to_string()),
        due_date: Some("2026-12-22".to_string()),
        ..Task::new("")
    };
    assert_ne!(task_identity(&a), task_identity(&b), "different occurrence days");

    assert_hours(compute(&Input::new(20.0)).totals.capacity, 20.0, "part-time capacity");
    let mut holiday_input = Input::new(40.0);
    holiday_input.person_id = "p1".to_string();
    holiday_input.time_off = vec![TimeOff {
        person_id: Some("p1".to_string()),
        status: "approved".to_string(),
        date: Some("2026-12-16".to_string()),
        start_date: None,
        end_date: None,
        hours: None,
        hours_requested: None,
    }];
    assert_hours(compute(&holiday_input).totals.capacity, 32.0, "holiday reduces capacity");
    let mut leave_input = Input::new(40.0);
    leave_input.weeks = 2;
    leave_input.person_id = "p1".to_string();
    leave_input.time_off = vec![TimeOff {
        person_id: Some("p1".to_string()),
        status: "approved".to_string(),
        date: None,
        start_date: Some("2026-12-14".to_string()),
        end_date: Some("2026-12-25".to_string()),
        hours: None,
        hours_requested: Some(80.0),
    }];
    let leave = compute(&leave_input);
    assert_hours(leave.weeks[0].capacity, 0.0, "multi-week leave week one");
    assert_hours(leave.weeks[1].capacity, 0.0, "multi-week leave week two");
    let mut carry_input = Input::new(24.0);
    carry_input.carryover_hours = 6.0;
    carry_input.tasks = vec![Task {
        estimated_hours: Some(10.0),
        ..Task::new("c1")
    }];
    assert_hours(compute(&carry_input).totals.committed, 16.0, "carryover adds to committed");

    let mut spanning_input = Input::new(24.0);
    spanning_input.weeks = 2;
    spanning_input.tasks = vec![Task {
        estimated_hours: Some(20.0),
        ..Task::new("s1")
    }];
    spanning_input.proposal = Some(Proposal { hours: 12.0, weeks: 2, per_week: None });
    let spanning = compute(&spanning_input);
    assert_eq!(spanning.weeks.len(), 2);
    assert_hours(spanning.weeks[0].projected, 26.0, "week one carries its share");
    assert_hours(spanning.weeks[0].over, 2.0, "week one overage");
    assert_hours(spanning.weeks[1].proposed, 6.0, "week two share");
    assert_hours(spanning.weeks[1].over, 0.0, "week two no overage");
    assert_hours(spanning.totals.over, 2.0, "totals keep overage");
    let mut per_week_input = Input::new(24.0);
    per_week_input.weeks = 2;
    per_week_input.proposal = Some(Proposal {
        hours: 0.0,
        weeks: 1,
        per_week: Some(vec![6.0, 4.0]),
    });
    let per_week = compute(&per_week_input);
    assert_hours(per_week.weeks[0].proposed, 6.0, "explicit first-week share");
    assert_hours(per_week.weeks[1].proposed, 4.0, "explicit second-week share");

    let mut blocked_input = Input::new(8.0);
    blocked_input.tasks = vec![Task {
        estimated_hours: Some(4.0),
        status: "blocked".to_string(),
        ..Task::new("b1")
    }];
    let blocked = compute(&blocked_input);
    assert_hours(blocked.totals.blocked, 4.0, "blocked effort shown separately");
    assert_eq!(blocked.totals.blocked_count, 1);
    assert_hours(blocked.totals.committed, 4.0, "default reserves blocked effort");
    assert_eq!(blocked.blocked_policy, "reserve");
    let mut excluded_input = Input::new(8.0);
    excluded_input.blocked_policy = "exclude".to_string();
    excluded_input.tasks = vec![Task {
        estimated_hours: Some(4.0),
        status: "blocked".to_string(),
        ..Task::new("b2")
    }];
    let excluded = compute(&excluded_input);
    assert_hours(excluded.totals.blocked, 4.0, "blocked stays visible when excluded");
    assert_hours(excluded.totals.committed, 0.0, "exclude keeps blocked out of committed");
    assert_eq!(excluded.blocked_policy, "exclude");

    let mut unassigned_input = Input::new(40.0);
    unassigned_input.unassigned = vec![
        Task {
            estimated_hours: Some(5.0),
            ..Task::new("u1")
        },
        Task::new("u2"),
    ];
    let unassigned = compute(&unassigned_input);
    assert_eq!(unassigned.unassigned.count, 2);
    assert_hours(unassigned.unassigned.hours, 5.0, "unassigned known hours");
    assert_eq!(unassigned.unassigned.unknown_count, 1);

    let lines = describe_lines(&example, true);
    let week_line = lines.first().cloned().unwrap_or_default();
    for needle in [
        "24h available", "20h committed", "4h free", "2h over", "1 task(s) without estimate",
    ] {
        assert!(week_line.contains(needle), "preview line missing {needle}");
    }
    assert!(lines.iter().any(|line| line.contains("0 unassigned task(s)")));

    let capacity_source = suite("tasks/tasks-assignees-capacity.js");
    let view_source = suite("tasks/tasks-assignees-capacity-view.js");
    let assignees_source = suite("tasks/tasks-assignees.js");
    let decisions_source = suite("tasks/tasks-scoped-decisions.js");
    let edit_save_source = suite("tasks/tasks-edit-save.js");
    let css = suite("tasks/tasks-assignees-capacity.css");
    let html = suite("tasks/tasks.html");
    require_text(&capacity_source, "GBTasksCapacity", "capacity model exported");
    require_no_match(
        &view_source,
        r#"method:\s*["'](POST|PATCH|PUT|DELETE)["']"#,
        "capacity preview issues no write",
    );
    require_no_match(&view_source, r"assignee_id\s*=", "capacity preview sets no assignee");
    for token in [
        "GBTasksCapacityView.mount", "estimated_hours",
    ] {
        require_text(&assignees_source, token, "assignee picker wiring");
    }
    require_text(&decisions_source, "editingTaskRevision", "edit keeps opened revision");
    require_text(&edit_save_source, "estimated_hours", "edit sends estimate");
    require_text(&edit_save_source, "confirmEditConflict", "edit conflict asks before overwrite");
    require_text(&html, "tasks-edit-save.js", "page loads edit save");
    for token in [
        "setAttribute(\"role\", \"status\")", "aria-live", "aria-atomic",
        "task-capacity-candidate", "listitem", "onCandidate",
    ] {
        require_text(&view_source, token, "capacity view accessibility contract");
    }
    for token in [
        "tasks-assignees-capacity.js", "tasks-assignees-capacity-view.js",
        "tasks-assignees-capacity.css",
    ] {
        require_text(&html, token, "page loads capacity asset");
    }
    require_match(&css, r"min-height:\s*44px", "capacity rows keep 44px targets");
    require_text(&css, "--id-", "capacity styles use identity tokens");
    require_match(&css, r"max-width:\s*100%", "panel cannot force horizontal scroll");
    require_text(&css, "@media (max-width: 550px)", "550px app window rule");
    require_text(&css, "@media (max-width: 390px)", "390px phone rule");

    let types = read("botserver/crates/bottasks/src/types.rs");
    let engine = read("botserver/crates/bottasks/src/task_api/engine.rs");
    let handlers = read("botserver/crates/bottasks/src/task_api/handlers.rs");
    require_text(&types, "pub estimated_hours: Option<f64>", "create carries estimate");
    require_text(&types, "Option<Option<f64>>", "update can replace estimate");
    require_text(&engine, "new_estimated_hours", "update merges estimate");
    require_text(&handlers, "payload.estimated_hours", "handler forwards estimate");

    let english = catalog("en");
    let keys: Vec<String> = english.keys().cloned().collect();
    assert_eq!(keys.len(), 24, "capacity catalogue key count");
    for locale in LOCALES {
        let map = catalog(locale);
        let locale_keys: Vec<String> = map.keys().cloned().collect();
        assert_eq!(locale_keys, keys, "{locale} key parity");
        for key in &keys {
            let value = map.get(key).map(|s| s.as_str()).unwrap_or("");
            assert!(!value.trim().is_empty(), "{locale} non-empty {key}");
            assert_eq!(
                placeholders(value),
                placeholders(english.get(key).map(|s| s.as_str()).unwrap_or("")),
                "{locale} placeholders {key}"
            );
        }
    }
    assert!(
        english.get("tasks-capacity-conflict").map(|s| s.len()).unwrap_or(0) > 60,
        "English conflict label is long"
    );
    let pt = catalog("pt-BR");
    assert!(
        pt.get("tasks-capacity-conflict").map(|s| s.len()).unwrap_or(0) > 60,
        "pt-BR conflict label is long"
    );
}
