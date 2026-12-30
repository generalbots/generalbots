use super::support::OrAssert;
use super::projects_roles_model::{projects, ListAction, Project, ProjectWorld, Response};
use super::support::{regex, require_match, require_text, suite};

const HTML_SOURCE: &str = "project/project.html";
const SOURCE: &str = "project/project-import.js";

#[test]
fn shipped_markup_has_exactly_one_live_region_for_the_list() {
    let html = suite(HTML_SOURCE);
    let pattern = r#"<div id=\"project-list\"([^>]*)>([\s\S]*?)</div>"#;
    let captures = regex(pattern)
        .captures(&html)
        .unwrap_or_else(|| { assert!(false, "project.html must ship #project-list"); loop {} });
    let attrs = captures.get(1).map(|value| value.as_str()).unwrap_or("");
    let inner = captures.get(2).map(|value| value.as_str()).unwrap_or("");
    assert!(attrs.contains("aria-live=\"polite\""), "container is persistent polite region");
    assert!(attrs.contains("aria-busy=\"true\""), "list ships in initial busy state");
    assert!(
        !inner.contains("aria-live") && !inner.contains("role="),
        "initial placeholder nests no second live region"
    );
    assert!(inner.contains("Loading projects..."), "initial placeholder copy");
}

#[test]
fn source_owns_request_lifecycle_live_regions_and_retry() {
    let source = suite(SOURCE);
    require_text(&source, "var projectListRequestSeq = 0;", "request sequence");
    require_text(&source, "container.setAttribute('aria-busy', 'true');", "request marks busy");
    require_text(&source, "request === projectListRequestCurrent", "current request identity");
    require_text(&source, "document.getElementById('project-list') === request.container", "current window container");
    require_text(&source, "container.setAttribute('aria-live', mode === 'alert' ? 'off' : 'polite');", "single live region mode");
    require_text(&source, "project-loading-projects", "loading key");
    require_text(&source, "'No projects found'", "empty copy");
    require_text(&source, "project-list-load-failed", "http failure key");
    require_text(&source, "'Failed to load projects'", "http failure copy");
    require_text(&source, "project-list-error", "network failure key");
    require_text(&source, "'Error loading projects'", "network failure copy");
    require_text(&source, "project-list-session-expired", "expired session key");
    require_text(&source, "'Your session expired. Sign in to view projects.'", "expired copy");
    require_text(&source, "role=\"alert\" aria-live=\"assertive\" aria-atomic=\"true\"", "single alert child");
    require_text(&source, "project-list-retry", "retry class");
    require_text(&source, "project-list-sign-in", "sign in class");
    require_text(&source, "loadProjectList(request.query);", "retry reuses query");
    require_text(&source, "const url = query ? `/api/projects?q=${encodeURIComponent(query)}` : '/api/projects';", "query endpoint");
    require_match(
        &source,
        r"finally \{\s*//[\s\S]*?if \(isCurrentProjectListRequest\(request\)\) \{[\s\S]*?setAttribute\('aria-busy', 'false'\);",
        "finally clears busy only for current request",
    );
    require_text(&source, "if (!projects || projects.length === 0) {", "empty branch");
    require_text(&source, "renderProjectListRows(container, projects);", "row branch");
    require_text(&source, "bindProjectListAction(request, '.project-list-retry', function () {", "retry binding");
}

#[test]
fn success_clears_aria_busy_and_renders_rows() {
    let mut world = ProjectWorld::new();
    world.push_response(Response::Http {
        status: 200,
        ok: true,
        projects: Some(projects()),
    });
    assert!(world.load_project_list("").is_some());
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "false");
    assert_eq!(list.items.len(), 2);
    assert_eq!(list.action, ListAction::None);
    assert_eq!(list.aria_live, "polite");
    let announced = world.announced_once("Alpha");
    assert!(!announced.is_alert_child);
}

#[test]
fn in_flight_load_is_announced_by_container_alone() {
    let mut world = ProjectWorld::new();
    let request_id = world.load_project_list("alpha").or_assert("request");
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "true");
    assert_eq!(list.aria_live, "polite");
    let announced = world.announced_once("Loading projects...");
    assert!(!announced.is_alert_child);
    world.resolve_request(request_id, Some(projects()));
}

#[test]
fn empty_account_clears_aria_busy_and_announces_empty() {
    let mut world = ProjectWorld::new();
    world.push_response(Response::Http {
        status: 200,
        ok: true,
        projects: Some(Vec::new()),
    });
    assert!(world.load_project_list("nothing").is_some());
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "false");
    assert!(list.text.contains("No projects found"));
    assert_eq!(list.action, ListAction::None);
    let announced = world.announced_once("No projects found");
    assert!(!announced.is_alert_child);
}

#[test]
fn http_failure_clears_aria_busy_and_retry_reloads_same_query() {
    let mut world = ProjectWorld::new();
    world.push_response(Response::Http {
        status: 503,
        ok: false,
        projects: None,
    });
    assert!(world.load_project_list("alpha").is_some());
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "false");
    assert!(list.text.contains("Failed to load projects"));
    assert_eq!(list.action, ListAction::Retry);
    let failure_live = world.live_regions_containing("Failed to load projects");
    assert_eq!(failure_live.len(), 1, "failure text carried by one live region");
    assert_eq!(failure_live[0].role.as_deref(), Some("alert"));
    assert_eq!(world.current_list().or_assert("list").aria_live, "off", "container muted while alert speaks");

    world.push_response(Response::Http {
        status: 200,
        ok: true,
        projects: Some(projects()),
    });
    world.retry_click();
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "false");
    assert_eq!(list.aria_live, "polite");
    assert_eq!(list.action, ListAction::None);
    assert_eq!(list.items.len(), 2);
    assert_eq!(world.request_log.last().map(String::as_str), Some("/api/projects?q=alpha"));
    let regions = world.live_regions();
    assert_eq!(regions.len(), 1, "restored list announced by container alone");
    assert!(!regions[0].is_alert_child);
    assert!(world.live_regions_containing("Failed to load projects").is_empty());
}

#[test]
fn network_error_clears_aria_busy_and_retry_still_works() {
    let mut world = ProjectWorld::new();
    world.push_response(Response::NetworkError);
    assert!(world.load_project_list("").is_some());
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "false");
    assert!(list.text.contains("Error loading projects"));
    let failure_live = world.live_regions_containing("Error loading projects");
    assert_eq!(failure_live.len(), 1);
    assert_eq!(failure_live[0].role.as_deref(), Some("alert"));
    assert_eq!(world.current_list().or_assert("list").aria_live, "off");

    world.push_response(Response::Http {
        status: 200,
        ok: true,
        projects: Some(projects()),
    });
    world.retry_click();
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "false");
    assert_eq!(list.aria_live, "polite");
    assert_eq!(list.items.len(), 2);
}

#[test]
fn expired_session_clears_aria_busy_and_offers_sign_in() {
    let mut world = ProjectWorld::new();
    world.push_response(Response::Http {
        status: 401,
        ok: false,
        projects: None,
    });
    assert!(world.load_project_list("").is_some());
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "false");
    assert!(list.text.contains("session expired"));
    assert_eq!(list.action, ListAction::SignIn);
    let expired = world.live_regions_containing("session expired");
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].role.as_deref(), Some("alert"));
    assert_eq!(world.current_list().or_assert("list").aria_live, "off");
}

#[test]
fn stale_query_cannot_clear_newer_busy_state_or_replace_rows() {
    let mut world = ProjectWorld::new();
    let old = world.load_project_list("old").or_assert("old request");
    let new = world.load_project_list("new").or_assert("new request");
    assert_eq!(world.current_list().or_assert("list").aria_busy, "true");

    world.resolve_request(
        old,
        Some(vec![Project {
            id: "p-old".to_string(),
            name: "Old project".to_string(),
            status: "active".to_string(),
        }]),
    );
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "true", "old request cannot clear newer busy");
    assert!(!list.text.contains("Old project"), "old rows cannot replace newer query");

    world.resolve_request(
        new,
        Some(vec![Project {
            id: "p-new".to_string(),
            name: "New project".to_string(),
            status: "active".to_string(),
        }]),
    );
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "false");
    assert!(list.text.contains("New project"));
}

#[test]
fn closing_project_leaves_no_completion_on_next_window_list() {
    let mut world = ProjectWorld::new();
    let old = world.load_project_list("old").or_assert("old request");
    assert_eq!(world.current_list().or_assert("list").aria_busy, "true");
    world.close_and_reopen();
    world.resolve_request(old, Some(projects()));
    let list = world.current_list().or_assert("list");
    assert_eq!(list.aria_busy, "true", "closed window keeps its own initial busy state");
    assert_eq!(list.aria_live, "polite", "next window keeps own live region");
    assert_eq!(list.items.len(), 0);
    let alerts = world
        .live_regions()
        .into_iter()
        .filter(|region| region.role.as_deref() == Some("alert"))
        .count();
    assert_eq!(alerts, 0, "request outliving window announces nothing into new one");
}
