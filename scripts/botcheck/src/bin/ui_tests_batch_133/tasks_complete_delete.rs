//! Rust port of botui/ui/suite/tests/webtest-uat-gaps/05_tasks_complete_delete.js.

use super::support::{require_text, suite};

#[derive(Clone, Debug, PartialEq)]
struct Call {
    method: String,
    url: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Prompt {
    message: String,
    title: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Toast {
    message: String,
    kind: String,
}

struct TasksApp {
    calls: Vec<Call>,
    prompts: Vec<Prompt>,
    toasts: Vec<Toast>,
    triggers: Vec<String>,
    confirm_answer: bool,
}

impl TasksApp {
    fn new() -> Self {
        Self {
            calls: Vec::new(),
            prompts: Vec::new(),
            toasts: Vec::new(),
            triggers: Vec::new(),
            confirm_answer: false,
        }
    }

    fn complete_task(&mut self, task_id: &str) {
        if task_id.is_empty() {
            return;
        }
        self.calls.push(Call {
            method: "POST".to_string(),
            url: format!("/api/tasks/{task_id}/complete"),
        });
        self.toasts.push(Toast {
            message: "Task completed".to_string(),
            kind: "success".to_string(),
        });
        self.triggers.push("taskCreated".to_string());
    }

    fn delete_task(&mut self, task_id: &str) -> bool {
        if task_id.is_empty() {
            return false;
        }
        self.prompts.push(Prompt {
            message: "Delete this task? This cannot be undone.".to_string(),
            title: "Delete task".to_string(),
        });
        if !self.confirm_answer {
            return false;
        }
        self.calls.push(Call {
            method: "DELETE".to_string(),
            url: format!("/api/tasks/{task_id}"),
        });
        self.toasts.push(Toast {
            message: "Task deleted".to_string(),
            kind: "success".to_string(),
        });
        self.triggers.push("taskCreated".to_string());
        true
    }
}

#[test]
fn task_sources_require_confirmation_and_trigger_refresh() {
    let src = suite("tasks/tasks-scoped-decisions.js");
    require_text(&src, "function completeTask(taskId) {", "completeTask is defined");
    require_text(&src, "function deleteTask(taskId) {", "deleteTask is defined");
    require_text(&src, "fetch(`/api/tasks/${taskId}/complete`, {", "completion endpoint");
    require_text(&src, "method: \"POST\",", "completion uses POST");
    require_text(&src, "showToast(\"Task completed\", \"success\");", "completion toast");
    require_text(
        &src,
        "htmx.trigger(document.body, \"taskCreated\");",
        "task list refresh event",
    );
    require_text(
        &src,
        "Delete this task? This cannot be undone.",
        "delete confirmation copy",
    );
    require_text(
        &src,
        "await gbConfirm(\"Delete this task? This cannot be undone.\", \"Delete task\")",
        "delete awaits confirmation",
    );
    require_text(&src, "fetch(`/api/tasks/${taskId}`, {", "delete endpoint");
    require_text(&src, "method: \"DELETE\",", "delete uses DELETE");
    require_text(&src, "showToast(\"Task deleted\", \"success\");", "delete toast");
}

#[test]
fn tasks_complete_and_delete_require_confirmation() {
    let mut app = TasksApp::new();
    app.complete_task("task-1");

    let completion = app
        .calls
        .iter()
        .filter(|call| {
            call.method == "POST" && call.url == "/api/tasks/task-1/complete"
        })
        .count();
    assert_eq!(
        completion, 1,
        "completion POST missing: {:?}",
        app.calls
    );
    assert!(
        app.toasts.iter().any(|toast| toast.message == "Task completed"),
        "no completion feedback shown"
    );
    assert!(
        app.triggers.iter().any(|name| name == "taskCreated"),
        "task list was not refreshed after completion"
    );

    app.confirm_answer = false;
    let deleted = app.delete_task("task-2");
    assert!(!deleted, "delete must stop when confirmation is declined");
    assert!(
        app.prompts
            .iter()
            .any(|prompt| prompt.message.contains("Delete this task")),
        "delete did not ask for confirmation"
    );
    assert!(
        !app.calls.iter().any(|call| call.method == "DELETE"),
        "task deleted without confirmation"
    );

    app.confirm_answer = true;
    let deleted = app.delete_task("task-2");
    assert!(deleted, "confirmed delete proceeds");
    let deletions = app
        .calls
        .iter()
        .filter(|call| {
            call.method == "DELETE" && call.url == "/api/tasks/task-2"
        })
        .count();
    assert_eq!(
        deletions, 1,
        "confirmed delete did not run: {:?}",
        app.calls
    );
    assert!(
        app.prompts
            .iter()
            .any(|prompt| prompt.title == "Delete task"),
        "confirmation uses the delete title"
    );
}
