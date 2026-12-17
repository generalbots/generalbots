//! #4268 — zero-duration milestones stay on the predecessor's finish instant
//! and never add a working day to the critical path. Marked milestones with an
//! explicit positive duration keep that duration.
use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("fixture date")
}

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(n)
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
    is_milestone: bool,
    dependencies: Vec<TaskDependency>,
) -> ProjectTask {
    let finish = if duration > 0 {
        add_days(start, i64::from(duration) - 1)
    } else {
        start
    };
    ProjectTask {
        id,
        project_id: uuid(9),
        parent_id: None,
        name: name.to_string(),
        description: None,
        task_type: if is_milestone {
            TaskType::Milestone
        } else {
            TaskType::Task
        },
        start_date: start,
        end_date: finish,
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
        is_milestone,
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

fn entry(result: &ScheduleResult, id: Uuid) -> TaskSchedule {
    result.tasks.get(&id).expect("scheduled task").clone()
}

#[test]
fn zero_duration_milestone_adds_no_working_day_to_the_critical_path() {
    let a = uuid(1);
    let m = uuid(2);
    let b = uuid(3);
    let friday = date(2026, 9, 4);
    let monday = date(2026, 9, 7);

    let direct = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                b,
                "B",
                friday,
                1,
                false,
                vec![dependency(a, DependencyType::FinishToStart, 0)],
            ),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    assert_eq!(entry(&direct, a).early_finish, friday);
    assert_eq!(entry(&direct, b).early_start, monday);
    assert_eq!(entry(&direct, b).early_finish, monday);

    let gated = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                m,
                "Approval",
                friday,
                0,
                true,
                vec![dependency(a, DependencyType::FinishToStart, 0)],
            ),
            task(
                b,
                "B",
                friday,
                1,
                false,
                vec![dependency(m, DependencyType::FinishToStart, 0)],
            ),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    let marker = entry(&gated, m);
    assert_eq!(marker.early_start, friday, "the gate belongs at Friday's finish");
    assert_eq!(marker.early_finish, friday);
    assert_eq!(marker.duration, 0);
    assert_eq!(entry(&gated, b).early_start, monday);
    assert_eq!(entry(&gated, b).early_finish, monday);
    assert_eq!(entry(&gated, b).total_float_days, 0);
    assert!(marker.is_critical);
    assert_eq!(gated.critical_path(), vec![a, m, b]);
}

#[test]
fn consecutive_zero_gates_and_a_monday_holiday_add_no_work() {
    let a = uuid(1);
    let m1 = uuid(2);
    let m2 = uuid(3);
    let b = uuid(4);
    let friday = date(2026, 9, 4);
    let tuesday = date(2026, 9, 8);
    let result = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                m1,
                "Gate 1",
                friday,
                0,
                true,
                vec![dependency(a, DependencyType::FinishToStart, 0)],
            ),
            task(
                m2,
                "Gate 2",
                friday,
                0,
                true,
                vec![dependency(m1, DependencyType::FinishToStart, 0)],
            ),
            task(
                b,
                "B",
                friday,
                1,
                false,
                vec![dependency(m2, DependencyType::FinishToStart, 0)],
            ),
        ],
        &weekdays(vec![date(2026, 9, 7)]),
        friday,
    );
    assert_eq!(entry(&result, m1).early_start, friday);
    assert_eq!(entry(&result, m2).early_start, friday);
    assert_eq!(entry(&result, m2).early_finish, friday);
    assert_eq!(entry(&result, b).early_start, tuesday);
    assert_eq!(entry(&result, b).early_finish, tuesday);
}

#[test]
fn explicit_positive_duration_on_a_marked_milestone_is_preserved() {
    let a = uuid(1);
    let m = uuid(2);
    let b = uuid(3);
    let friday = date(2026, 9, 4);
    let result = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                m,
                "Long gate",
                friday,
                2,
                true,
                vec![dependency(a, DependencyType::FinishToStart, 0)],
            ),
            task(
                b,
                "B",
                friday,
                1,
                false,
                vec![dependency(m, DependencyType::FinishToStart, 0)],
            ),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    assert_eq!(entry(&result, m).duration, 2);
    assert_eq!(entry(&result, m).early_start, date(2026, 9, 7));
    assert_eq!(entry(&result, m).early_finish, date(2026, 9, 8));
    assert_eq!(entry(&result, b).early_start, date(2026, 9, 9));
}

#[test]
fn zero_milestone_link_types_and_signed_lag_share_working_time() {
    let a = uuid(1);
    let m = uuid(2);
    let friday = date(2026, 9, 4);
    let fs = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                m,
                "Gate",
                friday,
                0,
                true,
                vec![dependency(a, DependencyType::FinishToStart, 1)],
            ),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    assert_eq!(entry(&fs, m).early_start, date(2026, 9, 7));

    let fs_negative = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                m,
                "Gate",
                friday,
                0,
                true,
                vec![dependency(a, DependencyType::FinishToStart, -1)],
            ),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    assert_eq!(entry(&fs_negative, m).early_start, date(2026, 9, 3));

    let ss = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                m,
                "Gate",
                friday,
                0,
                true,
                vec![dependency(a, DependencyType::StartToStart, 1)],
            ),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    assert_eq!(entry(&ss, m).early_start, date(2026, 9, 7));

    let ff = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                m,
                "Gate",
                friday,
                0,
                true,
                vec![dependency(a, DependencyType::FinishToFinish, 0)],
            ),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    assert_eq!(entry(&ff, m).early_start, friday);
    assert_eq!(entry(&ff, m).early_finish, friday);

    let sf = build_schedule(
        &[
            task(a, "A", date(2026, 9, 7), 1, false, Vec::new()),
            task(
                m,
                "Gate",
                friday,
                0,
                true,
                vec![dependency(a, DependencyType::StartToFinish, 0)],
            ),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    assert_eq!(entry(&sf, m).early_finish, date(2026, 9, 7));
    assert_eq!(entry(&sf, m).early_start, date(2026, 9, 7));
}

#[test]
fn zero_milestone_backward_pass_keeps_late_dates_and_float_aligned() {
    let a = uuid(1);
    let m = uuid(2);
    let b = uuid(3);
    let side = uuid(4);
    let friday = date(2026, 9, 4);
    let result = build_schedule(
        &[
            task(a, "A", friday, 1, false, Vec::new()),
            task(
                m,
                "Gate",
                friday,
                0,
                true,
                vec![dependency(a, DependencyType::FinishToStart, 0)],
            ),
            task(
                b,
                "B",
                friday,
                1,
                false,
                vec![dependency(m, DependencyType::FinishToStart, 0)],
            ),
            task(side, "Side", friday, 1, false, Vec::new()),
        ],
        &weekdays(Vec::new()),
        friday,
    );
    let gate = entry(&result, m);
    assert_eq!(gate.late_start, friday);
    assert_eq!(gate.late_finish, friday);
    assert_eq!(gate.total_float_days, 0);
    assert_eq!(gate.free_float_days, 0);
    assert!(gate.is_critical);
    assert_eq!(entry(&result, a).late_finish, friday);
    assert_eq!(entry(&result, a).late_start, friday);
    assert_eq!(entry(&result, b).late_start, date(2026, 9, 7));
    assert_eq!(entry(&result, b).late_finish, date(2026, 9, 7));
    let side_row = entry(&result, side);
    assert!(!side_row.is_critical);
    assert_eq!(side_row.early_start, friday);
    assert_eq!(side_row.late_start, date(2026, 9, 7));
    assert_eq!(side_row.total_float_days, 1);
    assert_eq!(side_row.free_float_days, 1);
}

#[test]
fn mid_shift_gate_keeps_exact_finish_instant_and_next_working_day_successor() {
    let a = uuid(1);
    let m = uuid(2);
    let b = uuid(3);
    let friday = date(2026, 9, 4);
    let monday_holiday = date(2026, 9, 7);
    let tuesday = date(2026, 9, 8);
    let mut settings = weekdays(vec![monday_holiday]);
    settings.hours_per_day = 8.0;
    let start_a = friday.and_hms_opt(9, 0, 0).expect("fixture time");
    let finish_a = crate::work_time::add_working_minutes(&settings, start_a, 240, false);
    assert_eq!(
        finish_a,
        friday.and_hms_opt(14, 0, 0).expect("fixture time"),
        "four hours from 09:00 spans lunch and ends at 14:00"
    );
    let start_b = crate::work_time::working_day_start(&settings, tuesday)
        .expect("Tuesday is a working day");
    assert_eq!(start_b, tuesday.and_hms_opt(8, 0, 0).expect("fixture time"));
    let finish_b = crate::work_time::add_working_minutes(&settings, start_b, 240, false);
    assert_eq!(finish_b, tuesday.and_hms_opt(12, 0, 0).expect("fixture time"));

    let mut first = task(a, "A", friday, 1, false, Vec::new());
    first.duration_working_minutes = Some(240);
    first.meta.start_datetime = Some(start_a);
    first.meta.end_datetime = Some(finish_a);
    let mut gate = task(
        m,
        "Approval Gate",
        friday,
        0,
        true,
        vec![dependency(a, DependencyType::FinishToStart, 0)],
    );
    gate.duration_working_minutes = Some(0);
    gate.meta.start_datetime = Some(finish_a);
    gate.meta.end_datetime = Some(finish_a);
    let mut successor = task(
        b,
        "B",
        tuesday,
        1,
        false,
        vec![dependency(m, DependencyType::FinishToStart, 0)],
    );
    successor.duration_working_minutes = Some(240);
    successor.meta.start_datetime = Some(start_b);
    successor.meta.end_datetime = Some(finish_b);

    let result = build_schedule(&[first, gate, successor], &settings, friday);
    let marker = entry(&result, m);
    assert_eq!(marker.early_start, friday);
    assert_eq!(marker.early_finish, friday);
    assert_eq!(marker.duration, 0);
    assert_eq!(marker.total_float_days, 0);
    assert_eq!(marker.free_float_days, 0);
    assert!(marker.is_critical);
    assert_eq!(entry(&result, a).early_finish, friday);
    assert_eq!(entry(&result, b).early_start, tuesday);
    assert_eq!(entry(&result, b).early_finish, tuesday);
    assert_eq!(result.critical_path(), vec![a, m, b]);
    assert_eq!(
        (marker.early_finish, entry(&result, b).early_finish),
        (finish_a.date(), finish_b.date()),
        "gate stays at Friday 14:00 and B finishes Tuesday 12:00"
    );
}
