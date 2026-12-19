use super::goals_model::{GoalsModel, Objective};
use super::support::{suite, require_text};

#[test]
fn reversed_responses_keep_the_latest_period() {
    let mut env = GoalsModel::new();
    env.set_period("q1-2026");
    env.set_period("q2-2026");
    assert_eq!(env.requests.len(), 2, "two period selections issued two reads");
    assert!(env.requests[0].url.contains("period=q1-2026"));
    assert!(env.requests[1].url.contains("period=q2-2026"));
    assert_eq!(env.filters.period, "q2-2026", "the selector stayed on q2-2026");

    env.resolve_request(
        1,
        Ok(vec![Objective::new("q2", "Second quarter")]),
    );
    assert!(env.sidebar_html.contains("Second quarter"), "Q2 filled the sidebar");

    env.resolve_request(
        0,
        Ok(vec![Objective::new("q1", "First quarter")]),
    );
    assert!(env.sidebar_html.contains("Second quarter"), "late Q1 kept Q2");
    assert!(!env.sidebar_html.contains("First quarter"), "the sidebar never showed Q1");
    assert!(
        env.grid_html.contains("Second quarter") && !env.grid_html.contains("First quarter"),
        "the cards stayed on Q2"
    );
    assert!(
        env.table_html.contains("Second quarter") && !env.table_html.contains("First quarter"),
        "the table stayed on Q2"
    );
    assert_eq!(env.objectives.len(), 1);
    assert_eq!(env.objectives[0].id, "q2");
    assert_eq!(env.events_loaded, 1, "an obsolete response fired no loaded event");
}

#[test]
fn failures_respect_sequence_and_retry_same_filters() {
    let mut env = GoalsModel::new();
    env.set_period("q1-2026");
    env.set_period("q2-2026");
    env.resolve_request(
        1,
        Ok(vec![Objective::new("q2", "Second quarter")]),
    );
    let before = env.sidebar_html.clone();
    let events_before = env.events_loaded;

    env.resolve_request(0, Err(()));
    assert_eq!(env.sidebar_html, before, "a failed obsolete read kept the list");
    assert!(!env.sidebar_html.contains("could not be loaded"));
    assert_eq!(env.retry_buttons(), 0, "a failed obsolete read offered no retry");
    assert_eq!(env.events_loaded, events_before);

    env.set_period("q3-2026");
    let current_index = env.requests.len() - 1;
    let current_url = env.requests[current_index].url.clone();
    env.resolve_request(current_index, Err(()));
    assert!(env.sidebar_html.contains("Objectives could not be loaded."));
    assert!(env.grid_html.contains("Objectives could not be loaded."));
    assert!(env.table_html.contains("Objectives could not be loaded."));
    assert_eq!(env.retry_buttons(), 3, "each failed surface offered one retry");

    let calls_before = env.requests.len();
    env.retry_click();
    assert_eq!(env.requests.len(), calls_before + 1, "Retry issued one read");
    assert_eq!(
        env.requests[env.requests.len() - 1].url, current_url,
        "Retry kept period, level and status together"
    );
    let retry_index = env.requests.len() - 1;
    env.resolve_request(
        retry_index,
        Ok(vec![Objective::new("q3", "Third quarter")]),
    );
    assert!(env.sidebar_html.contains("Third quarter"));
    assert_eq!(env.retry_buttons(), 0, "a successful retry removed failure controls");
    assert_eq!(env.events_loaded, events_before + 1);
}

#[test]
fn rapid_filters_search_and_stale_selection() {
    let mut env = GoalsModel::new();
    env.set_period("q1-2026");
    env.filters.status = "at_risk".to_string();
    env.set_level("team");
    env.set_period("q2-2026");
    env.set_level("company");
    env.filters.status = "all".to_string();
    env.set_period("all");
    env.set_level("all");
    assert_eq!(env.requests.len(), 6, "every rapid selection issued its read");
    let combined = &env.requests[1].url;
    assert!(combined.contains("level=team"));
    assert!(combined.contains("period=q1-2026"));
    assert!(combined.contains("status=at_risk"));
    assert_eq!(
        env.requests[5].url, "/api/goals/objectives",
        "All periods dropped the period and every other filter"
    );

    let titles = [
        "Q1 team risk",
        "Q1 level change",
        "Q2 company",
        "Company result",
        "Status all",
        "All periods quarter",
    ];
    env.resolve_request(
        5,
        Ok(vec![Objective::new("all", titles[5])]),
    );
    for index in (0..5).rev() {
        env.resolve_request(
            index,
            Ok(vec![Objective::new(&format!("stale-{index}"), titles[index])]),
        );
    }
    assert_eq!(env.objectives.len(), 1);
    assert_eq!(env.objectives[0].id, "all");
    assert!(env.sidebar_html.contains("All periods quarter"));
    for title in &titles[0..5] {
        assert!(
            !env.sidebar_html.contains(title),
            "obsolete selection {title} never rendered"
        );
    }
    assert_eq!(env.events_loaded, 1, "the rapid burst fired one loaded event");

    // Client-side search filters what is loaded and never reaches the network.
    let calls_before = env.requests.len();
    env.search = "absent".to_string();
    env.render_objectives();
    assert!(env.sidebar_html.contains("No objective matches that search."));
    assert_eq!(env.objectives.len(), 1, "search never changed the loaded payload");
    assert_eq!(env.requests.len(), calls_before, "search issued no request");
    env.search.clear();

    // A detail selection from an older payload cannot survive the new list.
    env.details_html = "<h2>First quarter</h2>".to_string();
    env.selected = Some(Objective::new("q1", "First quarter"));
    env.set_period("q4-2026");
    let last = env.requests.len() - 1;
    env.resolve_request(
        last,
        Ok(vec![Objective::new("all", "All periods quarter")]),
    );
    assert!(env.selected.is_none(), "a stale detail selection was reset");
    assert!(
        env.details_html.contains("Select an objective first."),
        "the details panel returned to its placeholder"
    );
    assert!(
        env.details_collapsed,
        "the details panel was collapsed with the reset selection"
    );
    assert_eq!(env.selected_cards(), 0, "no card stayed marked as selected");
}

#[test]
fn goals_filters_are_built_and_bound_by_shipped_modules() -> Result<(), String> {
    let model = suite("goals/modules/14_hierarchy_model.js")?;
    let boot = suite("goals/modules/14c_hierarchy_boot.js")?;
    require_text(&model, "function objectivesQuery(filters)", "query builder exists")?;
    require_text(&model, "params.push(\"level=\"", "level filter is part of the query")?;
    require_text(&model, "params.push(\"period=\"", "period filter is part of the query")?;
    require_text(&model, "params.push(\"status=\"", "status filter is part of the query")?;
    require_text(&model, "params.push(\"owner_id=\"", "owner filter is part of the query")?;
    require_text(&boot, "getElementById(\"period-select\")", "period selector is bound")?;
    require_text(&boot, "getElementById(\"goals-level-filter\")", "level selector is bound")?;
    require_text(&boot, "state.filters.period", "period writes shared filters")?;
    require_text(&boot, "state.filters.level", "level writes shared filters")?;
    Ok(())
}
