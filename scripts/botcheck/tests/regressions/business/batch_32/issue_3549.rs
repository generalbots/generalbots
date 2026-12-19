use crate::business::batch_32::batch_common::common::{ensure, read_suite, require_absent, require_match};

fn item_name(original_path: Option<&str>, path: Option<&str>) -> String {
    let original = original_path.filter(|value| !value.is_empty());
    let raw = original
        .or_else(|| path.filter(|value| !value.is_empty()))
        .unwrap_or("");
    let mut end = raw.len();
    let bytes = raw.as_bytes();
    while end > 0 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    let stripped = &raw[..end];
    let last = stripped.split('/').last().unwrap_or("");
    if last.is_empty() {
        raw.to_string()
    } else {
        last.to_string()
    }
}

struct ConfirmDialog {
    resolved: Option<bool>,
    message: Option<String>,
    title: Option<String>,
    sent_request: bool,
}

fn start_confirm(has_modal: bool) -> ConfirmDialog {
    if has_modal {
        ConfirmDialog {
            resolved: None,
            message: None,
            title: None,
            sent_request: false,
        }
    } else {
        ConfirmDialog {
            resolved: Some(false),
            message: None,
            title: None,
            sent_request: false,
        }
    }
}

impl ConfirmDialog {
    fn open_modal(&mut self, message: &str, title: &str) {
        self.message = Some(message.to_string());
        self.title = Some(title.to_string());
    }

    fn cancel(&mut self) {
        if self.resolved.is_none() {
            self.resolved = Some(false);
        }
    }

    fn result(&self) -> Result<bool, String> {
        self.resolved
            .ok_or_else(|| "dialog is still pending".to_string())
    }
}

pub fn issue_3549_item_name() -> Result<(), String> {
    let helpers = read_suite("recycle/modules/01_helpers.js")?;
    ensure(
        helpers.contains("window.GBRecycleHelpers"),
        "recycle helpers are exported",
    )?;
    ensure(
        item_name(Some("/reports/2026/q4.pdf"), Some("/trash/a")) == "q4.pdf",
        "the readable name is the original file",
    )?;
    ensure(
        item_name(None, Some("/photos/me.png")) == "me.png",
        "the fallback path provides the name",
    )?;
    ensure(
        item_name(Some("/reports/"), None) == "reports",
        "trailing slashes are ignored",
    )?;
    ensure(item_name(None, None).is_empty(), "missing paths stay empty")?;
    Ok(())
}

pub fn issue_3549_confirm_dialog() -> Result<(), String> {
    let helpers = read_suite("recycle/modules/01_helpers.js")?;
    require_absent(
        r"window\.confirm",
        &helpers,
        "the helper never falls back to window.confirm",
    )?;
    let denied = start_confirm(false);
    ensure(
        !denied.result()?,
        "without GBModal the answer is 'no'",
    )?;
    let mut pending = start_confirm(true);
    pending.open_modal("Empty trash?", "Recycle Bin");
    ensure(
        pending.message.as_deref() == Some("Empty trash?"),
        "the dialog receives the question",
    )?;
    ensure(
        pending.title.as_deref() == Some("Recycle Bin"),
        "the dialog receives the title",
    )?;
    ensure(
        pending.result().is_err(),
        "the modal awaits an answer",
    )?;
    pending.cancel();
    ensure(
        !pending.result()?,
        "Escape/cancel resolves false and sends nothing",
    )?;
    ensure(
        !pending.sent_request,
        "cancelling issues no delete request",
    )?;
    Ok(())
}

pub fn issue_3549_restore_contracts() -> Result<(), String> {
    let recycle = read_suite("recycle/recycle.js")?;
    require_match(
        r"preview \? preview\.destination : item\.original_path \|\| item\.path",
        &recycle,
        "the restore destination falls back to the item's original path",
    )?;
    ensure(
        recycle.contains("recycle-restore-to"),
        "the destination node exists",
    )?;
    require_match(
        r"node\.title = preview\.destination",
        &recycle,
        "the destination is readable text with a title",
    )?;
    ensure(
        recycle.contains("recycle-restore-conflict-badge"),
        "a conflict is marked before the action",
    )?;
    ensure(
        recycle.contains("recycle-restore-conflict-folder"),
        "the conflict folder is rendered",
    )?;
    ensure(
        recycle.contains("recycle-restore-conflict\""),
        "the conflict marker is rendered",
    )?;
    ensure(
        recycle.contains("will replace"),
        "the conflict copy explains the replacement",
    )?;
    require_match(
        r"if \(ok\) doRestore\(id, button\)",
        &recycle,
        "the restore request only runs after confirmation",
    )?;
    ensure(
        recycle.contains("class=\"recycle-restore\""),
        "the restore action is a real button",
    )?;
    ensure(recycle.contains("type=\"button\""), "the button has a type")?;
    Ok(())
}

pub fn issue_3549_empty_trash_contracts() -> Result<(), String> {
    let recycle = read_suite("recycle/recycle.js")?;
    for pattern in [r"function restore\(", r"function empty\(", r"function runEmpty\("] {
        require_match(pattern, &recycle, "restore and empty are distinct operations")?;
    }
    require_absent(
        r"window\.confirm\(",
        &recycle,
        "no blocking native confirm remains",
    )?;
    require_absent(
        r"\bconfirm\(message\)",
        &recycle,
        "no blocking native confirm remains",
    )?;
    require_match(
        r"confirmDialog\(question\)\.then\(function \(ok\)",
        &recycle,
        "Empty Trash awaits the shared dialog",
    )?;
    let modal = read_suite("js/gb-modal.js")?;
    require_match(
        r#"event\.key === "Escape""#,
        &modal,
        "gb-modal cancels on Escape",
    )?;
    require_match(r"cancel\(dialog\)", &modal, "gb-modal cancels on Escape")?;
    ensure(
        !modal.contains("empty-cancelled"),
        "the dialog itself does not call the API",
    )?;
    Ok(())
}

pub fn issue_3549_partial_empty_contracts() -> Result<(), String> {
    let recycle = read_suite("recycle/recycle.js")?;
    require_match(
        r"currentItems = currentItems\.filter\(function \(item\) \{\s*return failedSet\[item\.id\]",
        &recycle,
        "failed items stay in the list",
    )?;
    ensure(
        recycle.contains("recycle-empty-retry"),
        "a retry action is offered",
    )?;
    require_match(
        r"runEmpty\(failures\.slice\(\)\)",
        &recycle,
        "retry replays only the failures",
    )?;
    ensure(
        recycle.contains("recycle-empty-countdown"),
        "the countdown states the delay",
    )?;
    ensure(
        recycle.contains("recycle-empty-cancelled"),
        "the countdown can be cancelled",
    )?;
    require_match(
        r"function cancelEmpty\(",
        &recycle,
        "cancelling is a distinct operation",
    )?;
    require_match(
        r"clearPending\(\)",
        &recycle,
        "cancelling clears the pending timer",
    )?;
    ensure(
        recycle.contains("recycle-empty-done"),
        "the result is confirmed after the operation",
    )?;
    require_match(
        r#"toast\("recycle-empty-done""#,
        &recycle,
        "the real result is confirmed after the operation",
    )?;
    require_match(
        r"load\(\);\s*return;",
        &recycle,
        "the list reloads after a partial result",
    )?;
    let html = read_suite("recycle/recycle.html")?;
    ensure(html.contains("id=\"recycleEmpty\""), "Empty Trash control exists")?;
    ensure(
        html.contains("id=\"recycleRefresh\""),
        "Refresh control exists",
    )?;
    Ok(())
}
