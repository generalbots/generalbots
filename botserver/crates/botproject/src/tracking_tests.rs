use super::*;
use chrono::NaiveDate;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap_or_else(|| NaiveDate::MIN)
}

fn project() -> Project {
    Project {
        id: Uuid::from_u128(1),
        organization_id: Uuid::from_u128(2),
        name: "Commissioning".to_string(),
        description: None,
        start_date: date(2026, 3, 2),
        end_date: Some(date(2026, 3, 6)),
        status: ProjectStatus::Active,
        owner_id: Uuid::nil(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        settings: ProjectSettings::default(),
        status_date: None,
        revision: 0,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
    }
}

fn task(id: u128, name: &str) -> ProjectTask {
    ProjectTask {
        id: Uuid::from_u128(id),
        project_id: Uuid::from_u128(1),
        parent_id: None,
        name: name.to_string(),
        description: None,
        task_type: TaskType::Task,
        start_date: date(2026, 3, 2),
        end_date: date(2026, 3, 6),
        duration_days: 5,
        duration_working_minutes: None,
        percent_complete: 0,
        status: TaskStatus::NotStarted,
        priority: TaskPriority::Normal,
        assigned_to: Vec::new(),
        dependencies: Vec::new(),
        estimated_hours: Some(40.0),
        actual_hours: None,
        cost: Some(100_000.0),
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
        remaining_work_hours: None,
        physical_percent_complete: None,
        percent_work_complete: None,
        actual_work: Vec::new(),
        fixed_cost: None,
        is_manual: None,
        meta: Default::default(),
    }
}

#[test]
fn baseline_slot_names_cover_baseline_and_ten_slots() {
    assert_eq!(baseline_slot_name(0), "Baseline");
    assert_eq!(baseline_slot_name(10), "Baseline10");
}

#[test]
fn actuals_capture_and_reschedule_preserve_history() {
    let mut project = project();
    project.status_date = Some(date(2026, 3, 4));
    let mut task = task(3, "Commissioning");
    let result = apply_task_tracking(
        &project,
        &mut task,
        &UpdateTaskTrackingRequest {
            status_date: Some(date(2026, 3, 4)),
            actual_start: Some(Some(date(2026, 3, 2))),
            actual_finish: None,
            remaining_duration_days: Some(Some(4)),
            remaining_work_hours: Some(Some(32.0)),
            physical_percent_complete: Some(Some(40)),
            percent_work_complete: Some(Some(40)),
            percent_complete: Some(40),
            actual_work: Some(vec![
                DailyActualWork { date: date(2026, 3, 2), hours: 8.0 },
                DailyActualWork { date: date(2026, 3, 3), hours: 8.0 },
            ]),
            fixed_cost: None,
        },
    );
    assert!(result.is_ok());
    let mut tasks = vec![task];
    let changed = reschedule_remaining_work(&project, &mut tasks, date(2026, 3, 4), Some(date(2026, 3, 5)));
    assert_eq!(changed.len(), 1);
    assert_eq!(tasks[0].actual_work.len(), 2);
    assert_eq!(tasks[0].remaining_work_hours, Some(32.0));
}

#[test]
fn reference_earned_value_case() {
    let mut project = project();
    project.status_date = Some(date(2026, 3, 4));
    let mut baseline_task = task(3, "Commissioning");
    baseline_task.start_date = date(2026, 1, 5);
    baseline_task.end_date = date(2026, 1, 9);
    let tasks = vec![baseline_task];
    if let Ok((slot, _revision)) = capture_baseline_revision(BaselineCapture {
        project: &project,
        tasks: &tasks,
        resources: &[],
        assignments: &[],
        slot: 0,
        name: None,
        author: "planner".to_string(),
        reason: "contract".to_string(),
        approved_by: "approver".to_string(),
        approver_id: None,
        effective_at: None,
    }) {
        project.baselines.push(slot);
    }
    assert!(!project.baselines.is_empty());
    let report = calculate_earned_value(
        &project,
        &tasks,
        &[],
        &[],
        0,
        "constant_cpi",
        Some(date(2026, 3, 4)),
    );
    assert!(report.totals.budget_at_completion > 0.0);
    assert!(!report.missing_baseline);
    assert_eq!(report.baseline_slot_name, "Baseline");
    assert!(report.totals.spi.value.is_some());
}
