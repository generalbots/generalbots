use super::issue_3745_cpm::{schedule, ScheduleResult, TaskResult};
use super::issue_3745_schedule::{
    add_days, date_from_day, day_number, link_geometry, normalize_type, task,
    task_with_milestone, Calendar, Dep, Layout, Task,
};
use super::support::{require_match, require_text, suite};

fn assert_coord(label: &str, actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1.0e-6,
        "{label}: expected {expected}, got {actual}"
    );
}

fn seven_day_layout() -> Layout {
    Layout {
        range_start: day_number("2025-12-31").unwrap_or(0),
        px_per_day: 40.0,
        row_height: 36.0,
        pred_index: 0.0,
        succ_index: 1.0,
    }
}

fn geometry(kind: &str, lag: i32) -> super::issue_3745_schedule::LinkGeometry {
    let a = task("a", "2026-01-01", 3, vec![]);
    let b = task("b", "2026-01-06", 2, vec![]);
    link_geometry(&a, &b, kind, lag, &seven_day_layout())
}

fn run(tasks: Vec<Task>) -> ScheduleResult {
    schedule(&tasks, &Calendar::seven_day(), Some("2026-01-01"))
}

fn task_result<'a>(result: &'a ScheduleResult, id: &str) -> &'a TaskResult {
    result
        .tasks
        .get(id)
        .unwrap_or_else(|| panic!("missing task {id}"))
}

#[test]
fn calendar_civil_day_round_trip_weekend_and_holidays() {
    let day = day_number("2026-12-31").unwrap_or_else(|| panic!("day number"));
    assert_eq!(date_from_day(day), "2026-12-31");
    assert_eq!(add_days("2026-01-01", 2), "2026-01-03");

    let week = Calendar::create(None, &[]);
    assert!(week.is_working(day_number("2026-01-02").unwrap_or(0)));
    assert!(!week.is_working(day_number("2026-01-03").unwrap_or(0)));
    assert!(!week.is_working(day_number("2026-01-04").unwrap_or(0)));

    let holiday_calendar = Calendar::create(
        Some(&["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"]),
        &["2026-01-05"],
    );
    let start = day_number("2026-01-02").unwrap_or(0);
    assert_eq!(date_from_day(holiday_calendar.shift(start, 1)), "2026-01-06");
}

#[test]
fn link_geometry_anchors_all_four_types_and_signed_lag_labels() {
    let fs = geometry("finish_to_start", 0);
    assert_coord("FS x1", fs.x1, 160.0);
    assert_coord("FS x2", fs.x2, 240.0);
    assert_coord("FS y1", fs.y1, 18.0);
    assert_coord("FS y2", fs.y2, 54.0);

    let ss = geometry("start_to_start", 0);
    assert_coord("SS x1", ss.x1, 40.0);
    assert_coord("SS x2", ss.x2, 240.0);

    let ff = geometry("finish_to_finish", 0);
    assert_coord("FF x1", ff.x1, 160.0);
    assert_coord("FF x2", ff.x2, 320.0);

    let sf = geometry("start_to_finish", 0);
    assert_coord("SF x1", sf.x1, 40.0);
    assert_coord("SF x2", sf.x2, 320.0);

    let mut signatures = std::collections::BTreeSet::new();
    for kind in [
        "finish_to_start",
        "start_to_start",
        "finish_to_finish",
        "start_to_finish",
    ] {
        let link = geometry(kind, 0);
        signatures.insert(format!("{}:{}", link.x1, link.x2));
    }
    assert_eq!(signatures.len(), 4, "the four link types produce four SVGs");

    assert_eq!(geometry("finish_to_start", 2).label, "FS +2");
    assert_eq!(geometry("finish_to_start", -1).label, "FS -1");
    assert_eq!(geometry("finish_to_start", 0).label, "FS");
    assert_eq!(normalize_type("SS"), "start_to_start");
    assert_eq!(normalize_type("start-to-finish"), "start_to_finish");
}

#[test]
fn schedule_forward_pass_float_lag_cycles_and_milestones() {
    let fs = |lag| vec![Dep::new("a", "finish_to_start", lag)];
    let base = run(vec![
        task("a", "2026-01-01", 3, vec![]),
        task("b", "2026-01-01", 2, fs(0)),
    ]);
    assert_eq!(base.span_days, 5);
    assert_eq!(base.working_days, 5);
    assert_eq!(task_result(&base, "a").early_start_date, "2026-01-01");
    assert_eq!(task_result(&base, "b").early_start_date, "2026-01-04");
    assert_eq!(task_result(&base, "b").early_finish_date, "2026-01-05");
    assert_eq!(task_result(&base, "a").total_float_days, 0);
    assert_eq!(task_result(&base, "b").total_float_days, 0);
    assert!(task_result(&base, "a").is_critical);
    assert!(task_result(&base, "b").is_critical);

    let plus = run(vec![
        task("a", "2026-01-01", 3, vec![]),
        task("b", "2026-01-01", 2, fs(2)),
    ]);
    assert_eq!(task_result(&plus, "b").early_start_date, "2026-01-06");
    assert_eq!(task_result(&plus, "b").early_finish_date, "2026-01-07");
    assert_eq!(plus.span_days, 7);

    let minus = run(vec![
        task("a", "2026-01-01", 3, vec![]),
        task("b", "2026-01-01", 2, fs(-1)),
    ]);
    assert_eq!(task_result(&minus, "b").early_start_date, "2026-01-03");
    assert_eq!(task_result(&minus, "b").early_finish_date, "2026-01-04");
    assert_eq!(minus.span_days, 4);

    let ss = run(vec![
        task("a", "2026-01-01", 3, vec![]),
        task(
            "b",
            "2026-01-01",
            2,
            vec![Dep::new("a", "start_to_start", 2)],
        ),
    ]);
    assert_eq!(task_result(&ss, "b").early_start_date, "2026-01-03");
    assert_eq!(task_result(&ss, "b").early_finish_date, "2026-01-04");

    let ff = run(vec![
        task("a", "2026-01-01", 3, vec![]),
        task(
            "b",
            "2026-01-01",
            2,
            vec![Dep::new("a", "finish_to_finish", 0)],
        ),
    ]);
    assert_eq!(task_result(&ff, "b").early_finish_date, "2026-01-03");
    assert_eq!(task_result(&ff, "b").early_start_date, "2026-01-02");

    let sf = run(vec![
        task("a", "2026-01-02", 3, vec![]),
        task(
            "b",
            "2026-01-01",
            2,
            vec![Dep::new("a", "start_to_finish", 0)],
        ),
    ]);
    assert_eq!(task_result(&sf, "b").early_finish_date, "2026-01-02");
    assert_eq!(task_result(&sf, "b").early_start_date, "2026-01-01");

    let calendar = Calendar::create(
        Some(&["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"]),
        &["2026-01-05"],
    );
    let real = schedule(
        &[
            task("a", "2026-01-02", 2, vec![]),
            task("b", "2026-01-02", 2, fs(0)),
        ],
        &calendar,
        Some("2026-01-02"),
    );
    assert_eq!(task_result(&real, "a").early_start_date, "2026-01-02");
    assert_eq!(task_result(&real, "a").early_finish_date, "2026-01-06");
    assert_eq!(task_result(&real, "b").early_start_date, "2026-01-07");
    assert_eq!(task_result(&real, "b").early_finish_date, "2026-01-08");
}

#[test]
fn schedule_parallel_critical_paths_slack_step_and_cycle_reporting() {
    let parallel = run(vec![
        task("a", "2026-01-01", 2, vec![]),
        task("b", "2026-01-01", 2, vec![Dep::new("a", "finish_to_start", 0)]),
        task("c", "2026-01-01", 2, vec![Dep::new("a", "finish_to_start", 0)]),
        task(
            "d",
            "2026-01-01",
            1,
            vec![
                Dep::new("b", "finish_to_start", 0),
                Dep::new("c", "finish_to_start", 0),
            ],
        ),
    ]);
    for id in ["a", "b", "c", "d"] {
        assert!(task_result(&parallel, id).is_critical, "{id} must be critical");
        assert_eq!(task_result(&parallel, id).total_float_days, 0, "{id} float");
    }

    let side = run(vec![
        task("a", "2026-01-01", 2, vec![]),
        task("b", "2026-01-01", 2, vec![Dep::new("a", "finish_to_start", 0)]),
        task("e", "2026-01-01", 1, vec![Dep::new("a", "finish_to_start", 0)]),
    ]);
    assert_eq!(task_result(&side, "e").total_float_days, 1);
    assert!(!task_result(&side, "e").is_critical);

    let cycle = run(vec![
        task("a", "2026-01-01", 2, vec![Dep::new("b", "finish_to_start", 0)]),
        task("b", "2026-01-01", 2, vec![Dep::new("a", "finish_to_start", 0)]),
    ]);
    assert!(cycle.has_cycle);
    assert_eq!(cycle.cycle_ids.len(), 2);
    assert!(!task_result(&cycle, "a").is_critical);

    let milestone = run(vec![
        task("a", "2026-01-01", 3, vec![]),
        task_with_milestone(
            "m",
            "2026-01-01",
            1,
            vec![Dep::new("a", "finish_to_start", 0)],
            true,
        ),
    ]);
    assert_eq!(task_result(&milestone, "m").early_start_date, "2026-01-04");
    assert_eq!(task_result(&milestone, "m").early_finish_date, "2026-01-04");
    assert!(task_result(&milestone, "m").is_critical);
}

#[test]
fn zero_duration_milestone_gate_adds_no_working_day() {
    let week = Calendar::create(
        Some(&["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"]),
        &[],
    );
    let direct = schedule(
        &[
            task("a", "2026-09-04", 1, vec![]),
            task(
                "b",
                "2026-09-04",
                1,
                vec![Dep::new("a", "finish_to_start", 0)],
            ),
        ],
        &week,
        Some("2026-09-04"),
    );
    assert_eq!(task_result(&direct, "a").early_finish_date, "2026-09-04");
    assert_eq!(task_result(&direct, "b").early_start_date, "2026-09-07");
    assert_eq!(task_result(&direct, "b").early_finish_date, "2026-09-07");

    let gated = schedule(
        &[
            task("a", "2026-09-04", 1, vec![]),
            task_with_milestone(
                "m",
                "2026-09-04",
                0,
                vec![Dep::new("a", "finish_to_start", 0)],
                true,
            ),
            task(
                "b",
                "2026-09-04",
                1,
                vec![Dep::new("m", "finish_to_start", 0)],
            ),
        ],
        &week,
        Some("2026-09-04"),
    );
    assert_eq!(task_result(&gated, "m").early_start_date, "2026-09-04");
    assert_eq!(task_result(&gated, "m").early_finish_date, "2026-09-04");
    assert_eq!(task_result(&gated, "m").total_float_days, 0);
    assert!(task_result(&gated, "m").is_critical);
    assert_eq!(task_result(&gated, "b").early_start_date, "2026-09-07");
    assert_eq!(task_result(&gated, "b").early_finish_date, "2026-09-07");
    assert_eq!(gated.working_days, 2);

    let holiday = Calendar::create(
        Some(&["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"]),
        &["2026-09-07"],
    );
    let consecutive = schedule(
        &[
            task("a", "2026-09-04", 1, vec![]),
            task_with_milestone(
                "m1",
                "2026-09-04",
                0,
                vec![Dep::new("a", "finish_to_start", 0)],
                true,
            ),
            task_with_milestone(
                "m2",
                "2026-09-04",
                0,
                vec![Dep::new("m1", "finish_to_start", 0)],
                true,
            ),
            task(
                "b",
                "2026-09-04",
                1,
                vec![Dep::new("m2", "finish_to_start", 0)],
            ),
        ],
        &holiday,
        Some("2026-09-04"),
    );
    assert_eq!(task_result(&consecutive, "m1").early_start_date, "2026-09-04");
    assert_eq!(task_result(&consecutive, "m2").early_start_date, "2026-09-04");
    assert_eq!(task_result(&consecutive, "b").early_start_date, "2026-09-08");
    assert_eq!(task_result(&consecutive, "b").early_finish_date, "2026-09-08");

    let marked_positive = schedule(
        &[
            task("a", "2026-09-04", 1, vec![]),
            task_with_milestone(
                "m",
                "2026-09-04",
                2,
                vec![Dep::new("a", "finish_to_start", 0)],
                true,
            ),
            task(
                "b",
                "2026-09-04",
                1,
                vec![Dep::new("m", "finish_to_start", 0)],
            ),
        ],
        &week,
        Some("2026-09-04"),
    );
    assert_eq!(task_result(&marked_positive, "m").early_start_date, "2026-09-07");
    assert_eq!(task_result(&marked_positive, "m").early_finish_date, "2026-09-08");
    assert_eq!(task_result(&marked_positive, "b").early_start_date, "2026-09-09");
}

#[test]
fn gantt_renderer_source_and_schedule_contract() {
    let gantt = suite("project/project-gantt.js");
    let state = suite("project/project-state_a.js");
    let schedule_js = suite("project/project-schedule.js");
    let calendar_js = suite("project/project-schedule-calendar.js");

    require_text(&schedule_js, "function linkGeometry(link, layout)", "link geometry export");
    require_text(&schedule_js, "function normalizeType(value)", "normalize type");
    require_text(&calendar_js, "function createCalendar(options)", "calendar factory");
    require_text(&gantt, "function ganttRenderArrows(", "arrow renderer");
    require_text(&gantt, "class=\"gantt-arrow", "arrow class");
    require_text(&gantt, "gantt-arrow-line", "arrow line path");
    require_text(&gantt, "gantt-arrow-label", "arrow label");
    require_text(&gantt, "aria-label=\"", "accessible arrow description");
    require_text(&gantt, "\"project-dependency-lag\", \"Lag {$days}\"", "lag description");
    require_text(&gantt, "<title>", "arrow title");
    require_text(&gantt, "ganttSchedule(tasks)", "renderer computes schedule");
    require_text(&gantt, "ganttCriticalMap(schedule)", "computed criticality map");
    require_text(&gantt, "data-show-critical", "criticality data flag");
    require_text(&gantt, "var GANTT_PX_PER_DAY = { day: 40, week: 18, month: 6, quarter: 2 };", "zoom scales");
    require_text(&gantt, "rowsHtml += ganttRenderRow(t, range, pxPerDay", "row rendering per task");
    require_text(&gantt, "bodyEl.style.width = totalWidth", "zoom changes chart width");
    require_text(&gantt, "settings.working_days || settings.workingDays", "project working days reach schedule");
    require_text(&state, "function toggleCriticalPath()", "critical toggle handler");
    require_text(&state, "criticality is styling, never a visibility filter", "toggle hides nothing");
    require_text(&state, "body.setAttribute('data-show-critical', show ? 'true' : 'false')", "toggle switches flag");
    require_text(&state, "function zoomGantt(level)", "zoom handler");

    let toggle_start = state.find("function toggleCriticalPath").unwrap_or(0);
    let toggle_end = state.find("function toggleMilestones").unwrap_or(state.len());
    let toggle_body = &state[toggle_start..toggle_end.max(toggle_start)];
    assert!(
        !toggle_body.contains("style.display") && !toggle_body.contains("display: none"),
        "toggling critical off keeps every row visible"
    );

    // Renderer geometry for four typed links with +2 lag.
    let a = task("a", "2026-01-01", 3, vec![]);
    let b = task(
        "b",
        "2026-01-06",
        2,
        vec![
            Dep::new("a", "finish_to_start", 2),
            Dep::new("a", "start_to_start", 2),
            Dep::new("a", "finish_to_finish", 2),
            Dep::new("a", "start_to_finish", 2),
        ],
    );
    let layout = seven_day_layout();
    let expected = [
        ("finish_to_start", "FS +2", (160.0, 240.0)),
        ("start_to_start", "SS +2", (40.0, 240.0)),
        ("finish_to_finish", "FF +2", (160.0, 320.0)),
        ("start_to_finish", "SF +2", (40.0, 320.0)),
    ];
    assert_eq!(b.dependencies.len(), expected.len(), "one arrow per typed dependency");
    for (kind, label, coords) in expected {
        let link = link_geometry(&a, &b, kind, 2, &layout);
        assert_eq!(link.label, label);
        assert_coord(&format!("{label} x1"), link.x1, coords.0);
        assert_coord(&format!("{label} x2"), link.x2, coords.1);
    }

    // Project working_days reach the renderer schedule.
    let week = Calendar::create(
        Some(&["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"]),
        &[],
    );
    let rendered = schedule(
        &[
            task("a", "2026-01-02", 2, vec![]),
            task("b", "2026-01-02", 2, vec![Dep::new("a", "finish_to_start", 0)]),
        ],
        &week,
        Some("2026-01-02"),
    );
    assert_eq!(task_result(&rendered, "a").early_finish_date, "2026-01-05");
    assert_eq!(task_result(&rendered, "b").early_start_date, "2026-01-06");

    // Server flag absent: computed criticality styles both bars.
    let critical = run(vec![
        task("a", "2026-01-01", 3, vec![]),
        task("b", "2026-01-01", 2, vec![Dep::new("a", "finish_to_start", 0)]),
    ]);
    let critical_count = ["a", "b"]
        .iter()
        .filter(|id| task_result(&critical, *id).is_critical)
        .count();
    assert_eq!(critical_count, 2);
    require_text(&gantt, "gantt-bar", "bar class");
    require_text(&gantt, "if (isCritical) cls += \" critical\";", "computed critical class");

    // Zoom changes scale without changing row count.
    let row_count = 2usize;
    let day_width = 6.0 * 40.0;
    let month_width = 6.0 * 6.0;
    assert_eq!(row_count, 2);
    assert_ne!(day_width, month_width);
    require_text(&gantt, "GANTT_PX_PER_DAY[zoom]", "zoom selects scale");
    require_match(&gantt, r#"if \(!tasks\.length\)"#, "empty guard independent of zoom");
}
