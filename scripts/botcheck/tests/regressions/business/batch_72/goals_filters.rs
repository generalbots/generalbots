use super::goals_model::{GoalsModel, Objective};
use super::support::{suite, require_text};

#[test]
fn latest_objectives_response_wins_and_failure_retries_same_query() {
    let mut app = GoalsModel::new();
    app.selected = Some(Objective::new("q1", "First"));
    app.filters.level = "team".to_string();
    app.filters.status = "active".to_string();
    app.filters.period = "q1-2026".to_string();

    let first = app.load_objectives();
    app.filters.period = "q2-2026".to_string();
    let second = app.load_objectives();
    app.resolve_request(
        second,
        Ok(vec![Objective::new("q2", "Second quarter")]),
    );
    app.resolve_request(first, Err(()));
    assert_eq!(app.events_loaded, 1);
    assert_eq!(app.closed_panels, 1);
    assert_eq!(app.objectives[0].id, "q2");
    for surface in [&app.sidebar_html, &app.grid_html, &app.table_html] {
        assert!(
            surface.contains("Second quarter"),
            "every surface renders the newest payload"
        );
    }

    let failed = app.load_objectives();
    app.resolve_request(failed, Err(()));
    assert!(app.sidebar_html.contains("data-goals-load-retry"));

    let retry = app.load_objectives();
    assert_eq!(app.requests[retry].url, app.requests[failed].url);
    app.resolve_request(retry, Ok(vec![Objective::new("q2", "Recovered")]));
    assert!(app.grid_html.contains("Recovered"));
}

#[test]
fn goals_objectives_source_guards_sequence_and_retry() -> Result<(), String> {
    let source = suite("goals/modules/03_objectives.js")?;
    require_text(
        &source,
        "one monotonic sequence owns the whole read",
        "sequence guard comment exists",
    )?;
    require_text(&source, "if (sequence !== objectiveLoads) return;", "stale reads are ignored")?;
    require_text(&source, "data-goals-load-retry", "failure offers retry")?;
    require_text(&source, "Objectives could not be loaded.", "failure copy exists")?;
    require_text(&source, "goals-select-objective", "stale selection resets the detail")?;
    require_text(&source, "No objective matches that search.", "search empty state exists")?;
    Ok(())
}
