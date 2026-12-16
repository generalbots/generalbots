use super::common::{require_match, require_text, read, suite, LOCALES};
use super::date_time::{days_from_civil, DAY_MS};
use super::tasks_recurrence::{
    describe_schedule, generate, occurrence_key, preview, Exception, GenerateOptions, OccurrenceRecord,
    RecurrenceWorld, Schedule, Series, SubmitOptions,
};
use serde_json::json;
use std::collections::HashMap;

fn utc_ms(year: i64, month: u32, day: u32) -> i64 {
    days_from_civil(year, month, day) * DAY_MS
}

fn options(horizon_days: i64) -> GenerateOptions {
    GenerateOptions {
        exceptions: HashMap::new(),
        from_utc: None,
        horizon_days,
    }
}

fn result_created(result: &Result<super::tasks_recurrence::CreateResult, super::tasks_recurrence::CreateError>) -> usize {
    match result {
        Ok(value) => value.created,
        Err(_) => 0,
    }
}

#[test]
fn tasks_recurrence_offline() {
    let engine_source = suite("tasks/tasks-recurrence.js");
    for needle in [
        "function generate(schedule, limit, options)",
        "function wallToInstant(year, month, day, hour, minute, timezone)",
        "function describeSchedule(schedule, locale)",
        "function occurrenceKey(seriesId, originalStartUtc)",
    ] {
        require_text(&engine_source, needle, "recurrence engine contract");
    }
    let store_source = suite("tasks/tasks-recurrence-store.js");
    for needle in [
        "function saveSeries(series)",
        "function planMaterialization(series, options)",
        "function buildTaskPayload(title, assigneeId, series, slot)",
        "async function submitCreate(options)",
        "function planEdit(series, key, scope, changes)",
        "function commitSeriesEdit(seriesId, expectedRevision, apply)",
        "async function applyEdit(seriesId, expectedRevision, key, scope, changes, options)",
        "var inFlight = Object.create(null);",
    ] {
        require_text(&store_source, needle, "recurrence store contract");
    }

    let mut weekly = Schedule::new("weekly", "2026-03-02", "09:00", "America/New_York");
    weekly.weekday = Some(1);
    weekly.end = "count".to_string();
    weekly.count = 3;
    let slots = generate(&weekly, 3, &options(60));
    assert_eq!(slots.len(), 3, "weekly preview returns three occurrences");
    assert_eq!(
        slots[0].original_start_utc, "2026-03-02T14:00:00.000Z",
        "first Monday is 09:00 EST"
    );
    assert_eq!(
        slots[1].original_start_utc, "2026-03-09T13:00:00.000Z",
        "the Monday after spring-forward is 09:00 EDT"
    );
    assert_eq!(
        slots[2].original_start_utc, "2026-03-16T13:00:00.000Z",
        "the following Monday keeps 09:00 EDT"
    );
    assert!(
        slots.iter().all(|slot| slot.local_time == "09:00"),
        "every occurrence keeps the 09:00 wall time"
    );

    let mut fall_back = Schedule::new("weekly", "2026-10-26", "09:00", "America/New_York");
    fall_back.weekday = Some(1);
    fall_back.end = "count".to_string();
    fall_back.count = 2;
    let fall_slots = generate(&fall_back, 2, &options(30));
    assert_eq!(
        fall_slots[0].original_start_utc, "2026-10-26T13:00:00.000Z",
        "pre-transition Monday is EDT"
    );
    assert_eq!(
        fall_slots[1].original_start_utc, "2026-11-02T14:00:00.000Z",
        "post-transition Monday is EST"
    );

    let mut monthly = Schedule::new("monthly", "2026-01-31", "09:00", "UTC");
    monthly.monthday = Some(31);
    monthly.end = "count".to_string();
    monthly.count = 4;
    let month_slots = generate(&monthly, 4, &options(400));
    let dates: Vec<String> = month_slots
        .iter()
        .map(|slot| slot.local_date.clone())
        .collect();
    assert_eq!(
        dates.join(","),
        "2026-01-31,2026-03-31,2026-05-31,2026-07-31",
        "February, April and June are skipped for day 31"
    );

    let mut until = Schedule::new("weekly", "2026-12-07", "09:00", "UTC");
    until.weekday = Some(1);
    until.end = "until".to_string();
    until.end_date = "2026-12-21".to_string();
    let until_slots = generate(&until, 10, &options(90));
    assert_eq!(
        until_slots.len(),
        3,
        "the inclusive end date stops the weekly series"
    );
    assert!(
        describe_schedule(&until).contains("2026-12-21"),
        "the rule names the end date"
    );
    assert!(
        describe_schedule(&weekly).contains("3"),
        "the rule names the occurrence count"
    );

    let mut daily = Schedule::new("daily", "2026-12-14", "09:00", "UTC");
    daily.end = "count".to_string();
    daily.count = 6;
    let all = generate(&daily, 6, &options(30));
    assert_eq!(all.len(), 6, "daily series generates all six occurrences");
    let mut exceptions = HashMap::new();
    exceptions.insert(
        all[1].original_start_utc.clone(),
        Exception {
            skipped: true,
            moved_to_utc: None,
        },
    );
    exceptions.insert(
        all[2].original_start_utc.clone(),
        Exception {
            skipped: false,
            moved_to_utc: Some("2026-12-16T16:00:00.000Z".to_string()),
        },
    );
    let exceptions_preview = preview(
        &daily,
        &exceptions,
        3,
        Some(utc_ms(2026, 12, 1)),
        30,
    );
    assert_eq!(
        exceptions_preview[0].local_date, "2026-12-14",
        "the first occurrence survives"
    );
    assert!(
        exceptions_preview[1].local_date == "2026-12-16" && exceptions_preview[1].moved,
        "the moved occurrence keeps its identity but changes its slot"
    );
    assert_eq!(
        exceptions_preview[1].original_start_utc, all[2].original_start_utc,
        "the key remains the original slot after a move"
    );
    assert_eq!(
        exceptions_preview[2].local_date, "2026-12-17",
        "the skipped day does not fill the preview"
    );
    assert_eq!(
        occurrence_key("series-1", &all[2].original_start_utc),
        format!("series-1/{}", all[2].original_start_utc),
        "the occurrence key is series id plus original slot"
    );

    let mut world = RecurrenceWorld::new();
    let mut horizon_series = Series::new(
        "series-horizon",
        1,
        Schedule::new("weekly", "2026-12-14", "09:00", "UTC"),
    );
    horizon_series.schedule.weekday = Some(1);
    horizon_series.schedule.end = "never".to_string();
    let materialized = world.plan_materialization(
        &horizon_series,
        Some(utc_ms(2026, 12, 14)),
        28,
        20,
    );
    assert!(
        materialized.len() >= 4 && materialized.len() <= 5,
        "materialization is bounded by the horizon"
    );
    let payload =
        world.build_task_payload("Close the week", "user-1", &horizon_series, &materialized[0]);
    assert_eq!(
        payload.get("series_id"),
        Some(&json!("series-horizon")),
        "the payload carries the series"
    );
    assert_eq!(
        payload.get("occurrence_start"),
        Some(&json!(materialized[0].original_start_utc)),
        "the payload carries the original slot"
    );
    assert!(
        payload.get("schedule").is_none() && payload.get("enabled").is_none(),
        "a manual occurrence has no automated schedule"
    );
    assert!(
        world.calls.is_empty(),
        "building a payload does not make a request"
    );

    let mut retry_world = RecurrenceWorld::new();
    retry_world.queue_reject("network down");
    let mut retry_schedule = Schedule::new("daily", "2026-12-14", "09:00", "UTC");
    retry_schedule.end = "count".to_string();
    retry_schedule.count = 1;
    let retry_options = SubmitOptions::new(
        "Close",
        retry_schedule.clone(),
        utc_ms(2026, 12, 14),
        1,
        "series-retry",
    );
    let failed = retry_world.submit_create(&retry_options);
    assert!(
        failed.is_err(),
        "the failed attempt reports no created occurrence"
    );
    if let Err(error) = failed {
        assert_eq!(
            error.created, 0,
            "the failed attempt reports no created occurrence"
        );
    }
    let retry = retry_world.submit_create(&retry_options);
    assert!(retry.is_ok(), "the retry materializes the occurrence");
    if let Ok(result) = retry {
        assert_eq!(result.created, 1, "the retry materializes the occurrence");
    }
    let third = retry_world.submit_create(&retry_options);
    assert!(third.is_ok(), "a third submit completes");
    if let Ok(result) = third {
        assert_eq!(result.created, 0, "a third submit creates no duplicate");
    }
    assert_eq!(
        retry_world.calls.len(),
        2,
        "exactly one successful POST for the occurrence"
    );
    assert_eq!(
        retry_world.calls[1]
            .headers
            .get("Idempotency-Key")
            .map(|key| key.contains("2026-12-14")),
        Some(true),
        "the retry request carries the original-slot idempotency key"
    );

    let mut race_world = RecurrenceWorld::new();
    let mut race_schedule = Schedule::new("daily", "2026-12-14", "09:00", "UTC");
    race_schedule.end = "count".to_string();
    race_schedule.count = 1;
    let race_options = SubmitOptions::new(
        "Close",
        race_schedule,
        utc_ms(2026, 12, 14),
        1,
        "series-race",
    );
    let first = race_world.submit_create(&race_options);
    let second = race_world.submit_create(&race_options);
    assert_eq!(
        race_world.calls.len(),
        1,
        "simultaneous submits create one occurrence"
    );
    assert_eq!(
        result_created(&first) + result_created(&second),
        1,
        "only one simultaneous caller reports the creation"
    );

    let mut edit_world = RecurrenceWorld::new();
    let mut edit_series = Series::new(
        "series-edit",
        1,
        Schedule::new("daily", "2026-12-14", "09:00", "UTC"),
    );
    edit_series.occurrences.insert(
        "0".to_string(),
        OccurrenceRecord {
            task_id: Some("a".to_string()),
            original_start_utc: "2026-12-14T09:00:00.000Z".to_string(),
            start_utc: None,
            status: "materialized".to_string(),
        },
    );
    edit_series.occurrences.insert(
        "1".to_string(),
        OccurrenceRecord {
            task_id: Some("b".to_string()),
            original_start_utc: "2026-12-15T09:00:00.000Z".to_string(),
            start_utc: None,
            status: "completed".to_string(),
        },
    );
    edit_series.occurrences.insert(
        "2".to_string(),
        OccurrenceRecord {
            task_id: Some("c".to_string()),
            original_start_utc: "2026-12-16T09:00:00.000Z".to_string(),
            start_utc: None,
            status: "materialized".to_string(),
        },
    );
    edit_world.save_series(edit_series.clone());
    let plan = edit_world.plan_edit(
        &edit_series,
        "0",
        "following",
        &json!({"title": "New title"}),
    );
    match plan {
        Ok(plan) => {
            let keys: Vec<String> = plan.updates.iter().map(|entry| entry.key.clone()).collect();
            assert_eq!(
                keys.join(","),
                "0,2",
                "the completed occurrence is filtered out of the edit"
            );
            assert_eq!(
                plan.completed.join(","),
                "1",
                "the completed occurrence is reported as preserved"
            );
        }
        Err(_) => assert!(false, "the edit plan builds"),
    }
    assert!(
        edit_world
            .commit_series_edit("series-edit", Some(1), None)
            .is_ok(),
        "the first edit advances the revision"
    );
    assert_eq!(
        edit_world
            .get_series("series-edit")
            .map(|series| series.revision),
        Some(2),
        "the first edit advances the revision"
    );
    let conflict = edit_world.commit_series_edit("series-edit", Some(1), None);
    assert!(conflict.is_err(), "a simultaneous edit is rejected as stale");
    if let Err(message) = conflict {
        assert!(
            message.contains("changed"),
            "a simultaneous edit is rejected as stale"
        );
    }
    assert_eq!(
        edit_world
            .get_series("series-edit")
            .map(|series| series.revision),
        Some(2),
        "the stale edit did not advance the revision"
    );

    let mut race_edit_world = RecurrenceWorld::new();
    let mut race_edit_series = Series::new(
        "series-race-edit",
        1,
        Schedule::new("daily", "2026-12-14", "09:00", "UTC"),
    );
    race_edit_series.occurrences.insert(
        "0".to_string(),
        OccurrenceRecord {
            task_id: Some("a".to_string()),
            original_start_utc: "2026-12-14T09:00:00.000Z".to_string(),
            start_utc: None,
            status: "materialized".to_string(),
        },
    );
    race_edit_world.save_series(race_edit_series);
    let first_edit = race_edit_world.apply_edit(
        "series-race-edit",
        Some(1),
        "0",
        "this",
        &json!({"title": "First"}),
    );
    let second_edit = race_edit_world.apply_edit(
        "series-race-edit",
        Some(1),
        "0",
        "this",
        &json!({"title": "Second"}),
    );
    let fulfilled = [first_edit.is_ok(), second_edit.is_ok()]
        .iter()
        .filter(|value| **value)
        .count();
    assert_eq!(fulfilled, 1, "one simultaneous edit wins");
    assert!(
        matches!(&second_edit, Err(message) if message.contains("changed")),
        "the other simultaneous edit is refused as stale"
    );
    assert_eq!(
        race_edit_world.calls.len(),
        1,
        "the refused edit sends no PATCH"
    );

    let keys = [
        "tasks-repeat",
        "tasks-repeat-none",
        "tasks-repeat-daily",
        "tasks-repeat-weekly",
        "tasks-repeat-monthly",
        "tasks-repeat-start",
        "tasks-repeat-time",
        "tasks-repeat-weekday",
        "tasks-repeat-monthday",
        "tasks-repeat-timezone",
        "tasks-repeat-end",
        "tasks-repeat-end-never",
        "tasks-repeat-end-until",
        "tasks-repeat-end-count",
        "tasks-repeat-count-label",
        "tasks-repeat-rule-weekly",
        "tasks-repeat-rule-monthly",
        "tasks-repeat-rule-daily",
        "tasks-repeat-rule-end-until",
        "tasks-repeat-rule-end-count",
        "tasks-repeat-rule-end-never",
        "tasks-repeat-skip",
        "tasks-repeat-move",
        "tasks-repeat-moved",
        "tasks-repeat-empty",
        "tasks-repeat-required",
        "tasks-repeat-created",
        "tasks-repeat-partial",
        "tasks-repeat-series",
        "tasks-repeat-scope",
        "tasks-repeat-scope-this",
        "tasks-repeat-scope-following",
        "tasks-repeat-cancel-future",
        "tasks-repeat-cancelled",
        "tasks-repeat-conflict",
        "tasks-repeat-completed-preserved",
        "tasks-repeat-saved",
        "tasks-repeat-save-failed",
    ];
    for locale in LOCALES {
        let source = read(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        for key in keys {
            require_match(
                &source,
                &format!("(?m)^{key}\\s*="),
                &format!("catalog {locale} carries {key}"),
            );
        }
    }
    let html = suite("tasks/tasks.html");
    let html_lines = html.matches('\n').count();
    assert!(
        html_lines <= 450,
        "tasks.html stays at or below 450 lines (found {html_lines})"
    );
    assert!(
        html.contains("task-create-repeat-mount") && html.contains("task-edit-series-mount"),
        "tasks.html carries both recurrence mount points"
    );
    assert!(
        html.contains("tasks-recurrence-boot.js"),
        "tasks.html loads the recurrence boot module"
    );
    let boot = suite("tasks/tasks-recurrence-boot.js");
    for id in [
        "task-create-repeat-timezone",
        "task-create-occurrences",
        "task-edit-series-scope",
    ] {
        require_text(&boot, id, "the boot markup carries the recurrence id");
    }
}
