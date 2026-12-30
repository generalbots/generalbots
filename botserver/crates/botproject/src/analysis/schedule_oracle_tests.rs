//! #4792 C4 — independent Project schedule oracle fixture.
//!
//! `tests/fixtures/schedule_oracle_4792.json` holds baseline dates, work and
//! dependencies plus expected dates/float/critical path computed by
//! `scripts/tests/issue_4792_schedule_oracle.py`, which never imports the Rust
//! scheduler. This test builds the real `ProjectTask` inputs from that fixture
//! and asserts the production CPM result agrees with the independent oracle.
use super::*;
use serde::Deserialize;
use std::collections::HashMap;

const FIXTURE: &str = include_str!("../../tests/fixtures/schedule_oracle_4792.json");

#[derive(Debug, Deserialize)]
struct Fixture {
    project_id: Uuid,
    project_start: NaiveDate,
    settings: SettingsFixture,
    baseline: BaselineFixture,
    oracle: OracleFixture,
}

#[derive(Debug, Deserialize)]
struct SettingsFixture {
    working_days: Vec<String>,
    #[serde(default)]
    holidays: Vec<NaiveDate>,
}

#[derive(Debug, Deserialize)]
struct BaselineFixture {
    total_work_hours: f32,
    tasks: Vec<TaskFixture>,
}

#[derive(Debug, Deserialize)]
struct TaskFixture {
    task_id: Uuid,
    name: String,
    baseline_start: NaiveDate,
    baseline_finish: NaiveDate,
    duration_days: u32,
    work_hours: f32,
    remaining_work_hours: f32,
    #[serde(default)]
    dependencies: Vec<DependencyFixture>,
}

#[derive(Debug, Deserialize)]
struct DependencyFixture {
    predecessor_id: Uuid,
    dependency_type: DependencyType,
    lag_days: i32,
}

#[derive(Debug, Deserialize)]
struct OracleFixture {
    project_start: NaiveDate,
    project_end: NaiveDate,
    total_duration_days: u32,
    critical_path_tasks: Vec<Uuid>,
    fs_lag_checks: Vec<FsLagCheck>,
    tasks: Vec<TaskOracle>,
}

#[derive(Debug, Deserialize)]
struct FsLagCheck {
    predecessor_id: Uuid,
    successor_id: Uuid,
    lag_days: i32,
    shift_working_days: i32,
    expected_start: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct TaskOracle {
    task_id: Uuid,
    name: String,
    baseline_start: NaiveDate,
    baseline_finish: NaiveDate,
    duration_days: u32,
    work_hours: f32,
    remaining_work_hours: f32,
    dependency_count: usize,
    early_start: NaiveDate,
    early_finish: NaiveDate,
    late_start: NaiveDate,
    late_finish: NaiveDate,
    total_float_days: i64,
    free_float_days: i64,
    is_critical: bool,
}

fn parse_fixture() -> Fixture {
    serde_json::from_str(FIXTURE).expect("schedule oracle fixture JSON")
}

fn weekday_from_fixture(name: &str) -> Weekday {
    match name.to_ascii_lowercase().as_str() {
        "monday" => Weekday::Monday,
        "tuesday" => Weekday::Tuesday,
        "wednesday" => Weekday::Wednesday,
        "thursday" => Weekday::Thursday,
        "friday" => Weekday::Friday,
        "saturday" => Weekday::Saturday,
        "sunday" => Weekday::Sunday,
        other => panic!("unknown fixture weekday {other}"),
    }
}

fn settings_from_fixture(settings: &SettingsFixture) -> ProjectSettings {
    ProjectSettings {
        working_days: settings
            .working_days
            .iter()
            .map(|name| weekday_from_fixture(name))
            .collect(),
        holidays: settings.holidays.clone(),
        ..ProjectSettings::default()
    }
}

fn project_task(project_id: Uuid, source: &TaskFixture) -> ProjectTask {
    ProjectTask {
        id: source.task_id,
        project_id,
        parent_id: None,
        name: source.name.clone(),
        description: None,
        task_type: TaskType::Task,
        start_date: source.baseline_start,
        end_date: source.baseline_finish,
        duration_days: source.duration_days,
        duration_working_minutes: None,
        percent_complete: 0,
        status: TaskStatus::NotStarted,
        priority: TaskPriority::Normal,
        assigned_to: Vec::new(),
        dependencies: source
            .dependencies
            .iter()
            .map(|dependency| TaskDependency {
                predecessor_id: dependency.predecessor_id,
                dependency_type: dependency.dependency_type,
                lag_days: dependency.lag_days,
                lag_working_ticks: None,
            })
            .collect(),
        estimated_hours: Some(source.work_hours),
        actual_hours: None,
        cost: None,
        notes: None,
        wbs: "1".to_string(),
        outline_level: 1,
        is_milestone: false,
        is_summary: false,
        is_critical: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        actual_start: None,
        actual_finish: None,
        remaining_duration_days: None,
        remaining_work_hours: Some(source.remaining_work_hours),
        physical_percent_complete: None,
        percent_work_complete: None,
        actual_work: Vec::new(),
        fixed_cost: None,
        is_manual: None,
        meta: Default::default(),
    }
}

fn assert_close(actual: f32, expected: f32, label: &str) {
    assert!(
        (actual - expected).abs() <= 0.001,
        "{label}: expected {expected}, got {actual}"
    );
}

#[test]
fn fixture_preserves_baseline_dates_work_and_dependencies() {
    let fixture = parse_fixture();
    let total_work: f32 = fixture.baseline.tasks.iter().map(|task| task.work_hours).sum();
    assert_close(total_work, fixture.baseline.total_work_hours, "baseline work sum");
    assert_eq!(fixture.baseline.tasks.len(), fixture.oracle.tasks.len());

    let by_id: HashMap<Uuid, &TaskOracle> = fixture
        .oracle
        .tasks
        .iter()
        .map(|row| (row.task_id, row))
        .collect();
    for source in &fixture.baseline.tasks {
        let expected = by_id
            .get(&source.task_id)
            .expect("oracle row for baseline task");
        assert_eq!(source.name, expected.name);
        assert_eq!(source.baseline_start, expected.baseline_start);
        assert_eq!(source.baseline_finish, expected.baseline_finish);
        assert_eq!(source.duration_days, expected.duration_days);
        assert_eq!(source.dependencies.len(), expected.dependency_count);
        assert_close(source.work_hours, expected.work_hours, "task work");
        assert_close(
            source.remaining_work_hours,
            expected.remaining_work_hours,
            "task remaining work",
        );
        let task = project_task(fixture.project_id, source);
        assert_eq!(task.start_date, source.baseline_start);
        assert_eq!(task.end_date, source.baseline_finish);
        assert_eq!(task.dependencies.len(), source.dependencies.len());
        assert_eq!(task.estimated_hours, Some(source.work_hours));
        assert_eq!(task.remaining_work_hours, Some(source.remaining_work_hours));
    }
}

#[test]
fn schedule_matches_independent_oracle_calendar_lags_and_float() {
    let fixture = parse_fixture();
    let settings = settings_from_fixture(&fixture.settings);
    let tasks: Vec<ProjectTask> = fixture
        .baseline
        .tasks
        .iter()
        .map(|source| project_task(fixture.project_id, source))
        .collect();
    let result = build_schedule(&tasks, &settings, fixture.project_start);

    assert!(result.conflicts.is_empty(), "fixture should have no conflicts");
    assert_eq!(result.project_start, fixture.oracle.project_start);
    assert_eq!(result.project_end, fixture.oracle.project_end);
    assert_eq!(result.critical_path(), fixture.oracle.critical_path_tasks);

    for expected in &fixture.oracle.tasks {
        let actual = result
            .tasks
            .get(&expected.task_id)
            .expect("scheduled fixture task");
        assert_eq!(actual.early_start, expected.early_start, "{} start", expected.name);
        assert_eq!(actual.early_finish, expected.early_finish, "{} finish", expected.name);
        assert_eq!(actual.late_start, expected.late_start, "{} late start", expected.name);
        assert_eq!(actual.late_finish, expected.late_finish, "{} late finish", expected.name);
        assert_eq!(
            actual.total_float_days, expected.total_float_days,
            "{} total float",
            expected.name
        );
        assert_eq!(
            actual.free_float_days, expected.free_float_days,
            "{} free float",
            expected.name
        );
        assert_eq!(actual.is_critical, expected.is_critical, "{} critical", expected.name);
    }

    for check in &fixture.oracle.fs_lag_checks {
        let predecessor = result
            .tasks
            .get(&check.predecessor_id)
            .expect("fs predecessor");
        let successor = result
            .tasks
            .get(&check.successor_id)
            .expect("fs successor");
        assert_eq!(
            successor.early_start, check.expected_start,
            "FS lag {} from {} to {} (shift {} working days)",
            check.lag_days, check.predecessor_id, check.successor_id, check.shift_working_days
        );
        assert!(
            predecessor.early_finish < successor.early_start,
            "FS successor starts after predecessor finish"
        );
    }

    let analysis = build_critical_path_analysis_for_project(
        fixture.project_id,
        &tasks,
        &settings,
        fixture.project_start,
        None,
        Utc::now(),
    );
    assert!(analysis.conflicts.is_empty());
    assert_eq!(analysis.critical_path_tasks, fixture.oracle.critical_path_tasks);
    assert_eq!(analysis.total_duration_days, fixture.oracle.total_duration_days);
    assert_eq!(analysis.float_analysis.len(), fixture.oracle.tasks.len());
}
