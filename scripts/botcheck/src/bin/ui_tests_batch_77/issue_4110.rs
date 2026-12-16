use crate::common;
use crate::dependency_model as model;
use crate::dependency_view as view;
use regex::Regex;
use serde_json::json;
use std::collections::BTreeSet;

fn fixture() -> Vec<serde_json::Value> {
    vec![
        json!({"id": "design", "title": "Design", "status": "in_progress", "dependencies": []}),
        json!({"id": "build", "title": "Build", "status": "todo", "dependencies": ["design"]}),
        json!({"id": "review", "title": "Review", "status": "todo", "dependencies": ["build"]}),
        json!({"id": "docs", "title": "Docs", "status": "todo", "dependencies": []}),
        json!({"id": "legacy", "title": "Legacy", "status": "todo", "dependencies": [{"id": "design"}]}),
        json!({"id": "orphan", "title": "Orphan", "status": "todo", "dependencies": ["ghost"]}),
    ]
}

fn joins(items: &[String]) -> String {
    items.join(">")
}

#[test]
fn dependency_cycle_4110() {
    let tasks_json = fixture();
    let index = model::index_tasks(&tasks_json);
    let strings = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();

    let chain = model::path_following_prerequisites(&index, "review", "design");
    assert_eq!(chain.as_deref().map(|items| joins(items)), Some("review>build>design".to_string()));

    let cycle = model::validate_add(&index, "design", &[], "review");
    assert!(!cycle.ok);
    assert_eq!(cycle.code, "cycle");
    assert_eq!(joins(&cycle.cycle), "design>review>build>design");
    assert_eq!(
        model::cycle_text(&index, &cycle.cycle),
        "Design \u{2192} Review \u{2192} Build \u{2192} Design"
    );

    assert!(model::validate_add(&index, "design", &[], "docs").ok);
    assert_eq!(model::validate_set(&index, "design", &strings(&["review"])).code, "cycle");
    assert!(model::validate_set(&index, "design", &strings(&["docs"])).ok);

    assert_eq!(model::validate_add(&index, "design", &[], "design").code, "self");
    assert_eq!(
        model::validate_add(&index, "build", &strings(&["design"]), "design").code,
        "duplicate"
    );
    assert_eq!(model::validate_add(&index, "design", &[], "ghost").code, "unavailable");
    assert_eq!(model::validate_set(&index, "design", &strings(&["design"])).code, "self");

    let (upstream, downstream) = model::link_model(&index, "build");
    assert_eq!(upstream.len(), 1);
    assert_eq!(upstream[0].id, "design");
    assert!(downstream.iter().any(|link| link.id == "review"));
    let (design_up, design_down) = model::link_model(&index, "design");
    assert_eq!(design_up.len(), 0);
    let mut downstream_ids: Vec<String> = design_down.iter().map(|link| link.id.clone()).collect();
    downstream_ids.sort();
    assert_eq!(downstream_ids.join(","), "build,legacy");
    let (orphan_up, _) = model::link_model(&index, "orphan");
    assert!(!orphan_up[0].available);
    assert_eq!(orphan_up[0].title, "");

    let by_title = model::search_tasks(&index, "design", &[], "rev");
    assert_eq!(by_title.len(), 1);
    assert_eq!(by_title[0].id, "review");
    let by_id = model::search_tasks(&index, "design", &[], "doc");
    assert_eq!(by_id.len(), 1);
    assert_eq!(by_id[0].id, "docs");
    assert_eq!(model::search_tasks(&index, "design", &[], "").len(), 0);
    assert!(model::search_tasks(&index, "design", &[], "design")
        .iter()
        .all(|task| task.id != "design"));

    assert!(model::same_set(&strings(&["a", "b"]), &strings(&["b", "a"])));
    assert_eq!(model::draft_count(&strings(&["a"]), &strings(&["a", "b"])), 1);

    let draft = view::Draft {
        links: strings(&["docs"]),
        baseline: Vec::new(),
        query: "rev".to_string(),
        ..view::Draft::default()
    };
    let markup = view::section_html(&tasks_json_task(&index, "design"), &draft, &index, true, false, "", false);
    assert!(markup.contains("data-gb-dep-remove=\"docs\""));
    assert!(markup.contains("Docs"));
    assert!(markup.contains("Blocked by (upstream)"));
    assert!(markup.contains("Blocks (downstream)"));
    assert!(markup.contains("Save dependencies"));
    assert!(!markup.contains("data-gb-dep-save=\"1\" disabled"));

    let cycle_draft = view::Draft {
        preview_id: "review".to_string(),
        ..view::Draft::default()
    };
    let cycle_markup = view::section_html(
        &tasks_json_task(&index, "design"),
        &cycle_draft,
        &index,
        false,
        false,
        "",
        false,
    );
    assert!(cycle_markup.contains("Design \u{2192} Review \u{2192} Build \u{2192} Design"));
    assert!(cycle_markup.contains("data-gb-dep-goto=\"build\""));
    assert!(cycle_markup.contains("role=\"alert\""));

    static_dependency_contract();
}

fn tasks_json_task(index: &std::collections::BTreeMap<String, model::Task>, id: &str) -> model::Task {
    match index.get(id) {
        Some(task) => task.clone(),
        None => {
            assert!(false, "missing task {id}");
            model::Task::default()
        }
    }
}

fn static_dependency_contract() {
    let html = common::read("botui/ui/suite/tasks/tasks.html");
    let timeline = common::read("botui/ui/suite/tasks/tasks-step-timeline.js");
    let controller = common::read("botui/ui/suite/tasks/tasks-dependencies.js");
    let view_src = common::read("botui/ui/suite/tasks/tasks-dependencies-view.js");
    let css = common::read("botui/ui/suite/tasks/tasks-dependencies.css");
    let route = common::read("botserver/crates/bottasks/src/task_api/dependencies.rs");
    let graph = common::read("botserver/crates/bottasks/src/task_api/dependency_graph.rs");
    let lib = common::read("botserver/crates/bottasks/src/lib.rs");

    for needle in [
        "tasks-dependencies-model.js",
        "tasks-dependencies-view.js",
        "tasks-dependencies.js",
        "tasks-dependencies.css",
    ] {
        assert!(html.contains(needle), "tasks.html missing {needle}");
    }
    assert!(timeline.contains("id=\"gb-task-dependencies\""));
    assert!(timeline.contains("GBTasksDependencies.render"));
    assert!(timeline.contains("data-task-id=\""));
    assert!(timeline.contains("gb-task-inspector"));
    assert!(controller.contains("/blocked-by"));
    assert!(controller.contains("method: \"PUT\""));
    assert!(controller.contains("tasks-dependency-stale"));
    assert!(controller.contains("sameSet(latest.dependencies, draft.baseline)"));
    assert!(controller.contains("tasks-dependency-save-failed"));
    assert!(controller.contains("draft.links = draft.links.filter"));
    assert!(controller.contains("STATE.returnTo"));
    assert!(view_src.contains("tasks-dependency-return"));
    assert!(route.contains("pg_advisory_xact_lock"));
    assert!(route.contains("conn.transaction"));
    assert!(route.contains("validate_dependency_set"));
    assert!(!route.contains("\"dependency_unavailable\""));
    assert!(graph.contains("\"dependency_unavailable\""));
    assert!(graph.contains("\"dependency_cycle\""));
    assert!(graph.find("cycle_from").map(|at| at > 0).unwrap_or(false));
    assert!(lib.contains("/api/tasks/:id/blocked-by"));
    assert!(lib.contains("put(handle_replace_dependencies)"));
    assert!(css.contains("min-height: 44px"));
    assert!(css.contains("@media (max-width: 639px)"));
    assert!(css.contains("grid-template-columns: minmax(0, 1fr)"));
    assert!(css.contains("overflow-wrap: anywhere"));

    let combined = format!("{controller}\n{view_src}");
    let mut keys = BTreeSet::new();
    match Regex::new(r"tasks-dependency-[a-z-]+") {
        Ok(pattern) => {
            for found in pattern.find_iter(&combined) {
                keys.insert(found.as_str().to_string());
            }
        }
        Err(error) => assert!(false, "key regex: {error}"),
    }
    assert!(keys.len() >= 25, "dependency key set too small: {}", keys.len());
    for locale in common::LOCALES {
        let catalog = common::read(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        for key in &keys {
            common::require_match(&catalog, &format!("(?m)^{key} = .+"), &format!("{locale}: {key}"));
        }
        let section = match catalog.find("# #4110") {
            Some(at) => &catalog[at..],
            None => "",
        };
        assert!(!common::matches(section, r"auto-[a-z]"), "{locale}: auto keys");
    }
    let pt = common::read("botlib/locales/pt-BR/ui-productivity.ftl");
    let en = common::read("botlib/locales/en/ui-productivity.ftl");
    common::require_match(&pt, r"tasks-dependency-cycle = .*\{path\}", "pt cycle path");
    common::require_match(&en, r"tasks-dependency-cycle = .*\{path\}", "en cycle path");
    common::require_match(
        &pt,
        r"tasks-dependency-unavailable-removed = .{80,}",
        "pt long removal notice",
    );
    let js_test = common::read("botui/ui/suite/tests/issue_4110_dependency_cycle_offline.js");
    assert!(common::line_count(&js_test) < 450);
}
