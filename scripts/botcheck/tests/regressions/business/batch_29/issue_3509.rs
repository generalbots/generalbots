use super::common::*;

#[test]
fn issue_3509_projects_list_status_panel_and_chat_contract() {
    let html = read("botui/ui/suite/project/project.html");
    let list = read("botui/ui/suite/project/project-import.js");
    let panel = read("botui/ui/suite/project/project-status-panel.js");
    let css = read("botui/ui/suite/project/project-status-panel.css");

    check(
        html.contains(r#"id="project-search""#)
            && html.contains(r#"oninput="loadProjectList(this.value)""#),
        "the project list has a live search field",
    );
    check(
        html.contains(r#"id="project-list""#) && html.contains(r#"id="project-name""#),
        "the selected project opens beside the list",
    );
    check(
        list.contains("async function loadProjectList(query)") && list.contains("/api/projects?q="),
        "the search query is sent to the project list endpoint",
    );
    check(
        list.contains("encodeURIComponent(query)"),
        "the search value is encoded",
    );
    check(
        !regex_match(
            r#"getElementById\(["']project-search["']\)\.value\s*=\s*["']{2}"#,
            &list,
        ),
        "opening a project does not clear the filter field",
    );
    check(
        panel.contains("window.currentProjectId") && panel.contains("window.currentTasks"),
        "the panel reads the same selected project and task data",
    );

    check(
        panel.contains("function nextMilestone(projectTasks)")
            && panel.contains("\"Next milestone\""),
        "the status panel names the next milestone",
    );
    check(
        panel.contains("function blockers(projectTasks)") && panel.contains("blockedBy"),
        "the status panel lists blocking predecessors",
    );
    check(
        panel.contains("Linked tasks") && panel.contains("dependencies(task).length"),
        "linked tasks are grouped in the same panel",
    );
    check(
        panel.contains(r#"class="project-status-grid""#) || css.contains(".project-status-grid"),
        "the three status groups share one grid",
    );
    check(
        panel.contains("function taskButton(task, kind)")
            && panel.contains("data-project-task"),
        "milestone, tasks and blockers link back to the task editor",
    );
    check(
        panel.contains("window.showTaskDetail"),
        "a status-panel task opens its detail",
    );
    check(
        panel.contains("isOpen") && panel.contains("percent_complete"),
        "open tasks are recognised by progress and status",
    );

    check(
        panel.contains("function previewComplete()") || panel.contains("project-complete-preview"),
        "marking a project complete opens a preview first",
    );
    check(
        panel.contains("Open tasks before completing") && panel.contains("open.map(function (task)"),
        "the preview lists the tasks that are still open",
    );
    check(
        panel.contains("data-complete-apply") && panel.contains("data-complete-cancel"),
        "the preview requires Apply or Cancel",
    );
    check(
        panel.contains("writeStatus(\"completed\")"),
        "the write happens only after acknowledgement",
    );
    check(
        panel.contains("host.querySelectorAll(\"[data-project-task]\")")
            && panel.contains("showTaskDetail"),
        "open tasks in the preview link back to their records",
    );

    check(
        panel.contains("function writeStatus(status)")
            && panel.contains(
                "The status change was rejected: {error}. The project and its tasks are unchanged.",
            ),
        "a rejected status change keeps the project and children unchanged",
    );
    check(
        panel.contains("window.loadProjectData(id)")
            || panel.contains("return window.loadProjectData(id)"),
        "a successful change reloads the saved project",
    );
    check(
        panel.contains("Status saved. Reloading the project")
            && find_pos(&panel, "writeStatus") < find_pos(&panel, "loadProjectData"),
        "the saved state comes from the reload, not an optimistic banner",
    );

    check(
        html.contains("/suite/js/entity-chat.js"),
        "Projects uses the shared Chat surface",
    );
    check(
        panel.contains("chat.handoff(")
            && panel.contains("\"Summarize the blockers for this milestone\""),
        "the requested blocker question is offered",
    );
    check(
        panel.contains("Project {project} \u{b7} milestone {milestone}"),
        "the context carries only the selected project and milestone",
    );
    check(
        panel.contains("Use only this project and its tasks"),
        "the question keeps unrelated projects out of scope",
    );
    check(
        panel.contains("checkAccess: function ()") && panel.contains("project-blockers-stale"),
        "access is rechecked before the draft is staged",
    );
    check(
        !regex_match(r"sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(", &panel),
        "the handoff never sends automatically",
    );
    let blocker_chat = after(&panel, "function openBlockerChat");
    check(
        !regex_match(r"tasks\(\)\.map\(|allProjects|otherProjects", blocker_chat),
        "no unrelated project data is attached",
    );

    check(
        !regex_match(r"(^|[^.\w$])alert\s*\(", &format!("{panel}{list}")),
        "Projects does not call the native alert()",
    );
    check(
        panel.contains(r#"role="alert""#) || panel.contains(r#"role="status""#),
        "rejections and previews are announced inline",
    );
    check(
        panel.contains(r#"button.type = "button""#) || regex_match(r#"<button type="button""#, &panel),
        "status-panel tasks are real buttons, usable by touch",
    );
    let modals = read("botui/ui/suite/project/project-modals.css");
    check(
        css.contains(".project-status-grid") && modals.contains("@media (max-width: 768px)"),
        "the status panel and modals have narrow-window rules",
    );
    check(
        html.contains("project-status-panel.js"),
        "the status panel module is loaded",
    );
}
