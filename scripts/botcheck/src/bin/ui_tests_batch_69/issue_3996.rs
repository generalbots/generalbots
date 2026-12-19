use super::plan_import_model::{
    make_tasks, seed_plan, validate_plan_import, ImportRun, Validation,
};
use super::support::{parse_ftl, regex, with_params, LOCALES};
use serde_json::{json, Value};

fn placeholders(text: &str) -> String {
    let mut values: Vec<String> = regex(r"\{[^{}]+?\}")
        .find_iter(text)
        .map(|m| m.as_str().to_string())
        .collect();
    values.sort();
    values.join("|")
}

fn assert_unchanged(run: &ImportRun, before: &(String, String, usize, usize), label: &str) {
    let after = run.snapshot();
    assert_eq!(after.0, before.0, "{label}: Store.data changed");
    assert_eq!(after.1, before.1, "{label}: local cache changed");
    assert_eq!(after.2, before.2, "{label}: storage was written");
    assert_eq!(after.3, before.3, "{label}: a sync request was sent");
}

fn tasks_len(value: &Value) -> usize {
    match value.get("tasks").and_then(|tasks| tasks.as_array()) {
        Some(tasks) => tasks.len(),
        None => 0,
    }
}

fn task_at<'a>(value: &'a Value, index: usize) -> Option<&'a Value> {
    match value.get("tasks").and_then(|tasks| tasks.as_array()) {
        Some(tasks) => tasks.get(index),
        None => None,
    }
}

#[test]
fn validation_units_name_reason_and_record() {
    let valid = json!({"title": "T", "status": "todo", "priority": "low", "tags": [], "depends": []});
    let cases: Vec<(Value, &str, usize)> = vec![
        (json!({"tasks": [null]}), "shape", 1),
        (json!({"tasks": [{"id": "a", "status": "todo"}]}), "title", 1),
        (
            json!({"tasks": [
                {"id": "t-1", "title": "T", "status": "todo", "priority": "low", "tags": [], "depends": []},
                {"id": "t-1", "title": "dup"}
            ]}),
            "id",
            2,
        ),
        (
            json!({"tasks": [{"id": "a", "title": "bad", "start": "2026-01-01"}]}),
            "dates",
            1,
        ),
        (
            json!({"tasks": [{"id": "a", "title": "bad", "start": 20, "end": 10}]}),
            "range",
            1,
        ),
        (
            json!({"tasks": [{"id": "a", "title": "bad", "progress": 101}]}),
            "progress",
            1,
        ),
        (
            json!({"tasks": [{"id": "a", "title": "bad", "status": "doing"}]}),
            "status",
            1,
        ),
        (
            json!({"tasks": [{"id": "a", "title": "bad", "priority": "critical"}]}),
            "priority",
            1,
        ),
        (
            json!({"tasks": [{"id": "a", "title": "bad", "tags": "one"}]}),
            "lists",
            1,
        ),
    ];
    for (plan, reason, index) in cases {
        match validate_plan_import(&plan) {
            Validation::Task {
                index: actual_index,
                reason: actual_reason,
            } => {
                assert_eq!(actual_reason, reason);
                assert_eq!(actual_index, index);
            }
            other => assert!(false, "unexpected validation result for {reason}: {other:?}"),
        }
    }
    assert_eq!(
        validate_plan_import(&json!({"title": "Broken", "tasks": {}})),
        Validation::Error("plan-import-error-tasks".to_string())
    );
    assert_eq!(
        validate_plan_import(&json!([])),
        Validation::Error("plan-invalid-file".to_string())
    );
    match validate_plan_import(&json!({"title": "ok", "tasks": [valid]})) {
        Validation::Valid(tasks) => assert_eq!(tasks.len(), 1),
        other => assert!(false, "valid plan rejected: {other:?}"),
    }
}

#[test]
fn rejections_keep_plan_cache_and_sync_untouched() {
    let mut run = ImportRun::boot(&seed_plan(7));
    let before = run.snapshot();

    run.import_text("{\"title\":\"Broken\",", false);
    assert!(run.last_alert().contains("not valid JSON"));
    assert_eq!(run.input_value, "");
    assert_unchanged(&run, &before, "malformed JSON");

    run.import_text("{\"title\":\"Broken\",\"tasks\":{}}", false);
    assert!(run.last_alert().contains("tasks list"));
    assert_unchanged(&run, &before, "tasks as object");

    let halfway = json!({
        "title": "Half",
        "tasks": [
            {"id": "ok-1", "title": "First", "status": "todo", "priority": "low", "start": 1, "end": 2, "progress": 10, "tags": [], "depends": []},
            {"id": "ok-2", "title": "Second", "status": "done", "priority": "high", "start": 1, "end": 2, "progress": 100, "tags": [], "depends": []},
            {"id": "bad-3", "title": "Third", "status": "todo", "priority": "low", "start": 1, "end": 2, "progress": 140, "tags": [], "depends": []}
        ]
    });
    let halfway_text = match serde_json::to_string(&halfway) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    run.import_text(&halfway_text, false);
    let last = run.last_alert();
    assert!(last.contains("Task 3"));
    assert!(last.contains("progress"));
    assert_unchanged(&run, &before, "malformed task");

    run.import_text("", true);
    assert!(run.last_alert().contains("could not be read"));
    assert_unchanged(&run, &before, "unreadable file");

    run.locale = "pt-BR".to_string();
    let mut tasks = make_tasks(2);
    let good = match tasks.first() {
        Some(task) => task.clone(),
        None => json!({}),
    };
    tasks.truncate(1);
    tasks.push(json!({"id": "bad", "title": "Ruim", "status": "todo", "progress": 999}));
    let pt_plan = match serde_json::to_string(&json!({"title": "Metade", "tasks": tasks})) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    run.import_text(&pt_plan, false);
    let last = run.last_alert();
    assert!(last.contains("A tarefa 2"), "{last}");
    assert!(last.contains("progresso"), "{last}");
    run.locale = "en".to_string();
    assert_eq!(tasks_len(&run.data), 7);
    assert!(good.is_object());
    assert_unchanged(&run, &before, "pt-BR rejection");

    run.modal_answer = false;
    let two = match serde_json::to_string(&seed_plan(2)) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    run.import_text(&two, false);
    assert_eq!(run.confirms.len(), 1);
    match run.confirms.first() {
        Some(confirm) => {
            assert!(confirm.message.contains("Import 2 task"), "{}", confirm.message);
            assert!(
                confirm.message.contains("current plan and its 7 task"),
                "{}",
                confirm.message
            );
        }
        None => assert!(false, "confirmation missing"),
    }
    assert!(run.last_alert().contains("cancelled"));
    assert_unchanged(&run, &before, "cancelled import");
}

#[test]
fn accepted_import_replaces_once_and_catalogs_match() {
    let mut run = ImportRun::boot(&seed_plan(7));
    run.modal_answer = true;
    let plan = json!({
        "title": "Imported plan",
        "tasks": [
            {"id": "keep-1", "title": "  First  ", "status": "review", "priority": "urgent", "start": 10, "end": 20, "progress": 50, "tags": ["a"], "depends": []},
            {"id": "keep-2", "title": "Second", "status": "done", "priority": "low", "start": 20, "end": 30, "progress": 100, "tags": [], "depends": ["keep-1"]},
            {"title": "Only a title"}
        ]
    });
    let text = match serde_json::to_string(&plan) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    run.import_text(&text, false);
    assert_eq!(run.confirms.len(), 1);
    match run.confirms.first() {
        Some(confirm) => assert!(confirm.message.contains("Import 3 task")),
        None => assert!(false, "confirmation missing"),
    }
    assert_eq!(run.data.get("title").and_then(|v| v.as_str()), Some("Imported plan"));
    assert_eq!(tasks_len(&run.data), 3);
    assert_eq!(
        task_at(&run.data, 0).and_then(|task| task.get("id")).and_then(|v| v.as_str()),
        Some("keep-1")
    );
    assert_eq!(
        task_at(&run.data, 0).and_then(|task| task.get("title")).and_then(|v| v.as_str()),
        Some("First")
    );
    let third = task_at(&run.data, 2);
    assert!(third
        .and_then(|task| task.get("id"))
        .and_then(|v| v.as_str())
        .map(|id| id.starts_with("t_"))
        .unwrap_or(false));
    assert_eq!(
        third.and_then(|task| task.get("status")).and_then(|v| v.as_str()),
        Some("todo")
    );
    assert_eq!(
        third.and_then(|task| task.get("progress")).and_then(|v| v.as_i64()),
        Some(0)
    );
    match third.and_then(|task| task.get("tags")).and_then(|v| v.as_array()) {
        Some(tags) => assert_eq!(tags.len(), 0),
        None => assert!(false, "tags missing"),
    }
    assert_eq!(run.input_value, "");
    assert!(run.last_alert().contains("imported with 3 task"));

    let cached = match serde_json::from_str::<Value>(&run.cache) {
        Ok(value) => value,
        Err(_) => json!({}),
    };
    assert_eq!(tasks_len(&cached), 3);
    assert_eq!(run.task_calls(), 3);
    assert_eq!(run.plan_calls(), 1);
    assert!(run.writes > 0);

    let before = run.snapshot();
    run.import_text("{\"title\":\"Broken\",\"tasks\":{}}", false);
    assert_unchanged(&run, &before, "rejection after commit");
    assert_eq!(tasks_len(&run.data), 3);

    let required = [
        "plan-import-error-read",
        "plan-import-error-json",
        "plan-import-error-tasks",
        "plan-import-error-task",
        "plan-import-reason-shape",
        "plan-import-reason-title",
        "plan-import-reason-id",
        "plan-import-reason-dates",
        "plan-import-reason-range",
        "plan-import-reason-progress",
        "plan-import-reason-status",
        "plan-import-reason-priority",
        "plan-import-reason-lists",
        "plan-import-confirm",
        "plan-import-confirm-title",
        "plan-import-cancelled",
    ];
    let english = parse_ftl("botlib/locales/en/plan-import.ftl");
    for locale in LOCALES {
        let table = parse_ftl(&format!("botlib/locales/{locale}/plan-import.ftl"));
        for key in required {
            let value = match table.get(key) {
                Some(text) => text,
                None => {
                    assert!(false, "{locale} is missing {key}");
                    continue;
                }
            };
            let english_value = match english.get(key) {
                Some(text) => text,
                None => "",
            };
            assert_eq!(
                placeholders(value),
                placeholders(english_value),
                "{locale} placeholders differ for {key}"
            );
        }
    }
    let pt = parse_ftl("botlib/locales/pt-BR/plan-import.ftl");
    let confirm_template = match pt.get("plan-import-confirm") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    let confirm = with_params(&confirm_template, &[("count", "12"), ("current", "34")]);
    assert!(confirm.contains("Importar 12 tarefa"), "{confirm}");
    match confirm.find("Cancelar mantém o plano atual") {
        Some(index) => assert!(index > 0),
        None => assert!(false, "pt-BR cancel copy missing"),
    }
    assert!(confirm.chars().count() > 80);
}
