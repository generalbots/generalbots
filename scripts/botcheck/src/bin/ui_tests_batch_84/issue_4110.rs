#[path = "dependency_model.rs"]
mod dependency_model;
use dependency_model::{
    cycle_text, draft_count, link_model, path_following_prerequisites, same_set, search_tasks,
    tasks_fixture, validate_add, validate_set,
};
use super::support::{
    locale_catalog, read, require_match, require_no_match, require_text, suite, LOCALES,
};
use regex::Regex;
use std::collections::BTreeSet;

#[test]
fn edge_4110_dependency_cycle_model_and_wiring() {
    let index = tasks_fixture();
    let chain = path_following_prerequisites(&index, "review", "design").unwrap_or_default();
    assert_eq!(chain.join(">"), "review>build>design");

    let cycle = validate_add(&index, "design", &[], "review");
    assert!(!cycle.ok);
    assert_eq!(cycle.code, "cycle");
    assert_eq!(cycle.cycle.join(">"), "design>review>build>design");
    assert_eq!(
        cycle_text(&index, &cycle.cycle),
        "Design \u{2192} Review \u{2192} Build \u{2192} Design"
    );

    assert!(validate_add(&index, "design", &[], "docs").ok);
    assert_eq!(
        validate_set(&index, "design", &["review".to_string()]).code,
        "cycle"
    );
    assert!(validate_set(&index, "design", &["docs".to_string()]).ok);
    assert_eq!(validate_add(&index, "design", &[], "design").code, "self");
    assert_eq!(
        validate_add(&index, "build", &["design".to_string()], "design").code,
        "duplicate"
    );
    assert_eq!(validate_add(&index, "design", &[], "ghost").code, "unavailable");
    assert_eq!(
        validate_set(&index, "design", &["design".to_string()]).code,
        "self"
    );

    let (build_upstream, build_downstream) = link_model(&index, "build");
    assert_eq!(build_upstream.len(), 1);
    assert_eq!(build_upstream[0].id, "design");
    assert_eq!(build_upstream[0].status, "in_progress");
    assert!(build_downstream.iter().any(|link| link.id == "review"));
    let (design_upstream, mut design_downstream) = link_model(&index, "design");
    assert!(design_upstream.is_empty());
    design_downstream.sort_by(|left, right| left.id.cmp(&right.id));
    let downstream_ids: Vec<&str> = design_downstream.iter().map(|link| link.id.as_str()).collect();
    assert_eq!(downstream_ids, vec!["build", "legacy"]);
    let (orphan_upstream, _) = link_model(&index, "orphan");
    assert_eq!(orphan_upstream.len(), 1);
    assert!(!orphan_upstream[0].available);
    assert_eq!(orphan_upstream[0].title, "");

    assert_eq!(search_tasks(&index, "design", &[], "rev"), vec!["review"]);
    assert_eq!(search_tasks(&index, "design", &[], "doc"), vec!["docs"]);
    assert!(search_tasks(&index, "design", &[], "").is_empty());
    assert!(search_tasks(&index, "design", &[], "design")
        .iter()
        .all(|id| id != "design"));

    assert!(same_set(&["a", "b"], &["b", "a"]));
    assert_eq!(draft_count(&["a"], &["a", "b"]), 1);

    let html = suite("tasks/tasks.html");
    for asset in [
        "tasks-dependencies-model.js",
        "tasks-dependencies-view.js",
        "tasks-dependencies.js",
        "tasks-dependencies.css",
    ] {
        require_text(&html, asset, "tasks.html loads dependency asset");
    }
    let timeline = suite("tasks/tasks-step-timeline.js");
    require_text(&timeline, "id=\"gb-task-dependencies\"", "inspector dependency mount");
    require_text(&timeline, "GBTasksDependencies.render", "inspector renders dependency editor");
    require_text(&timeline, "data-task-id=\"", "inspector exposes selected task");
    require_text(&timeline, "gb-task-inspector", "inspector host class");
    let controller = suite("tasks/tasks-dependencies.js");
    let view = suite("tasks/tasks-dependencies-view.js");
    let css = suite("tasks/tasks-dependencies.css");
    let route = read("botserver/crates/bottasks/src/task_api/dependencies.rs");
    let graph = read("botserver/crates/bottasks/src/task_api/dependency_graph.rs");
    let lib = read("botserver/crates/bottasks/src/lib.rs");

    require_text(&controller, "/blocked-by", "controller uses blocked-by route");
    require_text(&controller, "method: \"PUT\"", "controller commits with PUT");
    require_text(&controller, "tasks-dependency-stale", "stale graph notice");
    require_text(
        &controller,
        "sameSet(latest.dependencies, draft.baseline)",
        "stale check keeps draft",
    );
    require_text(&controller, "tasks-dependency-save-failed", "save failed notice");
    require_text(&controller, "draft.links = draft.links.filter", "failed save drops vanished link");
    require_text(&controller, "STATE.returnTo", "navigation return state");
    require_text(&view, "tasks-dependency-return", "return control copy");
    require_text(&view, "data-gb-dep-remove", "unsaved addition removable");
    require_text(&view, "Blocked by (upstream)", "upstream heading");
    require_text(&view, "Blocks (downstream)", "downstream heading");
    require_text(&view, "Save dependencies", "save action");
    require_text(&view, "data-gb-dep-goto", "cycle preview navigation");
    require_text(&view, "role=\"alert\"", "cycle preview announced");
    require_text(&route, "pg_advisory_xact_lock", "route locks graph transaction");
    require_text(&route, "conn.transaction", "route wraps transaction");
    require_text(&route, "validate_dependency_set", "route validates latest graph");
    assert!(!route.contains("\"dependency_unavailable\""));
    require_text(&graph, "\"dependency_unavailable\"", "validator names unavailable");
    require_text(&graph, "\"dependency_cycle\"", "validator names cycle");
    require_text(&graph, "cycle_from", "validator returns cycle path");
    require_text(&lib, "/api/tasks/:id/blocked-by", "blocked-by route registered");
    require_text(&lib, "put(handle_replace_dependencies)", "blocked-by PUT handler registered");
    require_text(&css, "min-height: 44px", "dependency controls keep 44px targets");
    require_text(&css, "@media (max-width: 639px)", "mobile columns stack");
    require_text(&css, "grid-template-columns: minmax(0, 1fr)", "columns may shrink");
    require_text(&css, "overflow-wrap: anywhere", "long titles wrap");

    let mut keys: BTreeSet<String> = BTreeSet::new();
    let key_pattern = match Regex::new(r"tasks-dependency-[a-z-]+") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad key regex: {error}");
            return;
        }
    };
    for source in [&controller, &view] {
        for found in key_pattern.find_iter(source) {
            keys.insert(found.as_str().to_string());
        }
    }
    assert!(keys.len() >= 25, "editor uses the full dependency key set");
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-productivity.ftl");
        for key in &keys {
            require_match(
                &catalog,
                &format!(r"(?m)^{key} = .+"),
                &format!("{locale}: missing {key}"),
            );
        }
        if let Some(marker) = catalog.find("# #4110") {
            require_no_match(
                &catalog[marker..],
                r"auto-[a-z]",
                &format!("{locale}: no auto-generated catalog keys"),
            );
        }
    }
    let pt = locale_catalog("pt-BR", "ui-productivity.ftl");
    let en = locale_catalog("en", "ui-productivity.ftl");
    require_match(
        &pt,
        r"tasks-dependency-cycle = .*\{path\}",
        "pt-BR keeps cycle placeholder",
    );
    require_match(
        &en,
        r"tasks-dependency-cycle = .*\{path\}",
        "English keeps cycle placeholder",
    );
    let pt_removed = pt
        .lines()
        .find(|line| line.starts_with("tasks-dependency-unavailable-removed = "))
        .and_then(|line| line.split_once(" = "))
        .map(|(_, value)| value.chars().count())
        .unwrap_or(0);
    assert!(pt_removed >= 80, "pt-BR carries the long removal notice");

    let js_test = read("botui/ui/suite/tests/issue_4110_dependency_cycle_offline.js");
    assert!(js_test.lines().count() < 450, "JS regression stays under 450 lines");
}