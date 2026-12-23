//! #3745 — CPM fixtures for the server analysis API. The client schedule
//! (`botui/ui/suite/project/project-schedule.js`) is the reference: working
//! calendars, typed links with signed lag, late dates, real float and an
//! elapsed project span. `analysis_3745.json` is the same contract the Node
//! offline test reads, so the two halves cannot drift silently.
use super::*;

const PROJECT_ID: &str = "37450000-0000-4000-8000-000000000000";
const TASK_A: &str = "37450000-0000-4000-8000-000000000001";
const TASK_B: &str = "37450000-0000-4000-8000-000000000002";
const API_FIXTURE: &str =
    include_str!("../../../../../botui/ui/suite/tests/fixtures/project/analysis_3745.json");

fn uuid(value: &str) -> Uuid {
    Uuid::parse_str(value).expect("fixture uuid")
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("fixture date")
}

fn all_days(holidays: Vec<NaiveDate>) -> ProjectSettings {
    ProjectSettings {
        working_days: vec![
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ],
        holidays,
        ..ProjectSettings::default()
    }
}

fn weekdays(holidays: Vec<NaiveDate>) -> ProjectSettings {
    ProjectSettings {
        working_days: vec![
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
        ],
        holidays,
        ..ProjectSettings::default()
    }
}

fn dependency(pred: Uuid, kind: DependencyType, lag: i32) -> TaskDependency {
    TaskDependency {
        predecessor_id: pred,
        dependency_type: kind,
        lag_days: lag,
        lag_working_ticks: None,
    }
}

fn task(
    id: Uuid,
    name: &str,
    start: NaiveDate,
    duration: u32,
    dependencies: Vec<TaskDependency>,
) -> ProjectTask {
    ProjectTask {
        id,
        project_id: uuid(PROJECT_ID),
        parent_id: None,
        name: name.to_string(),
        description: None,
        task_type: TaskType::Task,
        start_date: start,
        end_date: add_days(start, i64::from(duration) - 1),
        duration_days: duration,
        duration_working_minutes: None,
        percent_complete: 0,
        status: TaskStatus::NotStarted,
        priority: TaskPriority::Normal,
        assigned_to: Vec::new(),
        dependencies,
        estimated_hours: None,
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
        remaining_work_hours: None,
        physical_percent_complete: None,
        percent_work_complete: None,
        actual_work: Vec::new(),
        fixed_cost: None,
        is_manual: None,
        meta: Default::default(),
    }
}

fn schedule_with(
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    start: NaiveDate,
) -> ScheduleResult {
    build_schedule(tasks, settings, start)
}

fn entry(result: &ScheduleResult, id: Uuid) -> TaskSchedule {
    result.tasks.get(&id).expect("scheduled task").clone()
}

fn span_days(result: &ScheduleResult) -> i64 {
    (result.project_end - result.project_start).num_days() + 1
}

#[test]
fn fs_chain_has_zero_float_and_elapsed_span() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let tasks = vec![
        task(a, "A", date(2026, 1, 1), 3, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 1));

    assert_eq!(entry(&result, a).early_start, date(2026, 1, 1));
    assert_eq!(entry(&result, a).early_finish, date(2026, 1, 3));
    assert_eq!(entry(&result, b).early_start, date(2026, 1, 4));
    assert_eq!(entry(&result, b).early_finish, date(2026, 1, 5));
    assert_eq!(entry(&result, a).total_float_days, 0);
    assert_eq!(entry(&result, b).total_float_days, 0);
    assert!(entry(&result, a).is_critical);
    assert!(entry(&result, b).is_critical);
    assert_eq!(span_days(&result), 5);
    assert_eq!(result.critical_path(), vec![a, b]);
}

#[test]
fn positive_and_negative_lag_move_the_successor() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let early = vec![
        task(a, "A", date(2026, 1, 1), 3, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 2)],
        ),
    ];
    let plus = schedule_with(&early, &all_days(Vec::new()), date(2026, 1, 1));
    assert_eq!(entry(&plus, b).early_start, date(2026, 1, 6));
    assert_eq!(entry(&plus, b).early_finish, date(2026, 1, 7));
    assert_eq!(span_days(&plus), 7);

    let pulled = vec![
        task(a, "A", date(2026, 1, 1), 3, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, -1)],
        ),
    ];
    let minus = schedule_with(&pulled, &all_days(Vec::new()), date(2026, 1, 1));
    assert_eq!(entry(&minus, b).early_start, date(2026, 1, 3));
    assert_eq!(entry(&minus, b).early_finish, date(2026, 1, 4));
    assert_eq!(span_days(&minus), 4);
}

#[test]
fn every_link_type_anchors_the_documented_endpoint() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);

    let ss = schedule_with(
        &[
            task(a, "A", date(2026, 1, 1), 3, Vec::new()),
            task(
                b,
                "B",
                date(2026, 1, 1),
                2,
                vec![dependency(a, DependencyType::StartToStart, 2)],
            ),
        ],
        &all_days(Vec::new()),
        date(2026, 1, 1),
    );
    assert_eq!(entry(&ss, b).early_start, date(2026, 1, 3));
    assert_eq!(entry(&ss, b).early_finish, date(2026, 1, 4));

    let ff = schedule_with(
        &[
            task(a, "A", date(2026, 1, 1), 3, Vec::new()),
            task(
                b,
                "B",
                date(2026, 1, 1),
                2,
                vec![dependency(a, DependencyType::FinishToFinish, 0)],
            ),
        ],
        &all_days(Vec::new()),
        date(2026, 1, 1),
    );
    assert_eq!(entry(&ff, b).early_finish, date(2026, 1, 3));
    assert_eq!(entry(&ff, b).early_start, date(2026, 1, 2));

    let sf = schedule_with(
        &[
            task(a, "A", date(2026, 1, 2), 3, Vec::new()),
            task(
                b,
                "B",
                date(2026, 1, 1),
                2,
                vec![dependency(a, DependencyType::StartToFinish, 0)],
            ),
        ],
        &all_days(Vec::new()),
        date(2026, 1, 1),
    );
    assert_eq!(entry(&sf, b).early_finish, date(2026, 1, 1));
    assert_eq!(entry(&sf, b).early_start, date(2025, 12, 31));
}

#[test]
fn working_calendar_skips_weekends() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let tasks = vec![
        task(a, "A", date(2026, 1, 2), 2, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 2),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let result = schedule_with(&tasks, &weekdays(Vec::new()), date(2026, 1, 2));
    assert_eq!(entry(&result, a).early_start, date(2026, 1, 2));
    assert_eq!(entry(&result, a).early_finish, date(2026, 1, 5));
    assert_eq!(entry(&result, b).early_start, date(2026, 1, 6));
    assert_eq!(entry(&result, b).early_finish, date(2026, 1, 7));
}

#[test]
fn declared_holiday_is_not_a_working_day() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let tasks = vec![
        task(a, "A", date(2026, 1, 2), 2, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 2),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let result = schedule_with(
        &tasks,
        &weekdays(vec![date(2026, 1, 5)]),
        date(2026, 1, 2),
    );
    assert_eq!(entry(&result, a).early_finish, date(2026, 1, 6));
    assert_eq!(entry(&result, b).early_start, date(2026, 1, 7));
    assert_eq!(entry(&result, b).early_finish, date(2026, 1, 8));
}

#[test]
fn parallel_critical_paths_both_have_zero_float() {
    let a = uuid("37450000-0000-4000-8000-000000000001");
    let b = uuid("37450000-0000-4000-8000-000000000002");
    let c = uuid("37450000-0000-4000-8000-000000000003");
    let d = uuid("37450000-0000-4000-8000-000000000004");
    let tasks = vec![
        task(a, "A", date(2026, 1, 1), 2, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
        task(
            c,
            "C",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
        task(
            d,
            "D",
            date(2026, 1, 1),
            1,
            vec![
                dependency(b, DependencyType::FinishToStart, 0),
                dependency(c, DependencyType::FinishToStart, 0),
            ],
        ),
    ];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 1));
    for id in [a, b, c, d] {
        let item = entry(&result, id);
        assert!(item.is_critical);
        assert_eq!(item.total_float_days, 0);
        assert_eq!(item.free_float_days, 0);
    }
    assert_eq!(span_days(&result), 5);
}

#[test]
fn side_task_reports_its_real_slack() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let side = uuid("37450000-0000-4000-8000-000000000003");
    let tasks = vec![
        task(a, "A", date(2026, 1, 1), 2, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
        task(
            side,
            "Side",
            date(2026, 1, 1),
            1,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 1));
    let item = entry(&result, side);
    assert_eq!(item.total_float_days, 1);
    assert_eq!(item.free_float_days, 1);
    assert!(!item.is_critical);
}

#[test]
fn late_dates_come_from_the_backward_pass_not_project_end() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let tasks = vec![
        task(a, "A", date(2026, 1, 1), 3, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 1));
    let first = entry(&result, a);
    assert_eq!(first.late_finish, date(2026, 1, 3));
    assert_eq!(first.late_start, date(2026, 1, 1));
    assert_ne!(first.late_finish, result.project_end);
    assert_eq!(entry(&result, b).late_start, date(2026, 1, 4));
    assert_eq!(entry(&result, b).late_finish, date(2026, 1, 5));
}

#[test]
fn cycle_does_not_hang_and_is_not_critical() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let tasks = vec![
        task(
            a,
            "A",
            date(2026, 1, 1),
            2,
            vec![dependency(b, DependencyType::FinishToStart, 0)],
        ),
        task(
            b,
            "B",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 1));
    assert_eq!(result.tasks.len(), 2);
    assert!(result.critical_path().is_empty());
    assert!(!entry(&result, a).is_critical);
    assert!(!entry(&result, b).is_critical);
}

#[test]
fn milestone_follows_its_link_and_occupies_one_day() {
    let a = uuid(TASK_A);
    let milestone = uuid(TASK_B);
    let mut marker = task(
        milestone,
        "M",
        date(2026, 1, 1),
        1,
        vec![dependency(a, DependencyType::FinishToStart, 0)],
    );
    marker.is_milestone = true;
    marker.task_type = TaskType::Milestone;
    let tasks = vec![task(a, "A", date(2026, 1, 1), 3, Vec::new()), marker];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 1));
    let item = entry(&result, milestone);
    assert_eq!(item.early_start, date(2026, 1, 4));
    assert_eq!(item.early_finish, date(2026, 1, 4));
    assert!(item.is_critical);
}
#[test]
fn predecessors_pull_forward_auto_successors_and_snet_stays() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let c = uuid("37450000-0000-4000-8000-000000000003");
    let mut fixed_start = task(
        c,
        "Contract start",
        date(2026, 1, 8),
        1,
        vec![dependency(a, DependencyType::FinishToStart, 0)],
    );
    fixed_start.meta.task_mode = Some(TaskMode::Auto);
    fixed_start.meta.constraint_type = Some(TaskConstraintType::StartNoEarlierThan);
    fixed_start.meta.constraint_date = Some(date(2026, 1, 12));
    let tasks = vec![
        // Stored start is Jan 7, but an auto ASAP task starts with the project
        // start (Jan 5), pulling a dependency and its successor forward.
        task(a, "A", date(2026, 1, 7), 2, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 10),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
        fixed_start,
    ];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 5));
    assert_eq!(entry(&result, a).early_start, date(2026, 1, 5));
    assert_eq!(entry(&result, a).early_finish, date(2026, 1, 6));
    assert_eq!(entry(&result, b).early_start, date(2026, 1, 7));
    assert_eq!(entry(&result, b).early_finish, date(2026, 1, 8));
    assert_eq!(entry(&result, c).early_start, date(2026, 1, 12));
}

#[test]
fn manual_and_completed_dates_are_preserved() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let c = uuid("37450000-0000-4000-8000-000000000003");
    let mut manual = task(
        b,
        "Manual",
        date(2026, 1, 10),
        2,
        vec![dependency(a, DependencyType::FinishToStart, 0)],
    );
    manual.meta.task_mode = Some(TaskMode::Manual);
    manual.is_manual = Some(true);
    let mut completed = task(
        c,
        "Done",
        date(2026, 1, 5),
        2,
        Vec::new(),
    );
    completed.percent_complete = 100;
    completed.status = TaskStatus::Completed;
    completed.actual_start = Some(date(2026, 1, 3));
    completed.actual_finish = Some(date(2026, 1, 4));
    let tasks = vec![
        task(a, "A", date(2026, 1, 5), 2, Vec::new()),
        manual,
        completed,
    ];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 5));
    assert_eq!(entry(&result, b).early_start, date(2026, 1, 10));
    assert_eq!(entry(&result, b).early_finish, date(2026, 1, 11));
    assert_eq!(entry(&result, c).early_start, date(2026, 1, 3));
    assert_eq!(entry(&result, c).early_finish, date(2026, 1, 4));
    assert!(result.conflicts.iter().any(|row| row.task_id == b && row.code == "MANUAL_WITH_LINK"));
}

#[test]
fn negative_float_deadline_and_must_constraint_conflicts_are_reported() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let mut late = task(a, "Late", date(2026, 1, 5), 2, Vec::new());
    late.meta.deadline = Some(date(2026, 1, 5));
    let mut must = task(
        b,
        "Must start",
        date(2026, 1, 5),
        1,
        vec![dependency(a, DependencyType::FinishToStart, 0)],
    );
    must.meta.constraint_type = Some(TaskConstraintType::MustStartOn);
    must.meta.constraint_date = Some(date(2026, 1, 5));
    let result = schedule_with(
        &[late, must],
        &all_days(Vec::new()),
        date(2026, 1, 5),
    );
    let late_row = entry(&result, a);
    assert_eq!(late_row.total_float_days, -1);
    assert!(late_row.is_critical);
    assert!(result.conflicts.iter().any(|row| row.task_id == a && row.code == "DEADLINE_MISSED"));
    assert!(result.conflicts.iter().any(|row| row.task_id == a && row.code == "NEGATIVE_FLOAT"));
    assert_eq!(entry(&result, b).early_start, date(2026, 1, 5));
    assert!(result.conflicts.iter().any(|row| row.task_id == b && row.code == "CONSTRAINT_CONFLICT"));
}

#[test]
fn backward_direction_schedules_from_the_project_finish() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let settings = ProjectSettings {
        schedule_direction: ScheduleDirection::Backward,
        ..all_days(Vec::new())
    };
    let tasks = vec![
        task(a, "A", date(2026, 1, 5), 2, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 5),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let result = build_schedule_with_finish(
        &tasks,
        &settings,
        date(2026, 1, 5),
        Some(date(2026, 1, 9)),
    );
    assert_eq!(entry(&result, b).early_start, date(2026, 1, 8));
    assert_eq!(entry(&result, b).early_finish, date(2026, 1, 9));
    assert_eq!(entry(&result, a).early_start, date(2026, 1, 6));
    assert_eq!(entry(&result, a).early_finish, date(2026, 1, 7));
}

#[test]
fn blockers_distinguish_upcoming_satisfied_and_blocking_links() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let c = uuid("37450000-0000-4000-8000-000000000003");
    let d = uuid("37450000-0000-4000-8000-000000000004");
    let mut started_pred = task(a, "Pred started", date(2026, 1, 5), 3, Vec::new());
    started_pred.percent_complete = 40;
    started_pred.status = TaskStatus::InProgress;
    let started_succ = task(
        b,
        "SS successor",
        date(2026, 1, 5),
        2,
        vec![dependency(a, DependencyType::StartToStart, 0)],
    );
    let open_pred = task(c, "Open pred", date(2026, 1, 5), 2, Vec::new());
    let mut blocked = task(
        d,
        "Blocked",
        date(2026, 1, 5),
        1,
        vec![dependency(c, DependencyType::FinishToStart, 0)],
    );
    blocked.percent_complete = 20;
    blocked.status = TaskStatus::InProgress;
    let result = schedule_with(
        &[started_pred, started_succ, open_pred, blocked],
        &all_days(Vec::new()),
        date(2026, 1, 5),
    );
    let ss = result
        .blockers
        .iter()
        .find(|row| row.task_id == b && row.predecessor_id == a)
        .expect("SS link row");
    assert_eq!(ss.state, "satisfied");
    assert_eq!(ss.reason, "predecessor-started");
    let fs = result
        .blockers
        .iter()
        .find(|row| row.task_id == d && row.predecessor_id == c)
        .expect("FS link row");
    assert_eq!(fs.state, "blocking");
    assert_eq!(fs.reason, "predecessor-not-finished");
}

#[test]
fn cycle_conflict_has_a_trace_to_the_conflicting_tasks() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let tasks = vec![
        task(
            a,
            "Alpha",
            date(2026, 1, 5),
            1,
            vec![dependency(b, DependencyType::FinishToStart, 0)],
        ),
        task(
            b,
            "Beta",
            date(2026, 1, 5),
            1,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let result = schedule_with(&tasks, &all_days(Vec::new()), date(2026, 1, 5));
    let conflict = result
        .conflicts
        .iter()
        .find(|row| row.code == "DEPENDENCY_CYCLE")
        .expect("cycle conflict");
    assert!(conflict.message.contains("Alpha") && conflict.message.contains("Beta"));
}

#[test]
fn microsoft_project_truth_set_dates_float_and_critical_path() {
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let c = uuid("37450000-0000-4000-8000-000000000003");
    let start = date(2026, 1, 5);

    // Shorten the predecessor: the auto successor advances with it.
    let shortened = vec![
        task(a, "Engineering change", date(2026, 1, 7), 1, Vec::new()),
        task(
            b,
            "Auto successor",
            date(2026, 1, 10),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 0)],
        ),
    ];
    let after_shorten = schedule_with(&shortened, &all_days(Vec::new()), start);
    assert_eq!(entry(&after_shorten, a).early_start, start);
    assert_eq!(entry(&after_shorten, b).early_start, date(2026, 1, 6));
    assert_eq!(entry(&after_shorten, b).early_finish, date(2026, 1, 7));
    assert!(entry(&after_shorten, a).is_critical);

    // Add an earlier deadline: negative float and criticality appear without
    // silently moving the task past the deadline.
    let mut deadline_task = shortened[1].clone();
    deadline_task.meta.deadline = Some(date(2026, 1, 6));
    let after_deadline = schedule_with(
        &[shortened[0].clone(), deadline_task],
        &all_days(Vec::new()),
        start,
    );
    assert_eq!(entry(&after_deadline, b).early_finish, date(2026, 1, 7));
    assert_eq!(entry(&after_deadline, b).total_float_days, -1);
    assert!(entry(&after_deadline, b).is_critical);
    assert!(after_deadline
        .conflicts
        .iter()
        .any(|row| row.task_id == b && row.code == "DEADLINE_MISSED"));

    // Impose an immovable must-start task, then release the constraint.
    let mut immovable = task(c, "Immovable", date(2026, 1, 5), 1, Vec::new());
    immovable.meta.constraint_type = Some(TaskConstraintType::MustStartOn);
    immovable.meta.constraint_date = Some(date(2026, 1, 8));
    let imposed = schedule_with(&[immovable.clone()], &all_days(Vec::new()), start);
    assert_eq!(entry(&imposed, c).early_start, date(2026, 1, 8));
    immovable.meta.constraint_type = Some(TaskConstraintType::AsSoonAsPossible);
    immovable.meta.constraint_date = None;
    let released = schedule_with(&[immovable], &all_days(Vec::new()), start);
    assert_eq!(entry(&released, c).early_start, start);

    // A late finish-to-finish link pulls the successor to the predecessor's
    // late finish even when its stored date is earlier.
    let late_finish_pred = {
        let mut pred = task(a, "Late predecessor", date(2026, 1, 10), 2, Vec::new());
        pred.meta.constraint_type = Some(TaskConstraintType::StartNoEarlierThan);
        pred.meta.constraint_date = Some(date(2026, 1, 10));
        pred
    };
    let late_ff_succ = task(
        b,
        "Late FF successor",
        date(2026, 1, 5),
        2,
        vec![dependency(a, DependencyType::FinishToFinish, 0)],
    );
    let late_ff = schedule_with(
        &[late_finish_pred, late_ff_succ],
        &all_days(Vec::new()),
        start,
    );
    assert_eq!(entry(&late_ff, a).early_finish, date(2026, 1, 11));
    assert_eq!(entry(&late_ff, b).early_start, date(2026, 1, 10));
    assert_eq!(entry(&late_ff, b).early_finish, date(2026, 1, 11));
}

#[test]
fn api_fixture_matches_the_schedule_output() {
    let expected: CriticalPathAnalysis =
        serde_json::from_str(API_FIXTURE).expect("analysis fixture json");
    let a = uuid(TASK_A);
    let b = uuid(TASK_B);
    let tasks = vec![
        task(a, "A", date(2026, 1, 1), 3, Vec::new()),
        task(
            b,
            "B",
            date(2026, 1, 1),
            2,
            vec![dependency(a, DependencyType::FinishToStart, 2)],
        ),
    ];
    let calculated_at = DateTime::parse_from_rfc3339("2026-01-10T00:00:00Z")
        .expect("fixture timestamp")
        .with_timezone(&Utc);
    let actual = build_critical_path_analysis(
        uuid(PROJECT_ID),
        &tasks,
        &all_days(Vec::new()),
        date(2026, 1, 1),
        calculated_at,
    );
    let actual_value = serde_json::to_value(actual).expect("analysis json output");
    let expected_value = serde_json::to_value(expected).expect("fixture json output");
    assert_eq!(actual_value, expected_value);
}
