use super::support::OrAssert;
use super::project_model::{
    analysis_from_fixture, analysis_markup, create_task_payload, date_from_day, day_number, days_label,
    duration_label, duration_of, gantt_title, has_key_line, inclusive_duration_days, local_schedule,
    task_duration_days, Dependency, Task,
};
use super::support::{read, require_text, suite};
use serde_json::Value;

const TASK_A: &str = "37450000-0000-4000-8000-000000000001";
const TASK_B: &str = "37450000-0000-4000-8000-000000000002";
const FIXTURE_PATH: &str = "botui/ui/suite/tests/fixtures/project/analysis_3745.json";
const LOCALES: &[&str] = &["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn task(id: &str, start: &str, duration: i64) -> Task {
    let day = day_number(start).unwrap_or(0);
    Task {
        id: id.to_string(),
        name: id.to_uppercase(),
        start_date: Some(start.to_string()),
        end_date: Some(date_from_day(day + duration - 1)),
        duration_days: Some(duration),
        ..Task::default()
    }
}

fn task_with_dependency(id: &str, start: &str, duration: i64, predecessor: &str) -> Task {
    let mut value = task(id, start, duration);
    value.dependencies.push(Dependency {
        predecessor_id: predecessor.to_string(),
        dependency_type: "finish_to_start".into(),
        lag_days: 0,
    });
    value
}

#[test]
fn inclusive_duration_arithmetic_matches_schedule_contract() {
    assert_eq!(inclusive_duration_days("2026-01-05", "2026-01-07"), 3);
    assert_eq!(inclusive_duration_days("2026-01-05", "2026-01-05"), 1);
    assert_eq!(inclusive_duration_days("2026-01-07", "2026-01-05"), 1);
}

#[test]
fn display_duration_prefers_stored_duration_then_date_span() {
    let stored = Task {
        duration_days: Some(3),
        ..Task::default()
    };
    assert_eq!(task_duration_days(&stored), Some(3));
    let span = Task {
        start_date: Some("2026-01-05".into()),
        end_date: Some("2026-01-07".into()),
        ..Task::default()
    };
    assert_eq!(task_duration_days(&span), Some(3));
    let milestone = Task {
        is_milestone: true,
        duration_days: Some(0),
        ..Task::default()
    };
    assert_eq!(task_duration_days(&milestone), Some(0));
    let long_milestone = Task {
        is_milestone: true,
        duration_days: Some(2),
        ..Task::default()
    };
    assert_eq!(task_duration_days(&long_milestone), Some(2));
    assert_eq!(task_duration_days(&Task::default()), None);
}

#[test]
fn cpm_duration_semantics_remain_inclusive() {
    let stored = Task {
        duration_days: Some(3),
        ..Task::default()
    };
    assert_eq!(duration_of(&stored), 3);
    let span = Task {
        start_date: Some("2026-01-05".into()),
        end_date: Some("2026-01-07".into()),
        ..Task::default()
    };
    assert_eq!(duration_of(&span), 3);
    let milestone = Task {
        is_milestone: true,
        duration_days: Some(0),
        ..Task::default()
    };
    assert_eq!(duration_of(&milestone), 0);
    let long_milestone = Task {
        is_milestone: true,
        duration_days: Some(2),
        ..Task::default()
    };
    assert_eq!(duration_of(&long_milestone), 2);
}

#[test]
fn server_create_and_update_keep_end_date_inside_inclusive_duration() {
    let create = read("botserver/crates/botproject/src/handlers/forbidden.rs");
    let update = read("botserver/crates/botproject/src/handlers/get_timeline.rs");
    assert!(
        create.contains("duration_days.max(1).saturating_mul(day_minutes)"),
        "create duration counts the inclusive working day"
    );
    assert!(
        create.contains("add_working_minutes("),
        "create computes finish on the project working calendar"
    );
    assert!(
        update.contains("working_end_date("),
        "update computes the inclusive working end date"
    );
    assert!(
        update.contains("saturating_sub(1)"),
        "update inclusive end date offset missing"
    );
    for source in [&create, &update] {
        assert!(
            !source.contains("Duration::days(req.duration_days as i64)"),
            "exclusive end date returned"
        );
        assert!(
            !source.contains("Duration::days(duration_days as i64)"),
            "exclusive end date returned"
        );
    }
}

#[test]
fn task_entry_posts_inclusive_duration_once() {
    let source = suite("project/project-import.js");
    require_text(
        &source,
        "inclusiveDurationDays(start, end || start)",
        "createTask uses inclusive count",
    );
    require_text(&source, "duration_days: duration_days", "payload sends duration_days");
    require_text(
        &source,
        "/api/projects/${currentProjectId}/tasks",
        "task entry endpoint",
    );
    let (url, body) = create_task_payload(
        "Design mockups",
        "2026-01-05",
        "2026-01-07",
        "37450000-0000-4000-8000-000000000000",
    );
    assert_eq!(url, "/api/projects/37450000-0000-4000-8000-000000000000/tasks");
    assert_eq!(body.get("name").and_then(Value::as_str), Some("Design mockups"));
    assert_eq!(body.get("start_date").and_then(Value::as_str), Some("2026-01-05"));
    assert_eq!(body.get("duration_days").and_then(Value::as_i64), Some(3));
    assert_ne!(body.get("duration_days").and_then(Value::as_i64), Some(2));
}

#[test]
fn table_duration_column_renders_inclusive_duration_never_dash() {
    let state = suite("project/project-state_a.js");
    require_text(
        &state,
        r#"<div class="col-duration">${projectDurationText(task)}</div>"#,
        "table renders duration via helper",
    );
    require_text(&state, "return projectDurationLabel(task)", "helper delegates to analysis label");
    let analysis = suite("project/project-analysis.js");
    require_text(&analysis, "project-days-value", "days label locale key");
    require_text(&analysis, "{ $days }d", "days label fallback");
    let cell = duration_label(&task("a", "2026-01-05", 3));
    assert_eq!(cell, "3d");
    assert_ne!(cell.trim(), "-");
}

#[test]
fn task_detail_surfaces_late_dates_float_and_elapsed_span_from_api() {
    let text = read(FIXTURE_PATH);
    let fixture: Value =
        serde_json::from_str(&text).unwrap_or_else(|error| { assert!(false, "fixture JSON: {error}"); loop {} });
    let analysis = analysis_from_fixture(&fixture, TASK_A).or_assert("analysis row for A");
    assert_eq!(analysis.elapsed_span, Some(7.0));
    let markup = analysis_markup(&analysis);
    for token in [
        "Late start",
        "2026-01-01",
        "Late finish",
        "2026-01-03",
        "Total float",
        "Free float",
        "Elapsed span",
        "0d",
        "7d",
    ] {
        assert!(markup.contains(token), "{token} missing: {markup}");
    }
    let source = suite("project/project-analysis.js");
    require_text(&source, r#"row.late_start || "-""#, "late start from API row");
    require_text(
        &source,
        "elapsedSpan: window.currentProjectAnalysis.total_duration_days",
        "elapsed span from API response",
    );
    require_text(&source, "td-section td-analysis", "analysis block class");
    for key in [
        "project-analysis-title",
        "project-analysis-late-start",
        "project-analysis-late-finish",
        "project-analysis-total-float",
        "project-analysis-free-float",
        "project-analysis-elapsed-span",
    ] {
        require_text(&source, key, "analysis i18n key");
    }
    let state = suite("project/project-state_a.js");
    require_text(&state, "${projectAnalysisSection(taskId)}", "task detail renders analysis");
}

#[test]
fn task_detail_falls_back_to_local_schedule_without_api_read() {
    let tasks = vec![
        task("a", "2026-01-01", 3),
        task_with_dependency("b", "2026-01-01", 2, "a"),
    ];
    let result = local_schedule(&tasks);
    assert_eq!(result.span_days, 5);
    let analysis = result.tasks.get("a").or_assert("local analysis for a");
    assert_eq!(analysis.late_start_date, "2026-01-01");
    let markup = analysis_markup(analysis);
    for token in ["Late start", "2026-01-01", "Elapsed span", "5d"] {
        assert!(markup.contains(token), "{token} missing: {markup}");
    }
    let source = suite("project/project-analysis.js");
    require_text(&source, "computed.lateStartDate", "local late start fallback");
    require_text(&source, "elapsedSpan: result.spanDays", "local elapsed span fallback");
}

#[test]
fn gantt_tooltip_carries_duration_and_computed_analysis_values() {
    let mut tasks = vec![task("a", "2026-01-01", 3), task("b", "2026-01-01", 2)];
    tasks[1].dependencies.push(Dependency {
        predecessor_id: "a".into(),
        dependency_type: "finish_to_start".into(),
        lag_days: 0,
    });
    let result = local_schedule(&tasks);
    assert_eq!(result.tasks.len(), 2, "two gantt bars rendered");
    let analysis = result.tasks.get("a").or_assert("analysis for bar a");
    let title = gantt_title(&tasks[0], analysis, result.span_days);
    for token in [
        "3d",
        "Late start 2026-01-01",
        "Late finish 2026-01-03",
        "Total float 0d",
        "Free float 0d",
        "Elapsed span 5d",
    ] {
        assert!(title.contains(token), "{token} missing: {title}");
    }
    assert_eq!(days_label(5.0), "5d");
    let gantt = suite("project/project-gantt.js");
    require_text(&gantt, "ganttAnalysisText(analysis, spanDays)", "bar title includes analysis");
    require_text(&gantt, "ganttTaskDurationDays", "bar duration helper");
    require_text(&gantt, "project-analysis-late-start", "tooltip late start key");
    require_text(&gantt, "project-analysis-elapsed-span", "tooltip elapsed span key");
}

#[test]
fn every_locale_catalog_carries_new_analysis_keys() {
    let keys = [
        "project-days-value",
        "project-analysis-title",
        "project-analysis-late-start",
        "project-analysis-late-finish",
        "project-analysis-total-float",
        "project-analysis-free-float",
        "project-analysis-elapsed-span",
    ];
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in keys {
            assert!(has_key_line(&catalog, key), "{locale} missing {key}");
        }
    }
}
