use super::support::{require_text, suite};

#[derive(Clone, Copy, Debug)]
struct Task {
    start: Option<&'static str>,
    end: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
struct DateRange {
    days: i64,
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn day_num(date: &str) -> Option<i64> {
    let parts = date.trim().split('-').collect::<Vec<_>>();
    if parts.len() != 3 {
        return None;
    }
    let year = parts[0].parse::<i64>().ok()?;
    let month = parts[1].parse::<i64>().ok()?;
    let day = parts[2].parse::<i64>().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

fn task_start(task: &Task) -> Option<&'static str> {
    task.start
}

fn task_end(task: &Task) -> Option<&'static str> {
    task.end
}

fn date_range(tasks: &[Task]) -> DateRange {
    let mut min = i64::MAX;
    let mut max = i64::MIN;
    for task in tasks {
        let Some(start) = task_start(task).and_then(day_num) else {
            continue;
        };
        let Some(end) = task_end(task).and_then(day_num) else {
            continue;
        };
        if start < min {
            min = start;
        }
        if end > max {
            max = end;
        }
    }
    if min == i64::MAX || max == i64::MIN {
        min = 0;
        max = min + 30;
    }
    DateRange {
        days: (max + 1) - (min - 1) + 1,
    }
}

fn px_per_day(scale: &str) -> i64 {
    match scale {
        "day" => 40,
        "week" => 18,
        "month" => 6,
        "quarter" => 2,
        _ => 1,
    }
}

struct GanttSandbox {
    client_width: f64,
    scroll_left: f64,
    tasks: Vec<Task>,
    chosen: Vec<String>,
    alerts: Vec<String>,
}

impl GanttSandbox {
    fn new(width: f64) -> Self {
        Self {
            client_width: width,
            scroll_left: 300.0,
            tasks: Vec::new(),
            chosen: Vec::new(),
            alerts: Vec::new(),
        }
    }

    fn zoom_gantt(&mut self, zoom: &str) {
        self.chosen.push(zoom.to_string());
    }

    fn fit_to_screen(&mut self) {
        if self.tasks.is_empty() {
            self.alerts.push(
                "Load a project with tasks before fitting the schedule.".to_string(),
            );
            return;
        }
        let range = date_range(&self.tasks);
        let scales = ["day", "week", "month", "quarter"];
        let available = self.client_width.max(1.0);
        let mut chosen = "quarter";
        for scale in scales {
            if (range.days * px_per_day(scale)) as f64 <= available {
                chosen = scale;
                break;
            }
        }
        self.zoom_gantt(chosen);
        self.scroll_left = 0.0;
    }
}

#[test]
fn project_fit_to_screen_3875() {
    let state_source = suite("project/project-state_a.js");
    require_text(
        &state_source,
        "function fitGanttToScreen()",
        "fitGanttToScreen exists",
    );
    require_text(
        &state_source,
        "const scales = ['day', 'week', 'month', 'quarter'];",
        "fit considers the four scales in order",
    );
    require_text(
        &state_source,
        "project-fit-empty",
        "empty state uses the project-fit-empty copy",
    );
    require_text(
        &state_source,
        "container.scrollLeft = 0;",
        "fit returns the chart to the start",
    );
    let gantt_source = suite("project/project-gantt.js");
    require_text(
        &gantt_source,
        "var GANTT_PX_PER_DAY = { day: 40, week: 18, month: 6, quarter: 2 };",
        "gantt scale widths",
    );
    require_text(
        &gantt_source,
        "function ganttDateRange(tasks)",
        "ganttDateRange exists",
    );

    let long_tasks = [
        Task {
            start: Some("2026-01-01"),
            end: Some("2026-02-10"),
        },
        Task {
            start: Some("2026-12-01"),
            end: Some("2026-12-01"),
        },
    ];
    let mut long_run = GanttSandbox::new(696.0);
    long_run.tasks = long_tasks.to_vec();
    long_run.fit_to_screen();
    assert_eq!(long_run.chosen.len(), 1, "one scale is selected");
    assert_eq!(
        long_run.chosen[0], "quarter",
        "the 335-day range falls back to Quarter"
    );
    let days = date_range(&long_run.tasks).days;
    let px = px_per_day(&long_run.chosen[0]);
    assert!(
        days * px <= 696,
        "the chosen scale fits the 696px viewport: {days} x {px}px"
    );
    assert_eq!(long_run.scroll_left, 0.0, "the view returns to the start");

    let mut short_run = GanttSandbox::new(696.0);
    short_run.tasks = vec![Task {
        start: Some("2026-01-01"),
        end: Some("2026-01-10"),
    }];
    short_run.fit_to_screen();
    assert_eq!(
        short_run.chosen.first().map(String::as_str),
        Some("day"),
        "a ten-day range fits at Day"
    );

    let mut empty_run = GanttSandbox::new(696.0);
    empty_run.tasks = Vec::new();
    empty_run.fit_to_screen();
    assert!(
        empty_run.chosen.is_empty(),
        "no scale is applied without tasks"
    );
    assert_eq!(empty_run.alerts.len(), 1);
    assert!(
        empty_run.alerts[0].contains("Load a project with tasks"),
        "the empty state explains why Fit did nothing"
    );
    assert_eq!(
        empty_run.scroll_left, 300.0,
        "the existing scroll position is untouched"
    );

    let _ = date_range(&long_tasks);
}
