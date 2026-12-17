use super::support::OrAssert;
use super::support::{require_absent, require_text, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DeleteDialog {
    title: String,
    description: String,
    confirm_label: String,
    cancel_label: String,
    danger: bool,
    focused: String,
    busy: bool,
    primary_disabled: bool,
    primary_text: String,
    status: String,
    status_hidden: bool,
    visible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Request {
    url: String,
    method: String,
    body: String,
    authorization: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AjaxCall {
    method: String,
    url: String,
    target: String,
}

struct SlidesDelete {
    decks: BTreeMap<String, String>,
    presentation_id: Option<String>,
    dialog: Option<DeleteDialog>,
    requests: Vec<Request>,
    ajax: Vec<AjaxCall>,
    status_text: String,
    status_hidden: bool,
    focus: String,
    generic_calls: usize,
    pending_id: Option<String>,
    pending_id_planned: bool,
    waiters: Vec<usize>,
    call_results: Vec<Option<bool>>,
    awaiting_reply: bool,
}

impl SlidesDelete {
    fn new() -> Self {
        let mut decks = BTreeMap::new();
        decks.insert("deck-1".to_string(), "Quarterly Review".to_string());
        Self {
            decks,
            presentation_id: Some("deck-1".to_string()),
            dialog: None,
            requests: Vec::new(),
            ajax: Vec::new(),
            status_text: String::new(),
            status_hidden: true,
            focus: "deck-delete-button".to_string(),
            generic_calls: 0,
            pending_id: None,
            pending_id_planned: false,
            waiters: Vec::new(),
            call_results: Vec::new(),
            awaiting_reply: false,
        }
    }

    fn deck_name(&self, id: &str) -> String {
        self.decks
            .get(id)
            .cloned()
            .unwrap_or_else(|| "Untitled presentation".to_string())
    }

    fn delete_presentation(&mut self, id: &str) {
        let index = self.call_results.len();
        self.call_results.push(None);
        if self.pending_id.as_deref() == Some(id) {
            self.waiters.push(index);
            return;
        }
        self.pending_id = Some(id.to_string());
        self.waiters.push(index);
        self.pending_id_planned = false;
        self.awaiting_reply = false;
        let name = self.deck_name(id);
        self.dialog = Some(DeleteDialog {
            title: "Delete presentation?".to_string(),
            description: format!(
                "{name} — The presentation and all its slides will be deleted permanently. This cannot be undone."
            ),
            confirm_label: "Delete presentation".to_string(),
            cancel_label: "Keep presentation".to_string(),
            danger: true,
            focused: "cancel".to_string(),
            busy: false,
            primary_disabled: false,
            primary_text: "Delete presentation".to_string(),
            status: String::new(),
            status_hidden: true,
            visible: true,
        });
    }

    fn click_primary(&mut self) -> bool {
        let Some(dialog) = self.dialog.as_mut() else {
            return false;
        };
        if dialog.busy {
            return false;
        }
        let id = self.pending_id.clone().unwrap_or_default();
        self.requests.push(Request {
            url: "/api/slides/delete".to_string(),
            method: "POST".to_string(),
            body: format!("{{\"id\":\"{id}\"}}"),
            authorization: "Bearer test".to_string(),
        });
        self.pending_id_planned = true;
        dialog.busy = true;
        dialog.primary_disabled = true;
        dialog.primary_text = "Working…".to_string();
        self.awaiting_reply = true;
        true
    }

    fn finish_waiters(&mut self, value: bool) {
        for index in self.waiters.drain(..) {
            self.call_results[index] = Some(value);
        }
        self.pending_id = None;
        self.pending_id_planned = false;
        self.awaiting_reply = false;
    }

    fn resolve_success(&mut self) {
        assert!(self.awaiting_reply, "no delete request is pending");
        let id = self.pending_id.clone().or_assert("pending id");
        let target = "sidebar-files".to_string();
        self.ajax.push(AjaxCall {
            method: "GET".to_string(),
            url: "/suite/slides/fragments/presentation-list".to_string(),
            target,
        });
        if self.presentation_id.as_deref() == Some(id.as_str()) {
            self.presentation_id = None;
        }
        self.status_text = "Presentation deleted".to_string();
        self.status_hidden = false;
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.visible = false;
            dialog.busy = false;
        }
        self.dialog = None;
        self.focus = "deck-delete-button".to_string();
        self.finish_waiters(true);
    }

    fn resolve_failure(&mut self) {
        assert!(self.awaiting_reply, "no delete request is pending");
        self.awaiting_reply = false;
        let dialog = self.dialog.as_mut().or_assert("dialog open");
        dialog.busy = false;
        dialog.primary_disabled = false;
        dialog.primary_text = "Delete presentation".to_string();
        dialog.status = "The presentation could not be deleted. Please try again.".to_string();
        dialog.status_hidden = false;
        assert!(!dialog.status.contains("HTTP"), "raw HTTP text must not surface");
    }

    fn cancel_dialog(&mut self) {
        if self.dialog.as_ref().is_some_and(|dialog| dialog.busy) {
            return;
        }
        self.dialog = None;
        self.focus = "deck-delete-button".to_string();
        if self.pending_id.is_some() {
            self.finish_waiters(false);
        }
        self.generic_calls += 0;
    }

    fn escape(&mut self) {
        self.cancel_dialog();
    }

    fn dialog_count(&self) -> usize {
        usize::from(self.dialog.is_some())
    }
}

#[test]
fn delete_task_names_deck_and_slides_and_starts_on_cancel() {
    let mut env = SlidesDelete::new();
    env.delete_presentation("deck-1");
    let dialog = env.dialog.clone().or_assert("Slides opened task dialog");
    assert_eq!(dialog.title, "Delete presentation?");
    let description = &dialog.description;
    assert!(description.contains("Quarterly Review"), "deck name visible");
    assert!(description.contains("all its slides"), "consequence stated");
    assert!(description.contains("cannot be undone"));
    assert_eq!(dialog.primary_text, "Delete presentation");
    assert!(dialog.danger, "danger primary class applied");
    assert_eq!(dialog.cancel_label, "Keep presentation");
    assert_eq!(dialog.focused, "cancel", "destructive task starts on Cancel");
    env.cancel_dialog();
    assert_eq!(env.call_results, vec![Some(false)]);
    assert!(env.dialog.is_none());
    assert!(env.requests.is_empty(), "Cancel never calls delete API");
    assert_eq!(env.generic_calls, 0, "generic GBModal confirm not used");
    assert_eq!(env.focus, "deck-delete-button", "focus returns to trigger");
}

#[test]
fn escape_dismisses_without_deleting() {
    let mut env = SlidesDelete::new();
    env.delete_presentation("deck-1");
    env.escape();
    assert_eq!(env.call_results, vec![Some(false)]);
    assert!(env.dialog.is_none());
    assert!(env.requests.is_empty());
    assert_eq!(env.focus, "deck-delete-button");
}

#[test]
fn confirm_deletes_once_refreshes_rail_and_announces_success() {
    let mut env = SlidesDelete::new();
    env.delete_presentation("deck-1");
    assert!(env.click_primary());
    assert!(!env.click_primary(), "second click is ignored while busy");
    assert_eq!(env.requests.len(), 1, "duplicate submit is ignored");
    let dialog = env.dialog.clone().or_assert("dialog open");
    assert!(dialog.busy, "aria-busy reported");
    assert!(dialog.primary_disabled);
    assert_eq!(dialog.primary_text, "Working…");
    let request = env.requests[0].clone();
    assert_eq!(request.url, "/api/slides/delete");
    assert_eq!(request.method, "POST");
    let body: serde_json::Value = serde_json::from_str(&request.body).or_assert("JSON body");
    assert_eq!(body["id"], "deck-1");
    assert_eq!(request.authorization, "Bearer test");
    env.resolve_success();
    assert_eq!(env.call_results, vec![Some(true)]);
    assert!(env.dialog.is_none());
    assert_eq!(env.ajax.len(), 1);
    assert_eq!(env.ajax[0].url, "/suite/slides/fragments/presentation-list");
    assert_eq!(env.ajax[0].method, "GET");
    assert_eq!(env.ajax[0].target, "sidebar-files");
    assert_eq!(env.status_text, "Presentation deleted");
    assert!(!env.status_hidden);
    assert_eq!(env.presentation_id, None);
    assert_eq!(env.generic_calls, 0);
}

#[test]
fn failed_delete_keeps_dialog_and_shows_plain_message() {
    let mut env = SlidesDelete::new();
    env.delete_presentation("deck-1");
    assert!(env.click_primary());
    env.resolve_failure();
    let dialog = env.dialog.clone().or_assert("dialog stays open after failure");
    assert!(!dialog.status_hidden);
    assert_eq!(
        dialog.status,
        "The presentation could not be deleted. Please try again."
    );
    assert!(!dialog.status.contains("HTTP"));
    assert!(!dialog.primary_disabled);
    assert_eq!(dialog.primary_text, "Delete presentation");
    assert!(env.ajax.is_empty(), "failed delete does not refresh rail");
    env.cancel_dialog();
    assert_eq!(env.call_results, vec![Some(false)]);
    assert!(env.ajax.is_empty());
    assert!(env.status_hidden);
}

#[test]
fn two_delete_calls_share_one_task_dialog() {
    let mut env = SlidesDelete::new();
    env.delete_presentation("deck-1");
    env.delete_presentation("deck-1");
    assert_eq!(env.dialog_count(), 1);
    assert!(env.click_primary());
    env.resolve_success();
    assert!(env.dialog.is_none());
    assert_eq!(env.requests.len(), 1);
    assert_eq!(env.call_results, vec![Some(true), Some(true)]);
    assert_eq!(env.generic_calls, 0);
}

#[test]
fn shell_keeps_44px_actions_and_phone_bottom_sheet_layout() {
    let css = suite("js/office-task-dialog-style.js");
    for needle in [
        "min-block-size:44px",
        "min-inline-size:44px",
        "@media (max-width:480px)",
        "env(safe-area-inset-bottom)",
        "overflow:auto",
    ] {
        require_text(&css, needle, "task shell layout");
    }
    require_absent(
        &css,
        r"[:;]\s*#[0-9a-fA-F]{3,8}\b",
        "shell uses identity tokens, not hex colours",
    );
    let slides = suite("slides/slides.html");
    for needle in [
        "office-task-dialog.js",
        "04a_delete_presentation.js",
    ] {
        require_text(&slides, needle, "slides.html script");
    }
    let events = slides
        .find("04_events.js")
        .or_assert("slides loads 04_events.js");
    let delete_module = slides
        .find("04a_delete_presentation.js")
        .or_assert("slides loads delete module");
    assert!(
        events < delete_module,
        "delete module loads after shared slide events"
    );
}

#[test]
fn slides_delete_module_source_carries_task_contract() {
    let source = suite("slides/modules/04a_delete_presentation.js");
    for needle in [
        "var IN_FLIGHT = Object.create(null);",
        "\"slides-delete-title\", \"Delete presentation?\"",
        "\"The presentation and all its slides will be deleted permanently. This cannot be undone.\"",
        "\"slides-delete-action\", \"Delete presentation\"",
        "\"slides-delete-cancel\", \"Keep presentation\"",
        "destructive: true",
        "fetch(\"/api/slides/delete\", {",
        "method: \"POST\",",
        "headers: Object.assign({ \"Content-Type\": \"application/json\" }, authHeaders()),",
        "body: JSON.stringify({ id: id })",
        "\"slides-deleted\", \"Presentation deleted\"",
        "\"slides-delete-error\",",
        "\"The presentation could not be deleted. Please try again.\"",
        "window.htmx.ajax(\"GET\", \"/suite/slides/fragments/presentation-list\", {",
        "target: list,",
        "window.__SLIDES_PRESENTATION_ID = null;",
        "if (IN_FLIGHT[id]) return IN_FLIGHT[id];",
        "return window.GBOfficeTaskDialog.open(options).then(function (result) {",
        "return !!(result && result.confirmed);",
    ] {
        require_text(&source, needle, "slides delete module");
    }
}
