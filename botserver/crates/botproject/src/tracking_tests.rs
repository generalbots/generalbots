use super::*;
use crate::reporting::{
    build_reporting_snapshot, export_reporting_snapshot_json, publish_performance_measures,
    PERFORMANCE_MEASURES,
};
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
        revision_rollbacks: Vec::new(),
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
            base_revision: None,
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

fn resource(id: u128, standard: Option<f64>, overtime: Option<f64>) -> Resource {
    Resource {
        id: Uuid::from_u128(id),
        project_id: Uuid::from_u128(1),
        user_id: None,
        name: format!("Resource {id}"),
        resource_type: ResourceType::Work,
        email: None,
        max_units: 100.0,
        standard_rate: standard,
        overtime_rate: overtime,
        cost_per_use: None,
        calendar_id: None,
        created_at: Utc::now(),
        meta: Default::default(),
    }
}

fn assignment(id: u128, task_id: uuid::Uuid, resource_id: uuid::Uuid, hours: f32) -> ResourceAssignment {
    ResourceAssignment {
        id: Uuid::from_u128(id),
        task_id,
        resource_id,
        units: 100.0,
        work_hours: hours,
        start_date: date(2026, 1, 5),
        end_date: date(2026, 1, 16),
        cost: 0.0,
        meta: Default::default(),
    }
}

fn capture_baseline(
    project: &mut Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) {
    match capture_baseline_revision(BaselineCapture {
        project: &*project,
        tasks,
        resources,
        assignments,
        slot: 0,
        name: None,
        author: "planner".to_string(),
        reason: "contract baseline".to_string(),
        approved_by: "approver".to_string(),
        approver_id: None,
        effective_at: None,
    }) {
        Ok((slot, _revision)) => {
            if let Some(existing) = project.baselines.iter_mut().find(|value| value.slot == 0) {
                *existing = slot;
            } else {
                project.baselines.push(slot);
            }
        }
        Err(issues) => panic!("baseline capture failed: {issues:?}"),
    }
}

fn assert_close(actual: f64, expected: f64, digits: i32) {
    let tolerance = 10_f64.powi(-digits);
    assert!(
        (actual - expected).abs() < tolerance,
        "expected {expected}, got {actual}"
    );
}

fn row_for(report: &EarnedValueReport, id: u128) -> EarnedValueRow {
    match report.rows.iter().find(|row| row.task_id == Uuid::from_u128(id)) {
        Some(row) => row.clone(),
        None => panic!("row {id} missing from earned-value report"),
    }
}

fn period_for(report: &EarnedValueReport, day: NaiveDate) -> TimePhasedValue {
    match report
        .cumulative_by_period
        .iter()
        .find(|entry| entry.date == day)
    {
        Some(entry) => entry.clone(),
        None => panic!("period {day} missing from earned-value report"),
    }
}

#[test]
fn reference_earned_value_case_matches_the_review_numbers() {
    let mut project = project();
    project.revision = 7;
    project.status_date = Some(date(2026, 1, 9));
    let resource = resource(7, Some(1_200.0), None);
    let assignment = assignment(8, Uuid::from_u128(3), resource.id, 80.0);
    let baseline_task = {
        let mut value = task(3, "Commissioning");
        value.start_date = date(2026, 1, 5);
        value.end_date = date(2026, 1, 16);
        value.duration_days = 10;
        value.estimated_hours = Some(80.0);
        value.cost = Some(100_000.0);
        value
    };
    capture_baseline(
        &mut project,
        std::slice::from_ref(&baseline_task),
        std::slice::from_ref(&resource),
        std::slice::from_ref(&assignment),
    );
    let mut current = baseline_task;
    current.percent_complete = 40;
    current.physical_percent_complete = Some(40);
    current.actual_start = Some(date(2026, 1, 5));
    current.actual_work = (5..=9)
        .map(|day| DailyActualWork {
            date: date(2026, 1, day),
            hours: 8.0,
        })
        .collect();
    let report = calculate_earned_value(
        &project,
        &[current],
        &[resource],
        &[assignment],
        0,
        "constant_cpi",
        None,
    );
    assert_close(report.totals.budget_at_completion, 100_000.0, 6);
    assert_close(report.totals.planned_value, 50_000.0, 6);
    assert_close(report.totals.earned_value, 40_000.0, 6);
    assert_close(report.totals.actual_cost, 48_000.0, 6);
    assert_close(report.totals.schedule_variance, -10_000.0, 6);
    assert_close(report.totals.cost_variance, -8_000.0, 6);
    assert_close(report.totals.spi.value.unwrap_or_default(), 0.80, 4);
    assert_close(report.totals.cpi.value.unwrap_or_default(), 0.8333, 4);
    assert_close(report.totals.eac.value.unwrap_or_default(), 120_000.0, 4);
    assert_close(report.totals.etc.value.unwrap_or_default(), 72_000.0, 4);
    assert_close(report.totals.vac.value.unwrap_or_default(), -20_000.0, 4);
    assert_eq!(report.project_revision, 7);
    assert_eq!(report.reporting_date, date(2026, 1, 9));
    let at_status = period_for(&report, date(2026, 1, 9));
    assert_close(at_status.planned_cost, 50_000.0, 2);
    assert_close(at_status.earned_cost, 40_000.0, 2);
    assert_close(at_status.actual_cost, 48_000.0, 2);
}

#[test]
fn missing_baseline_and_zero_denominators_explain_themselves() {
    let mut unbaselined_project = project();
    unbaselined_project.status_date = Some(date(2026, 3, 4));
    let mut no_baseline_task = task(3, "No baseline");
    no_baseline_task.percent_complete = 50;
    no_baseline_task.physical_percent_complete = Some(50);
    no_baseline_task.cost = Some(1_000.0);
    no_baseline_task.actual_hours = Some(0.0);
    let no_baseline = calculate_earned_value(
        &unbaselined_project,
        &[no_baseline_task],
        &[],
        &[],
        0,
        "constant_cpi",
        None,
    );
    assert!(no_baseline.missing_baseline);
    assert_close(no_baseline.totals.planned_value, 0.0, 6);
    assert_eq!(no_baseline.totals.spi.value, None);
    assert_eq!(
        no_baseline.totals.spi.reason.as_deref(),
        Some("Planned value is zero")
    );
    assert!(no_baseline
        .warnings
        .iter()
        .any(|warning| warning.contains("No approved baseline")));

    let mut zero_project = project();
    zero_project.status_date = Some(date(2026, 3, 4));
    let mut zero_task = task(4, "Zero");
    zero_task.percent_complete = 50;
    zero_task.physical_percent_complete = Some(50);
    zero_task.cost = Some(0.0);
    zero_task.actual_hours = Some(0.0);
    capture_baseline(
        &mut zero_project,
        std::slice::from_ref(&zero_task),
        &[],
        &[],
    );
    let zero = calculate_earned_value(
        &zero_project,
        &[zero_task],
        &[],
        &[],
        0,
        "constant_cpi",
        None,
    );
    assert_eq!(zero.totals.spi.value, None);
    assert_eq!(zero.totals.cpi.value, None);
    assert_eq!(zero.totals.eac.value, None);
    assert_eq!(zero.totals.etc.value, None);
    assert_eq!(zero.totals.vac.value, None);
    assert_eq!(
        zero.totals.cpi.reason.as_deref(),
        Some("Actual cost is zero")
    );
    assert_eq!(
        zero.totals.etc.reason.as_deref(),
        Some("EAC is undefined")
    );
}

#[test]
fn missing_rates_are_distinct_from_a_valid_zero_rate() {
    let mut project = project();
    project.status_date = Some(date(2026, 3, 4));
    let missing_resource = resource(7, None, None);
    let missing_assignment = assignment(8, Uuid::from_u128(3), missing_resource.id, 40.0);
    let mut missing_task = task(3, "Missing rate");
    missing_task.percent_complete = 50;
    missing_task.physical_percent_complete = Some(50);
    missing_task.actual_work = vec![DailyActualWork {
        date: date(2026, 3, 2),
        hours: 8.0,
    }];
    capture_baseline(
        &mut project,
        std::slice::from_ref(&missing_task),
        std::slice::from_ref(&missing_resource),
        std::slice::from_ref(&missing_assignment),
    );
    let missing = calculate_earned_value(
        &project,
        &[missing_task],
        &[missing_resource],
        &[missing_assignment],
        0,
        "constant_cpi",
        None,
    );
    let missing_row = row_for(&missing, 3);
    assert!(missing_row.missing_rate);
    assert!(missing_row.missing_inputs.iter().any(|value| value == "rate"));
    assert!(missing.warnings.iter().any(|warning| warning.contains("missing assignment rate")));
    assert_close(missing.totals.actual_cost, 0.0, 6);

    let zero_resource = resource(9, Some(0.0), None);
    let zero_assignment = assignment(10, Uuid::from_u128(5), zero_resource.id, 8.0);
    let mut zero_task = task(5, "Zero rate");
    zero_task.percent_complete = 50;
    zero_task.physical_percent_complete = Some(50);
    zero_task.actual_work = vec![DailyActualWork {
        date: date(2026, 3, 2),
        hours: 8.0,
    }];
    let zero = calculate_earned_value(
        &project,
        &[zero_task],
        &[zero_resource],
        &[zero_assignment],
        0,
        "constant_cpi",
        None,
    );
    let zero_row = row_for(&zero, 5);
    assert!(!zero_row.missing_rate);
    assert!(zero_row.missing_inputs.iter().all(|value| value != "rate"));
    assert_eq!(zero.totals.cpi.value, None);
    assert_eq!(
        zero.totals.cpi.reason.as_deref(),
        Some("Actual cost is zero")
    );
}

#[test]
fn overtime_splits_standard_and_overtime_hours_and_accrues_fixed_cost_once() {
    let mut project = project();
    project.status_date = Some(date(2026, 3, 4));
    let resource = resource(7, Some(60.0), Some(90.0));
    let assignment = assignment(8, Uuid::from_u128(3), resource.id, 10.0);
    let mut current = task(3, "Overtime");
    current.cost = Some(1_000.0);
    current.percent_complete = 50;
    current.physical_percent_complete = Some(50);
    current.fixed_cost = Some(500.0);
    current.actual_work = vec![DailyActualWork {
        date: date(2026, 3, 2),
        hours: 10.0,
    }];
    capture_baseline(
        &mut project,
        std::slice::from_ref(&current),
        std::slice::from_ref(&resource),
        std::slice::from_ref(&assignment),
    );
    let report = calculate_earned_value(
        &project,
        &[current],
        &[resource],
        &[assignment],
        0,
        "constant_cpi",
        None,
    );
    let row = row_for(&report, 3);
    assert_close(f64::from(row.actual_work_hours), 10.0, 4);
    assert_close(f64::from(row.overtime_hours), 2.0, 4);
    assert_close(row.fixed_cost_accrual, 250.0, 6);
    assert_close(row.actual_cost, 660.0 + 250.0, 6);
    assert_close(report.totals.actual_cost, 910.0, 6);
    assert_close(report.totals.earned_value, 750.0, 6);
    let detail = match row.cost_details.first() {
        Some(value) => value.clone(),
        None => panic!("assignment detail missing"),
    };
    assert_close(detail.actual_cost, 660.0, 4);
    assert_close(f64::from(detail.overtime_work_hours), 2.0, 4);
    assert_eq!(detail.cost_source, "rate");
}

#[test]
fn uneven_shift_actuals_are_kept_by_date_and_cumulative_actual_matches_total() {
    let mut project = project();
    project.status_date = Some(date(2026, 3, 4));
    let resource = resource(7, Some(60.0), Some(90.0));
    let assignment = assignment(8, Uuid::from_u128(3), resource.id, 16.0);
    let mut current = task(3, "Uneven");
    current.percent_complete = 50;
    current.physical_percent_complete = Some(50);
    current.actual_work = vec![
        DailyActualWork { date: date(2026, 3, 2), hours: 4.0 },
        DailyActualWork { date: date(2026, 3, 3), hours: 12.0 },
    ];
    capture_baseline(
        &mut project,
        std::slice::from_ref(&current),
        std::slice::from_ref(&resource),
        std::slice::from_ref(&assignment),
    );
    let report = calculate_earned_value(
        &project,
        &[current],
        &[resource],
        &[assignment],
        0,
        "constant_cpi",
        None,
    );
    assert_close(report.totals.actual_cost, 1_080.0, 2);
    let day_one = period_for(&report, date(2026, 3, 2));
    let day_two = period_for(&report, date(2026, 3, 3));
    assert_close(day_one.actual_cost, 240.0, 2);
    assert_close(day_two.actual_cost, 1_080.0, 2);
    assert_close(day_one.actual_work_hours as f64, 4.0, 4);
    assert_close(day_two.actual_work_hours as f64, 12.0, 4);
}

#[test]
fn differing_currency_flags_missing_inputs_instead_of_mixing_amounts() {
    let mut project = project();
    project.status_date = Some(date(2026, 3, 4));
    project.settings.currency = "EUR".to_string();
    let resource = resource(7, Some(10.0), None);
    let assignment = assignment(8, Uuid::from_u128(3), resource.id, 8.0);
    let mut current = task(3, "Currency");
    current.percent_complete = 50;
    current.physical_percent_complete = Some(50);
    current.actual_work = vec![DailyActualWork {
        date: date(2026, 3, 2),
        hours: 8.0,
    }];
    capture_baseline(
        &mut project,
        std::slice::from_ref(&current),
        std::slice::from_ref(&resource),
        std::slice::from_ref(&assignment),
    );
    project.settings.currency = "USD".to_string();
    let report = calculate_earned_value(
        &project,
        &[current],
        &[resource],
        &[assignment],
        0,
        "constant_cpi",
        None,
    );
    assert!(!report.currency_compatible);
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("Baseline currency EUR differs")));
    let row = row_for(&report, 3);
    assert!(!row.currency_compatible);
    assert!(row
        .missing_inputs
        .iter()
        .any(|value| value == "currency_mismatch"));
    assert_close(row.budget_at_completion, 0.0, 6);
    assert_close(row.planned_value, 0.0, 6);
    assert_close(row.earned_value, 0.0, 6);
    assert_close(row.actual_cost, 80.0, 6);
}

#[test]
fn snapshots_are_reproducible_and_published_measures_survive_baseline_changes() {
    let mut project = project();
    project.revision = 7;
    project.status_date = Some(date(2026, 1, 9));
    let resource = resource(7, Some(1_200.0), None);
    let assignment = assignment(8, Uuid::from_u128(3), resource.id, 80.0);
    let mut current = task(3, "Published");
    current.start_date = date(2026, 1, 5);
    current.end_date = date(2026, 1, 16);
    current.duration_days = 10;
    current.estimated_hours = Some(80.0);
    current.cost = Some(100_000.0);
    capture_baseline(
        &mut project,
        std::slice::from_ref(&current),
        std::slice::from_ref(&resource),
        std::slice::from_ref(&assignment),
    );
    current.percent_complete = 40;
    current.physical_percent_complete = Some(40);
    current.actual_work = (5..=9)
        .map(|day| DailyActualWork {
            date: date(2026, 1, day),
            hours: 8.0,
        })
        .collect();
    let report = calculate_earned_value(
        &project,
        std::slice::from_ref(&current),
        std::slice::from_ref(&resource),
        std::slice::from_ref(&assignment),
        0,
        "constant_cpi",
        None,
    );
    let snapshot = build_reporting_snapshot(&project, &report, &[]);
    let snapshot = snapshot.unwrap_or_else(|error| panic!("{error}"));
    let first_json = export_reporting_snapshot_json(&snapshot).unwrap_or_default();
    let second_json = export_reporting_snapshot_json(&snapshot).unwrap_or_default();
    assert_eq!(first_json, second_json);
    assert_eq!(snapshot.project_revision, 7);
    assert_eq!(snapshot.reporting_date, date(2026, 1, 9));
    assert_eq!(snapshot.measures.len(), PERFORMANCE_MEASURES.len());

    let empty_selection = publish_performance_measures(
        &mut project,
        &report,
        &[],
        None,
        Some(Uuid::from_u128(55)),
        Utc::now(),
    );
    assert!(empty_selection.is_err());
    let published = publish_performance_measures(
        &mut project,
        &report,
        &["bac".to_string(), "cpi".to_string()],
        Some(Uuid::from_u128(99)),
        Some(Uuid::from_u128(55)),
        Utc::now(),
    );
    let published = published.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(published.len(), 2);
    assert_eq!(project.reporting_publications.len(), 2);
    let old_bac = match published.iter().find(|entry| entry.measure == "bac") {
        Some(entry) => entry.clone(),
        None => panic!("bac publication missing"),
    };
    assert_close(old_bac.value, 100_000.0, 6);
    assert_eq!(old_bac.project_revision, 7);
    assert_eq!(old_bac.reporting_date, date(2026, 1, 9));
    assert_eq!(old_bac.goal_key_result_id, Some(Uuid::from_u128(99)));
    let old_snapshot_id = old_bac.snapshot_id.clone();

    project.revision = 8;
    project.status_date = Some(date(2026, 1, 16));
    current.actual_work.push(DailyActualWork {
        date: date(2026, 1, 12),
        hours: 8.0,
    });
    capture_baseline(
        &mut project,
        std::slice::from_ref(&current),
        std::slice::from_ref(&resource),
        std::slice::from_ref(&assignment),
    );
    let later_report = calculate_earned_value(
        &project,
        std::slice::from_ref(&current),
        std::slice::from_ref(&resource),
        std::slice::from_ref(&assignment),
        0,
        "constant_cpi",
        None,
    );
    assert_close(later_report.totals.actual_cost, 57_600.0, 2);
    let later_snapshot = build_reporting_snapshot(&project, &later_report, &[]);
    let later_snapshot = later_snapshot.unwrap_or_else(|error| panic!("{error}"));
    assert_ne!(later_snapshot.snapshot_id, old_snapshot_id);
    let preserved = match project
        .reporting_publications
        .iter()
        .find(|entry| entry.measure == "bac")
    {
        Some(entry) => entry.clone(),
        None => panic!("bac publication missing"),
    };
    assert_close(preserved.value, 100_000.0, 6);
    assert_eq!(preserved.project_revision, 7);
    assert_eq!(preserved.reporting_date, date(2026, 1, 9));
    assert_eq!(preserved.snapshot_id, old_snapshot_id);
}
