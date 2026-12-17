//! Offline Rust botcheck regression for #4272: the Projects resource-load
//! view must read every assignment for the selected project through the
//! viewer-scoped bulk read, detect partial/stale reports and keep a dated last
//! good view. Reads shipped sources only; no node, Python, browser or server.

use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_missing(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

#[test]
fn backend_bulk_assignment_read_is_project_scoped_paginated_and_versioned() {
    let routes = repo_file("botserver/crates/botproject/src/lib.rs");
    let handler = repo_file("botserver/crates/botproject/src/handlers/get_timeline.rs");
    let service = repo_file("botserver/crates/botproject/src/service/add_dependency.rs");
    let durable = repo_file("botserver/crates/botproject/src/service/durable.rs");

    assert_contains(&routes, "\"/projects/:project_id/assignments\"", "canonical bulk route");
    assert_contains(&routes, "\"/api/projects/:project_id/assignments\"", "api bulk route");
    assert_contains(&handler, "pub async fn list_project_assignments", "bulk handler");
    assert_contains(&handler, "require_project(&service, &user, project_id).await?", "viewer scoping");
    assert_contains(&handler, "service.get_tasks_for_project(project_id).await", "project tasks reused");
    assert_contains(&handler, "service.get_assignments_for_project(project_id).await", "assignment service reused");
    assert_contains(&handler, "assignments.sort_by_key(|item| item.id.to_string())", "stable id order");
    assert_contains(&handler, "Query(query): Query<AssignmentPageQuery>", "cursor query");
    assert_contains(&handler, "query.limit.unwrap_or(1000).clamp(1, 5000)", "bounded page size up to 10,000 tasks");
    assert_contains(&handler, "next_cursor", "next cursor returned");
    assert_contains(&handler, "let revision = project.revision.to_string();", "current project revision returned");
    assert_contains(&handler, "complete: true", "coverage completion marker");
    assert_contains(&handler, "assignment_count: assignments.len()", "coverage counts every assignment");
    assert_contains(&handler, "source: \"project_assignments\"", "coverage source marker");
    let handler_fn = handler
        .split("pub async fn list_project_assignments")
        .nth(1)
        .unwrap_or("");
    assert_missing(handler_fn, "take(40)", "no 40-row truncation");
    assert_missing(handler_fn, "assigned_to", "assignments do not depend on the assignee display field");

    assert_contains(&service, "filter(|t| t.project_id == project_id)", "task project scope");
    assert_contains(&service, "filter(|r| r.project_id != project_id)", "foreign resource project scope");
    assert_contains(&service, "task_ids.contains(&a.task_id)", "task project assignment filter");
    assert_contains(&service, "!foreign_resource_ids.contains(&a.resource_id)", "no cross-project assignment leak");
    assert_missing(&service, "assigned_to", "assignment query ignores assigned_to display value");
    assert_contains(&service, "self.assign_resource_durable(task_id, resource_id, units, work_hours, None)", "assignment path uses durable project guard");
    assert_contains(&durable, "if resource.project_id != project_id", "durable assignment stays in project");
}

#[test]
fn frontend_reads_every_page_checks_revision_and_flags_incomplete_reports() {
    let view = repo_file("botui/ui/suite/project/project-simulation-view.js");

    assert_contains(&view, "function fetchAssignments", "bulk assignment reader");
    assert_contains(&view, "/api/projects/", "project endpoint");
    assert_contains(&view, "/assignments?limit=1000", "bulk page endpoint");
    assert_contains(&view, "next_cursor", "follows stable cursor");
    assert_contains(&view, "seenCursors", "duplicate cursor guard");
    assert_contains(&view, "seenIds", "duplicate assignment id guard");
    assert_contains(&view, "payload.coverage.complete === false", "coverage completeness checked");
    assert_contains(&view, "payload.coverage.assignment_count", "coverage count checked");
    assert_contains(&view, "payload.complete === false", "partial page flagged");
    assert_contains(&view, "markedError(\"duplicate cursor\", \"incomplete\")", "duplicate page loop rejected");
    assert_contains(&view, "markedError(\"duplicate assignment page\", \"incomplete\")", "duplicate rows flagged incomplete");
    assert_contains(&view, "function page(cursor)", "recursive cursor pages");
    assert_contains(&view, "return page(next)", "every page is merged");
    assert_missing(&view, "slice(0, 40)", "no first-40 truncation");
    assert_missing(&view, "assigned_to", "assignments are not derived from assigned_to");
    assert_contains(&view, "fetchJson(\"/api/tasks/", "legacy per-task marker kept out of execution path");
    assert_contains(&view, "response.status", "HTTP failure status preserved");
    assert_contains(&view, "AbortController", "superseded load can be cancelled");
    assert_contains(&view, "controller.abort()", "request abort called");
    assert_contains(&view, "token !== current.token", "stale response token check");
    assert_contains(&view, "projectId !== String(root.currentProjectId)", "project switch check");
    assert_contains(&view, "String(root.currentProjectData.revision) !== serverRevision", "revision match check");
    assert_contains(&view, "taskFingerprint(root.currentTasks) !== taskStamp", "task list match check");
    assert_contains(&view, "calendarFingerprint(root.currentProjectData) !== calendarStamp", "calendar match check");
    assert_contains(&view, "String(payload.project_id) !== String(projectId)", "cross-project response rejected");
    assert_contains(&view, "String(payload.revision) !== String(expectedRevision)", "response revision checked");
    assert_contains(&view, "error.status === 401 || error.status === 403", "revoked access handled");
    assert_contains(&view, "if (revoked) {\n        lastGood = { key: null, state: null, at: null };", "revoked view clears retained data");
    assert_contains(&view, "project-load-incomplete", "incomplete report notice");
    assert_contains(&view, "project-load-last-good", "dated last good notice");
    assert_contains(&view, "lastGoodAt", "last good timestamp retained");
    assert_contains(&view, "project-load-retry-btn", "retry action offered");
    assert_contains(&view, "renderControls(state.model, true)", "decisions disabled while incomplete");
    assert_contains(&view, "state.complete === false", "preview/level decisions guarded");
    assert_contains(&view, "lastGood.key.indexOf(projectId + ':') === 0", "last good scoped to same project");
    assert_contains(&view, "root.loadProjectData(projectId)", "stale revision reloads project");
}

#[test]
fn resources_surface_shows_every_conflict_and_contractual_milestone_from_preview() {
    let view = repo_file("botui/ui/suite/project/project-simulation-view.js");
    let simulation = repo_file("botui/ui/suite/project/project-simulation.js");
    let css = repo_file("botui/ui/suite/project/project-simulation.css");

    assert_contains(&view, "project-load-conflict", "conflict line key");
    assert_contains(&view, "resource: row.resource_name, date: row.date, capacity: hours(row.capacity),", "conflict names engineer, date and capacity");
    assert_contains(&view, "allocated: hours(row.allocated), excess: hours(row.overload), tasks: tasks", "conflict shows allocated, excess and all contributing tasks");
    assert_contains(&view, "(model && model.rows ? model.rows : []).filter", "renders all overloaded rows");
    assert_contains(&view, "project-load-milestone", "milestone impact line");
    assert_contains(&view, "esc(before.name || before.id || '—')", "milestone name shown");
    assert_contains(&view, "esc(after.date || '—')", "milestone after date shown");
    assert_contains(&view, "milestone_id: root.currentContractualMilestoneId", "contractual milestone id forwarded to preview");
    assert_contains(&simulation, "assignments.forEach(function (assignment, index) {", "simulation uses real assignment rows");
    assert_contains(&simulation, "bucketAllocations(allocations)", "simulation aggregates all task assignments");
    assert_missing(&simulation, "slice(0, 40)", "simulation never truncates assignments");
    assert_contains(&css, "min-height: 44px", "control floor preserved");
}

#[test]
fn every_locale_catalog_localizes_the_incomplete_resource_load_copy() {
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let path = format!("botlib/locales/{locale}/ui-apps-runtime.ftl");
        let catalog = repo_file(&path);
        for key in [
            "project-load-conflict =",
            "project-load-incomplete =",
            "project-load-last-good =",
            "project-load-title =",
            "project-load-hint =",
        ] {
            assert_contains(&catalog, key, &path);
        }
        for placeholder in ["{ $resource }", "{ $date }", "{ $capacity }", "{ $allocated }", "{ $excess }", "{ $tasks }"] {
            assert_contains(&catalog, placeholder, &path);
        }
    }
    let en = repo_file("botlib/locales/en/ui-apps-runtime.ftl");
    let pt = repo_file("botlib/locales/pt-BR/ui-apps-runtime.ftl");
    assert_contains(&en, "project-load-hint = Temporary preview — nothing is saved", "English hint preserved");
    assert_contains(&pt, "project-load-hint = Prévia temporária — nada é salvo", "pt-BR hint preserved");
}
