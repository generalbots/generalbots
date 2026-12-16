//! Port of `botui/ui/suite/tests/issue_3793_sheet_delete_confirm_offline.js`.

use super::support::{read_suite, require_match, require_text};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
struct Target {
    index: usize,
    name: String,
    workbook_id: String,
}

#[derive(Clone, Debug)]
struct ConfirmInfo {
    target: Target,
    message: String,
    title: String,
    confirm_label: String,
    cancel_label: String,
    destructive: bool,
    focus_cancel: bool,
}

struct DeleteFlow {
    workbook_id: String,
    names: Vec<String>,
    in_flight: Option<Target>,
    confirm: Option<ConfirmInfo>,
    notice: Option<String>,
    deletes: Vec<Target>,
    pending: Vec<Target>,
    loads: usize,
}

impl DeleteFlow {
    fn new() -> Self {
        Self {
            workbook_id: "wb-3793".to_string(),
            names: vec!["Alpha".to_string(), "Beta".to_string()],
            in_flight: None,
            confirm: None,
            notice: None,
            deletes: Vec::new(),
            pending: Vec::new(),
            loads: 0,
        }
    }

    fn request_delete(&mut self, index: usize) {
        if self.in_flight.is_some() {
            return;
        }
        if self.names.len() <= 1 || index >= self.names.len() {
            return;
        }
        let target = Target {
            index,
            name: self.names[index].clone(),
            workbook_id: self.workbook_id.clone(),
        };
        let message = format!(
            "Delete “{}”? Its cells, notes and formatting are removed permanently, and this cannot be undone. The other worksheets in this spreadsheet stay.",
            target.name
        );
        self.in_flight = Some(target.clone());
        self.confirm = Some(ConfirmInfo {
            target,
            message,
            title: "Delete worksheet".to_string(),
            confirm_label: "Delete worksheet".to_string(),
            cancel_label: "Cancel".to_string(),
            destructive: true,
            focus_cancel: true,
        });
        self.notice = None;
    }

    fn dismiss(&mut self) {
        self.confirm = None;
        self.in_flight = None;
    }

    fn is_current(&self, target: &Target) -> bool {
        self.workbook_id == target.workbook_id
            && target.index < self.names.len()
            && self.names[target.index] == target.name
    }

    fn accept_confirm(&mut self) {
        let confirm = match self.confirm.take() {
            Some(value) => value,
            None => return,
        };
        if !self.is_current(&confirm.target) {
            self.in_flight = None;
            return;
        }
        self.deletes.push(confirm.target.clone());
        self.pending.push(confirm.target);
    }

    fn switch_workbook(&mut self, id: &str, names: &[&str]) {
        self.workbook_id = id.to_string();
        self.names = names.iter().map(|name| (*name).to_string()).collect();
    }

    fn resolve(&mut self, ok: bool, status: u16, offline: bool) {
        if self.pending.is_empty() {
            return;
        }
        let target = self.pending.remove(0);
        self.in_flight = None;
        if ok {
            if target.index < self.names.len() {
                self.names.remove(target.index);
            }
            self.loads += 1;
            self.notice = None;
            return;
        }
        self.notice = Some(delete_failure_message(offline, status));
    }

    fn confirmations(&self) -> usize {
        usize::from(self.confirm.is_some())
    }

    fn tab_count(&self) -> usize {
        self.names.len()
    }

    fn dismiss_notice(&mut self) {
        self.notice = None;
    }
}

fn delete_failure_message(offline: bool, status: u16) -> String {
    if offline {
        return "You are offline. The worksheet was not deleted.".to_string();
    }
    if status == 409 {
        return "This worksheet changed in another tab. Reload the spreadsheet, then try again."
            .to_string();
    }
    "The worksheet could not be deleted. Try again.".to_string()
}

#[derive(Debug)]
struct DeleteResult {
    ok: bool,
    status: u16,
    error: String,
    text: String,
    offline: bool,
}

fn adapter_result(ok: bool, status: u16, text: &str) -> DeleteResult {
    if ok {
        return DeleteResult {
            ok: true,
            status,
            error: String::new(),
            text: text.to_string(),
            offline: false,
        };
    }
    let parsed: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => Value::Null,
    };
    let error = parsed
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    DeleteResult {
        ok: false,
        status,
        error,
        text: text.to_string(),
        offline: false,
    }
}

fn adapter_offline(message: &str) -> DeleteResult {
    DeleteResult {
        ok: false,
        status: 0,
        error: message.to_string(),
        text: String::new(),
        offline: true,
    }
}

fn confirm_and_reply(flow: &mut DeleteFlow, ok: bool, status: u16, offline: bool) {
    flow.request_delete(0);
    flow.accept_confirm();
    flow.resolve(ok, status, offline);
}

#[test]
fn cross_opens_one_confirmation_and_blocks_second_activation() {
    let mut flow = DeleteFlow::new();
    flow.request_delete(0);
    assert!(flow.deletes.is_empty());
    assert_eq!(flow.confirmations(), 1);
    assert_eq!(flow.tab_count(), 2);
    flow.request_delete(0);
    assert!(flow.deletes.is_empty());
    assert_eq!(flow.confirmations(), 1);
    assert_eq!(flow.tab_count(), 2);

    let confirm = match flow.confirm.clone() {
        Some(value) => value,
        None => {
            assert!(false, "confirm open");
            return;
        }
    };
    assert!(confirm.message.contains("Alpha"));
    assert!(confirm.message.contains("cells, notes and formatting"));
    assert!(confirm.message.contains("cannot be undone"));
    assert!(confirm.message.contains("other worksheets"));
    assert_eq!(confirm.title, "Delete worksheet");
    assert_eq!(confirm.confirm_label, "Delete worksheet");
    assert_eq!(confirm.cancel_label, "Cancel");
    assert!(confirm.destructive);
    assert!(confirm.focus_cancel);
}

#[test]
fn cancel_escape_and_backdrop_send_nothing_and_reopen_gate() {
    let mut flow = DeleteFlow::new();
    flow.request_delete(0);
    flow.dismiss();
    assert!(flow.deletes.is_empty());
    assert!(flow.pending.is_empty());
    assert_eq!(flow.tab_count(), 2);
    assert_eq!(flow.loads, 0);
    flow.request_delete(0);
    assert_eq!(flow.confirmations(), 1);
    flow.accept_confirm();
    assert_eq!(flow.deletes.len(), 1);
    flow.resolve(true, 200, false);
    assert_eq!(flow.tab_count(), 1);
    assert_eq!(flow.loads, 1);
}

#[test]
fn stale_workbook_confirmation_sends_nothing() {
    let mut flow = DeleteFlow::new();
    flow.request_delete(0);
    flow.switch_workbook("other-workbook", &["Other A", "Other B"]);
    flow.accept_confirm();
    assert!(flow.deletes.is_empty());
    assert!(flow.pending.is_empty());
    assert_eq!(flow.workbook_id, "other-workbook");
    assert_eq!(flow.tab_count(), 2);
}

#[test]
fn rapid_double_confirm_sends_exactly_one_delete_until_success() {
    let mut flow = DeleteFlow::new();
    flow.request_delete(0);
    flow.accept_confirm();
    flow.accept_confirm();
    flow.request_delete(0);
    assert_eq!(flow.deletes.len(), 1);
    assert_eq!(flow.deletes[0].index, 0);
    assert_eq!(flow.deletes[0].workbook_id, "wb-3793");
    assert_eq!(flow.pending.len(), 1);
    assert_eq!(flow.tab_count(), 2);
    assert_eq!(flow.loads, 0);
    flow.resolve(true, 200, false);
    assert_eq!(flow.tab_count(), 1);
    assert_eq!(flow.loads, 1);
    assert_eq!(flow.deletes.len(), 1);
}

#[test]
fn failed_responses_keep_tab_and_explain_500_409_and_offline() {
    let mut flow = DeleteFlow::new();
    confirm_and_reply(&mut flow, false, 500, false);
    assert_eq!(flow.tab_count(), 2);
    assert_eq!(flow.loads, 0);
    assert_eq!(flow.deletes.len(), 1);
    assert!(flow
        .notice
        .as_deref()
        .unwrap_or("")
        .contains("could not be deleted"));
    flow.dismiss_notice();
    assert!(flow.notice.is_none());
    flow.request_delete(0);
    assert_eq!(flow.confirmations(), 1);
    flow.dismiss();

    let mut conflict = DeleteFlow::new();
    confirm_and_reply(&mut conflict, false, 409, false);
    assert_eq!(conflict.tab_count(), 2);
    assert_eq!(conflict.loads, 0);
    let message = conflict.notice.clone().unwrap_or_default();
    assert!(message.contains("changed in another tab"));
    assert!(message.contains("Reload"));
    conflict.dismiss_notice();
    conflict.request_delete(0);
    assert_eq!(conflict.confirmations(), 1);
    conflict.dismiss();

    let mut offline = DeleteFlow::new();
    confirm_and_reply(&mut offline, false, 0, true);
    assert_eq!(offline.deletes.len(), 1);
    assert_eq!(offline.tab_count(), 2);
    assert_eq!(offline.loads, 0);
    let message = offline.notice.clone().unwrap_or_default();
    assert!(message.contains("offline"));
    assert!(message.contains("not deleted"));
    offline.dismiss_notice();
    assert!(offline.notice.is_none());
}

#[test]
fn delete_adapter_distinguishes_http_failure_from_success() {
    let failure = adapter_result(false, 503, "{\"error\":\"storage unavailable\"}");
    assert!(!failure.ok);
    assert_eq!(failure.status, 503);
    assert_eq!(failure.error, "storage unavailable");
    let success = adapter_result(true, 200, "<div class=\"ss-tabs\"></div>");
    assert!(success.ok);
    assert!(success.text.contains("ss-tabs"));
    let offline = adapter_offline("network down");
    assert!(!offline.ok);
    assert!(offline.offline);
    assert_eq!(offline.status, 0);
}

#[test]
fn shipped_tabs_and_delete_adapter_contract_matches() {
    let tabs = read_suite("sheet/js/modules-sheet-advanced/06_tabs.js");
    require_text(&tabs, "let deleteInFlight = null;", "single delete gate");
    require_text(&tabs, "if (deleteInFlight) return;", "second click blocked");
    require_text(&tabs, "function isCurrentWorksheet(target)", "captured worksheet check");
    require_text(&tabs, "if (!isCurrentWorksheet(target))", "stale target skipped");
    require_text(&tabs, "cells, notes and formatting are removed permanently", "informed copy");
    require_text(&tabs, "this cannot be undone", "permanent warning");
    require_text(&tabs, "The other worksheets in this spreadsheet stay.", "other worksheets stay");
    require_text(&tabs, "confirmLabel: t(\"sheet-tab-delete-action\", \"Delete worksheet\"),", "destructive label");
    require_text(&tabs, "cancelLabel: t(\"modal-cancel\", \"Cancel\"),", "cancel label");
    require_text(&tabs, "destructive: true,", "destructive option");
    require_text(&tabs, "const result = await api().deleteWorksheet(target.index, target.instance);", "captured delete call");
    require_text(&tabs, "if (!result || result.ok !== true)", "failure kept out of success path");
    require_text(&tabs, "You are offline. The worksheet was not deleted.", "offline copy");
    require_text(&tabs, "This worksheet changed in another tab. Reload the spreadsheet, then try again.", "409 copy");
    require_text(&tabs, "The worksheet could not be deleted. Try again.", "generic failure copy");
    require_match(&tabs, r"if \(deleteInFlight === target\) deleteInFlight = null;", "gate reset");

    let api = read_suite("sheet/js/constants/05_sheet_api.js");
    require_text(&api, "/api/sheet/worksheets/delete", "delete endpoint");
    require_text(&api, "body: JSON.stringify({ id: sheetIdFor(ctx), index: index })", "delete payload");
    require_text(&api, "if (r.ok) return { ok: true, status: r.status, text: text };", "success shape");
    require_text(
        &api,
        "return { ok: false, status: r.status, error: error, text: text };",
        "HTTP failure shape",
    );
    require_text(
        &api,
        "return { ok: false, offline: true, status: 0, error: e && e.message ? e.message : \"\" };",
        "offline shape",
    );
}
