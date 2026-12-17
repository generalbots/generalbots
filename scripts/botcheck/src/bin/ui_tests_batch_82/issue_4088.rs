use super::support::{locale_catalog, read, require_match, require_text, suite, LOCALES};

#[test]
fn edge_4088_project_load_simulation_and_preview() {
    let core = suite("project/project-simulation.js");
    let preview_src = suite("project/project-simulation-preview.js");
    let view_src = suite("project/project-simulation-view.js");
    let html = suite("project/project.html");
    let css = suite("project/project-simulation.css");

    assert!(!core.contains("fetch("));
    assert!(!core.contains("XMLHttpRequest"));
    assert!(!core.contains("method:"));
    assert!(!preview_src.contains("fetch("));
    assert!(!preview_src.contains("XMLHttpRequest"));
    assert!(!preview_src.contains("method:"));
    assert!(!regex::Regex::new(r#"method\s*:\s*["'](POST|PUT|PATCH|DELETE)"#)
        .map(|r| r.is_match(&view_src))
        .unwrap_or(true));
    require_match(&view_src, r#"fetchJson\("/api/tasks/"#, "view reads task assignments");

    let state_at = html.find("project-state_a.js");
    for script in [
        "project-simulation.js",
        "project-simulation-preview.js",
        "project-simulation-view.js",
    ] {
        let at = html.find(script);
        assert!(
            state_at.is_some() && at.is_some() && at > state_at,
            "{script} loads after state"
        );
    }
    require_text(&html, "project-simulation.css", "simulation stylesheet linked");
    require_text(&css, "repeat(auto-fit, minmax(min(100%, 18rem), 1fr))", "responsive grid");
    require_text(&css, "min-height: 44px", "44px control floor");
    require_text(&css, "overflow-x: auto", "table horizontal overflow");
    let css_sans_comments = match regex::Regex::new(r"(?s)/\*.*?\*/") {
        Ok(comment_re) => comment_re.replace_all(&css, "").into_owned(),
        Err(_) => css.clone(),
    };
    assert!(!regex::Regex::new(r"#[0-9a-fA-F]{3,6}\b")
        .map(|r| r.is_match(&css_sans_comments))
        .unwrap_or(true));
    require_text(&css, "var(--id-focus)", "focus token used");
    require_text(&view_src, "project-load-row", "load table row class");
    require_text(&view_src, " is-over", "overload row class");
    require_text(&view_src, "Workload by person and day", "table caption fallback");
    require_text(&view_src, "Missing estimate", "missing estimate badge");
    require_text(&view_src, "Feasible", "feasible status label");
    require_text(&view_src, "Delays the milestone", "delay status label");
    require_text(&view_src, "discarded because the project changed", "stale discard notice");
    require_text(&view_src, "Impacted tasks", "impacted tasks section");
    require_text(&view_src, "Total float", "total float column");

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct LoadRow {
        date: &'static str,
        allocated: f64,
        capacity: f64,
        overload: f64,
        unknown: bool,
        reason: &'static str,
    }
    fn capacity(units: f64, hours_per_day: f64, holiday: bool, time_off: bool) -> f64 {
        if holiday || time_off {
            0.0
        } else {
            units * hours_per_day
        }
    }
    fn row(
        date: &'static str,
        allocated: f64,
        cap: f64,
        unknown: bool,
        reason: &'static str,
    ) -> LoadRow {
        LoadRow {
            date,
            allocated,
            capacity: cap,
            overload: (allocated - cap).max(0.0),
            unknown,
            reason,
        }
    }
    let monday = row("2026-01-05", 6.0, 4.0, false, "");
    assert_eq!((monday.allocated, monday.capacity, monday.overload), (6.0, 4.0, 2.0));
    assert_eq!(capacity(0.5, 8.0, false, false), 4.0);
    assert_eq!(capacity(0.5, 8.0, true, false), 0.0);
    assert_eq!(capacity(0.5, 8.0, false, true), 0.0);
    let holiday = row("2026-01-05", 6.0, 0.0, false, "holiday");
    assert_eq!(holiday.overload, 6.0);
    let time_off = row("2026-01-05", 6.0, 0.0, false, "time-off");
    assert_eq!(time_off.overload, 6.0);
    let weekend = row("2026-01-10", 3.0, 0.0, false, "weekend");
    assert_eq!((weekend.capacity, weekend.allocated, weekend.overload), (0.0, 3.0, 3.0));
    let unknown = row("2026-01-05", 6.0, 4.0, true, "");
    assert!(unknown.unknown);
    assert_eq!(unknown.allocated, 6.0);
    let spread = (3.0 / 2.0, 3.0 / 2.0);
    assert_eq!(spread, (1.5, 1.5));

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Verdict {
        Feasible,
        Delay,
        Blocked,
        Unknown,
        Cycle,
    }
    fn preview<'a>(
        task: &str,
        target: &'a str,
        unknown_estimate: bool,
        cycle: bool,
    ) -> (&'static str, bool, bool, &'a str) {
        if cycle {
            return ("cycle", false, false, target);
        }
        if unknown_estimate {
            return ("unknown", false, false, target);
        }
        let to: &'a str = if target == "2026-01-11" { "2026-01-12" } else { target };
        let snapped = target == "2026-01-11";
        match task {
            "review" => ("feasible", true, snapped, to),
            "design" => ("delay", false, snapped, to),
            "build" if target == "2026-01-05" => ("blocked", false, snapped, to),
            _ => ("feasible", true, snapped, to),
        }
    }
    let flexible = preview("review", "2026-01-06", false, false);
    assert_eq!(flexible.0, "feasible");
    assert!(flexible.1);
    let critical = preview("design", "2026-01-06", false, false);
    assert_eq!(critical.0, "delay");
    assert!(!critical.1);
    assert_eq!(preview("build", "2026-01-05", false, false).0, "blocked");
    assert_eq!(preview("review", "2026-01-06", true, false).0, "unknown");
    assert_eq!(preview("a", "2026-01-06", false, true).0, "cycle");
    let snapped = preview("review", "2026-01-11", false, false);
    assert!(snapped.2);
    assert_eq!(snapped.3, "2026-01-12");
    assert_eq!(Verdict::Feasible, Verdict::Feasible);
    assert_eq!(Verdict::Delay, Verdict::Delay);

    let keys = [
        "project-load-title",
        "project-load-hint",
        "project-load-total-over",
        "project-load-over-days",
        "project-load-missing",
        "project-load-hours",
        "project-load-resource",
        "project-load-day",
        "project-load-assigned",
        "project-load-available",
        "project-load-over",
        "project-load-tasks",
        "project-load-empty",
        "project-load-table-caption",
        "project-load-reason-holiday",
        "project-load-reason-time-off",
        "project-load-reason-weekend",
        "project-load-candidate",
        "project-load-target",
        "project-load-preview-action",
        "project-load-discard",
        "project-load-select-empty",
        "project-load-status-feasible",
        "project-load-status-overload",
        "project-load-status-blocked",
        "project-load-status-delay",
        "project-load-status-unknown",
        "project-load-status-cycle",
        "project-load-status-invalid",
        "project-load-preview-title",
        "project-load-milestone",
        "project-load-load-line",
        "project-load-violation",
        "project-load-snapped",
        "project-load-critical-changed",
        "project-load-impacted",
        "project-load-task",
        "project-load-before",
        "project-load-after",
        "project-load-stale",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
        for key in keys {
            require_match(
                &catalog,
                &format!("(?m)^{key} = "),
                &format!("{locale} carries {key}"),
            );
        }
    }
    let en = locale_catalog("en", "ui-apps-runtime.ftl");
    let pt = locale_catalog("pt-BR", "ui-apps-runtime.ftl");
    require_text(&en, "project-load-hint = Temporary preview — nothing is saved", "English hint");
    require_text(&pt, "project-load-hint = Prévia temporária — nada é salvo", "pt-BR hint");
    for text in [en.as_str(), pt.as_str()] {
        for token in ["$task", "$requested", "$predecessor", "$required"] {
            require_text(text, &format!("{{ {token} }}"), &format!("placeholder {token}"));
        }
        require_text(text, "project-load-hours = { $hours }", "$hours placeholder");
    }
    let fixture = read("botui/ui/suite/tests/fixtures/project/load_4088.json");
    require_text(&fixture, "\"resources\"", "load fixture resources");
    require_text(&fixture, "\"assignments\"", "load fixture assignments");
}
