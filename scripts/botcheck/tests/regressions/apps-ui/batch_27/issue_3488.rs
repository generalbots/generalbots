//! Port of `botui/ui/suite/tests/issue_3488_offline.js` (#3488).

#[cfg(test)]
mod tests {
    use crate::batch_27::batch::compile_regex;
    use crate::batch_27::batch::read_repo;
    use crate::batch_27::batch::timeline_model::{collect_steps, first_blocked, is_blocked, snapshot};
    use serde_json::json;

    fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
        let Some(start_at) = source.find(start) else {
            return "";
        };
        let rest = &source[start_at + start.len()..];
        match rest.find(end) {
            Some(end_at) => &rest[..end_at],
            None => rest,
        }
    }

    #[test]
    fn tasks_source_contract() {
        let html = read_repo("botui/ui/suite/tasks/tasks.html");
        let data = read_repo("botui/ui/suite/tasks/tasks-step-timeline-data.js");
        let timeline = read_repo("botui/ui/suite/tasks/tasks-step-timeline.js");
        let css = read_repo("botui/ui/suite/tasks/tasks-step-timeline.css");

        assert!(html.contains("id=\"task-detail-content\""));
        assert!(timeline.contains("document.getElementById(\"task-detail-content\")"));
        assert!(timeline.contains("empty.style.display = \"none\""));
        assert!(html.contains("task-detail-content"));
        assert!(!compile_regex(r"position:\s*fixed").is_match(&css));
        assert!(timeline.contains("gb-task-inspector") && timeline.contains("Close inspector"));

        assert!(timeline.contains("<details class=\"gb-step-done\">"));
        assert!(timeline.contains("Completed steps ({count})"));
        assert!(timeline.contains("function render(task, manifest)"));
        assert!(timeline.contains("D.firstBlocked"));
        assert!(timeline.contains("Reason"));
        assert!(timeline.contains("Dependencies"));
        assert!(timeline.contains("Next allowed action"));
        assert!(timeline.contains("gb-step-blocked-name"));
        assert!(timeline.contains("gb-step-blocked-actions"));
        assert!(data.contains("function firstBlocked") && data.contains("isBlocked"));
        assert!(timeline.contains("What is blocking this step?"));

        assert!(timeline.contains("data-gb-step-preview"));
        assert!(timeline.contains("renderPreview(blocked)"));
        assert!(timeline.contains("Preview change"));
        assert!(timeline.contains("This re-runs the task"));
        assert!(
            timeline.contains("A single-step retry is not available")
                || timeline.contains("tasks-step-targeted-unsupported")
        );
        assert!(timeline.contains("if (STATE.inFlight[taskId])"));
        assert!(timeline.contains("A retry is already running for this step"));
        assert!(timeline.contains("STATE.inFlight[taskId] = true"));
        assert!(timeline.contains("STATE.inFlight[taskId] = false"));

        assert!(timeline.contains("function stale()"));
        assert!(timeline.contains("This step changed since you opened it"));
        assert!(timeline.contains("D.snapshot(STATE.manifest, blocked)"));
        assert!(timeline.contains("D.snapshot(fresh, blockedNow) !== expected"));
        assert!(timeline.contains("stale();"));
        assert!(timeline.contains("load(taskId)"));
        assert!(timeline.contains("sessionStorage.setItem(SELECTION_KEY"));
        assert!(timeline.contains("restoreSelection"));
        assert!(timeline.contains("details.open = true"));
        assert!(timeline.contains("scrollIntoView"));
        assert!(timeline.contains("aria-label") && timeline.contains("role=\"alert\""));

        assert!(html.contains("/suite/js/entity-chat.js"));
        assert!(html.contains("/suite/css/entity-chat.css"));
        assert!(timeline.contains("GBEntityChat.handoff(\"tasks\""));
        assert!(timeline.contains("\"Task {task}, step {step}\""));
        let chat_section = between(&timeline, "function askBlocking", "function onClick");
        assert!(!compile_regex(r"payload|console\.|logs?\b|manifest\.items")
            .is_match(chat_section));
        assert!(timeline.contains("gb-chat-return-context"));
        assert!(timeline.contains("app: \"tasks\""));
        assert!(timeline.contains("params: { task: taskId, step: stepId"));
        assert!(timeline.contains("checkAccess: function () { return Boolean(currentTaskId()); }"));
        assert!(!compile_regex(r"sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(")
            .is_match(&timeline));
        assert!(html.contains("tasks-step-timeline.js"));
        assert!(css.contains(".gb-step"));
        let combined = format!("{timeline}{data}");
        assert!(!compile_regex(r"(^|[^.\w$])alert\s*\(")
            .is_match(&combined));
        assert!(timeline.contains("tabindex=\"0\"") && timeline.contains("data-step-id"));
        assert!(timeline.contains("aria-label") && timeline.contains("role=\"status\""));
    }

    #[test]
    fn pure_step_model_runtime() {
        assert!(is_blocked("blocked"));
        assert!(is_blocked("failed"));
        assert!(is_blocked("awaiting"));
        let manifest = json!({
            "items": [{
                "name": "Run",
                "steps": [
                    {"name": "one", "status": "done"},
                    {"name": "two", "status": "blocked", "detail": "Needs approval", "depends_on": ["one"]},
                    {"name": "three", "status": "pending"}
                ]
            }]
        });
        let steps = collect_steps(&manifest);
        let task = json!({"status": "blocked"});
        let blocked = match first_blocked(&steps, Some(&task), None) {
            Some(blocked) => blocked,
            None => {
                assert!(false, "blocked step");
                return;
            }
        };
        assert_eq!(blocked.name, "two");
        assert_eq!(blocked.detail, "Needs approval");
        assert_eq!(blocked.deps.first().map(String::as_str), Some("one"));
        let snap = snapshot(&json!({"status": "running", "completed_steps": 1}), Some(&blocked));
        assert_ne!(
            snapshot(&json!({"status": "running", "completed_steps": 2}), Some(&blocked)),
            snap
        );
    }
}
