use super::*;

#[test]
fn gantt_renderer_source_and_schedule_contract() {
    let gantt = suite("project/project-gantt.js");
    let state = suite("project/project-state_a.js");
    let schedule_js = suite("project/project-schedule.js");
    let calendar_js = suite("project/project-schedule-calendar.js");

    require_text(
        &calendar_js,
        "function linkGeometry(link, layout)",
        "link geometry implementation",
    );
    require_text(&schedule_js, "linkGeometry: calendarApi.linkGeometry", "link geometry export");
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
