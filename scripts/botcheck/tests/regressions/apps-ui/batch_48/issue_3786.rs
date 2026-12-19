use super::project_fixture::{load_once, tasks_for, ProjectState, TasksResult, VIEW_IDS};
use super::support::{require_file, require_match, require_text, suite};

fn shipped_contracts() {
    for file in [
        "botui/ui/suite/project/project-gantt.js",
        "botui/ui/suite/project/project-state_a.js",
        "botui/ui/suite/project/project-state_b.js",
        "botui/ui/suite/project/project-import.js",
        "botui/ui/suite/project/project-status-panel.js",
    ] {
        require_file(file);
    }
    let state = suite("project/project-state_a.js");
    require_text(&state, "function projectIsLoaded()", "loaded predicate");
    require_text(&state, "currentTasksLoaded &&", "loaded requires task list");
    require_text(&state, "function taskLoadErrorMarkup(projectId, messageKey, fallback)", "error markup helper");
    require_text(&state, "class=\"task-load-error\" role=\"alert\"", "error markup is alert");
    require_text(&state, "onclick=\"retryProjectTasks(", "retry button inline handler");
    require_text(&state, " + id + ", "retry handler carries the project id");
    require_text(&state, "projectT('action-retry', 'Retry')", "retry label");
    require_text(&state, "function showTaskLoadError(project, projectId, generation, messageKey, fallback)", "shared error state");
    require_text(&state, "currentTasksLoaded = false;", "error clears task loaded flag");
    require_text(&state, "setProjectActionsEnabled(false);", "error disables actions");
    require_text(&state, "renderProjectHeader(project || null, []);", "error stages header only");
    require_text(&state, "renderResourceView();", "resources stay separate");
    require_text(&state, "function retryProjectTasks(projectId)", "retry entry point");
    require_text(&state, "return loadProjectData(currentProjectId);", "retry reloads same selection");
    require_text(&state, "const generation = ++projectLoadGeneration;", "load generation");
    require_text(&state, "const tasksResp = await fetch(`/api/projects/${projectId}/tasks`);", "required task read");
    require_text(&state, "if (!tasksResp.ok) {", "503 handling");
    require_text(&state, "catch (invalidJson)", "invalid JSON handling");
    require_text(&state, "if (!Array.isArray(tasks))", "non-array handling");
    require_text(&state, "if (generation !== projectLoadGeneration) return;", "late response guard");
    require_text(&state, "Resources are optional and must not turn into a task-load failure.", "resource read stays optional");
    require_text(&state, "projectT('project-empty-tasks', 'No tasks in this project')", "empty Gantt message");
    require_text(&state, "projectT('project-empty-tasks-found', 'No tasks found')", "empty list message");
    require_text(&state, "projectT('project-empty-tasks-short', 'No tasks')", "empty board message");
    require_text(&state, "const pct = Math.round((completed / tasks.length) * 100);", "progress percentage");
    require_text(&state, "projectT('project-resources-empty', 'No resources assigned to this project')", "empty resources message");
    require_match(&state, r"if \(projectId != null && String\(projectId\) !== String\(currentProjectId\)\) return;", "retry ignores another selection");
    let gantt = suite("project/project-gantt.js");
    require_text(&gantt, "function renderGantt(tasks, zoom)", "Gantt renderer exists");
}

#[test]
fn issue_3786_empty_200_response_is_a_valid_first_use_plan() {
    shipped_contracts();
    let mut state = ProjectState::new();
    load_once(&mut state, "p", TasksResult::Ok(Vec::new()));
    let table = state.view("gantt-table-body");
    assert!(table.contains("No tasks in this project"), "{table}");
    assert!(state.error_in("gantt-table-body").is_none(), "no error in Gantt");
    assert!(state.project_is_loaded(), "loaded");
    assert!(state.add_enabled, "Add task enabled");
    assert!(state.export_enabled, "Export enabled");
    assert_eq!(state.header_name, "Plan p");
}

#[test]
fn issue_3786_failed_task_reads_show_retryable_errors_never_empty_plan() {
    shipped_contracts();
    let cases = [
        ("503 task response", TasksResult::Status(503)),
        ("offline task request", TasksResult::Offline),
        ("invalid task JSON", TasksResult::InvalidJson),
        ("non-array task payload", TasksResult::NonArray),
    ];
    for (label, result) in cases {
        let mut state = ProjectState::new();
        load_once(&mut state, "p", result);
        for id in VIEW_IDS {
            let error = state.error_in(id);
            assert!(error.is_some(), "{label}: error state in {id}");
            let error_text = error.unwrap_or_default();
            assert!(
                error_text.contains("Could not load this project"),
                "{label}: {id}: {error_text}"
            );
            assert!(error_text.contains("Retry"), "{label}: {id} offers Retry");
        }
        assert!(
            !state.view("gantt-table-body").contains("No tasks in this project"),
            "{label}: no empty claim in Gantt"
        );
        assert!(
            !state.view("list-container").contains("No tasks found"),
            "{label}: no empty list"
        );
        assert!(
            !state.view("timeline-container").contains("No tasks in this project"),
            "{label}: no empty timeline"
        );
        assert!(
            !state.view("board-tasks-not-started").contains("No tasks"),
            "{label}: no empty board"
        );
        assert_eq!(state.header_name, "Plan p", "{label}: staged header name");
        assert!(!state.add_enabled, "{label}: Add task disabled");
        assert!(!state.export_enabled, "{label}: Export disabled");
        assert!(!state.project_is_loaded(), "{label}: not loaded");
        assert!(state.current_project_data.is_none(), "{label}: project not committed");
        assert!(!state.current_tasks_loaded, "{label}: tasks not committed");

        let error = state.error_in("gantt-table-body").unwrap_or_default();
        assert!(
            error.contains("onclick=\"retryProjectTasks('p')\""),
            "{label}: retry button targets p"
        );
        assert!(
            !state.resource_body.contains("task-load-error"),
            "{label}: resource view is not a task error"
        );
        assert!(
            state.resource_body.contains("No resources"),
            "{label}: resource view shows its own empty state"
        );
    }
}

#[test]
fn issue_3786_retry_reloads_same_selection_and_restores_every_view() {
    shipped_contracts();
    let mut state = ProjectState::new();
    load_once(&mut state, "p", TasksResult::Status(503));
    assert!(state.error_in("gantt-table-body").is_some(), "failure first");
    let retried = state.retry_project_tasks("p", TasksResult::Ok(tasks_for("p")));
    assert!(retried, "retry starts a reload");
    assert_eq!(state.task_calls, 2, "retried the task read once");
    assert!(state.project_is_loaded(), "loaded after retry");
    assert_eq!(state.current_tasks.len(), 2, "both tasks");
    for id in VIEW_IDS {
        assert!(state.error_in(id).is_none(), "error cleared in {id}");
    }
    assert!(state.view("gantt-table-body").contains("p Design"), "Gantt rows");
    assert!(state.view("list-container").contains("p Design"), "List rows");
    assert!(state.view("timeline-container").contains("p Design"), "Timeline rows");
    assert!(
        state.view("board-tasks-in-progress").contains("p Design"),
        "Board rows"
    );
    assert!(state.add_enabled, "Add task restored");
    assert!(state.export_enabled, "Export restored");
    assert_eq!(state.header_name, "Plan p");
    assert_eq!(state.progress, "50%", "progress reflects both rows");
}

#[test]
fn issue_3786_late_response_for_a_never_paints_over_selected_b() {
    shipped_contracts();
    let mut state = ProjectState::new();
    let generation_a = state.begin_load("a");
    let generation_b = state.begin_load("b");
    state.complete_load(generation_b, "b", TasksResult::Ok(tasks_for("b")));
    assert_eq!(state.current_project_id.as_deref(), Some("b"), "B stays selected");
    assert_eq!(
        state.current_project_data.as_ref().map(|data| data.id.as_str()),
        Some("b")
    );
    assert!(state.view("gantt-table-body").contains("b Design"), "B rows painted");

    state.complete_load(generation_a, "a", TasksResult::Ok(tasks_for("a")));
    assert_eq!(state.current_project_id.as_deref(), Some("b"), "B still selected");
    assert!(
        !state.view("gantt-table-body").contains("a Design"),
        "no A paint"
    );
    assert!(state.view("gantt-table-body").contains("b Design"), "B rows kept");
    assert_eq!(state.current_tasks.len(), 2);
    assert_eq!(state.current_tasks[0].id, "b-t1");
}
