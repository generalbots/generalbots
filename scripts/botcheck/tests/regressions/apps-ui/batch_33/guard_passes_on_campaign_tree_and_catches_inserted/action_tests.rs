//! Campaign-list model tests for `guard_passes_on_campaign_tree_and_catches_inserted.rs`.

use super::CampaignListModel;
use crate::batch_33::common::read_suite;
use std::collections::BTreeSet;

#[test]
fn empty_list_name_focuses_field_and_keeps_modal_open() {
    let mut app = CampaignListModel::boot();
    app.modal_status_hidden = true;
    app.save_list();
    assert!(app.calls.is_empty(), "no request is sent");
    assert!(app.name_focused, "the invalid field is focused");
    assert!(!app.modal_status_hidden, "validation stays visible");
    assert!(
        app.modal_status_text.to_lowercase().contains("required"),
        "the error names the field"
    );
}

#[test]
fn failed_list_save_keeps_draft_and_reenables_retry() {
    let mut app = CampaignListModel::boot();
    app.list_name = "Newsletter".to_string();
    app.fail_save = true;
    app.save_list();
    assert_eq!(app.count_method("POST"), 1, "one save attempt");
    assert_eq!(app.modal_display, "flex", "the draft stays open");
    assert!(!app.save_btn_disabled, "retry is available");
    assert!(!app.modal_status_hidden, "the failure is persistent");
}

#[test]
fn successful_list_save_announces_once_and_reloads_rows() {
    let mut app = CampaignListModel::boot();
    app.list_name = "Newsletter".to_string();
    app.save_list();
    assert_eq!(app.count_method("POST"), 1, "one save mutation");
    let reloads = app
        .calls
        .iter()
        .filter(|call| call.path == "/api/xrm/lists" && call.method.is_none())
        .count();
    assert_eq!(reloads, 1, "the list reloads exactly once");
    assert!(
        app.calls
            .iter()
            .any(|call| call.body.as_deref().map_or(false, |body| body.contains("Newsletter"))),
        "the save payload carries the list name"
    );
    assert_eq!(app.modal_display, "none", "the modal closes");
    assert!(
        app.lists_status_text.to_lowercase().contains("created"),
        "the result is announced"
    );
}

#[test]
fn cancelling_list_deletion_sends_no_request() {
    let mut app = CampaignListModel::boot();
    assert!(app.start_delete(), "confirm dialog opened");
    assert_eq!(app.dialogs.len(), 1, "the suite dialog is used");
    assert!(app.dialogs[0].contains("Newsletter"), "the item is named");
    assert!(app.dialogs[0].contains("12 members"), "the impact is shown");
    app.resolve_delete("list-1", false);
    assert!(app.calls.is_empty(), "cancel sends nothing");
}

#[test]
fn double_confirmation_produces_at_most_one_mutation() {
    let mut app = CampaignListModel::boot();
    let first = app.start_delete();
    let second = app.start_delete();
    app.resolve_delete("list-1", true);
    assert!(first && !second, "second confirmation is ignored");
    assert_eq!(app.dialogs.len(), 1, "one dialog");
    assert_eq!(app.count_method("DELETE"), 1, "one mutation");
}

#[test]
fn failed_deletion_keeps_row_and_announces_error() {
    let mut app = CampaignListModel::boot();
    app.lists_list_inner_html = "existing row".to_string();
    app.fail_delete = true;
    app.start_delete();
    app.resolve_delete("list-1", true);
    assert_eq!(app.lists_list_inner_html, "existing row", "the row is preserved");
    assert!(!app.lists_status_hidden, "the error stays visible");
    assert!(
        app.lists_status_text.to_lowercase().contains("failed"),
        "the failure is named"
    );
    assert_eq!(app.count_method("GET"), 0, "no success reload");
}

#[test]
fn successful_deletion_announces_once_and_restores_focus() {
    let mut app = CampaignListModel::boot();
    app.start_delete();
    app.resolve_delete("list-1", true);
    assert_eq!(app.count_method("DELETE"), 1, "one mutation");
    assert!(
        app.lists_status_text.to_lowercase().contains("deleted"),
        "the result is announced"
    );
    assert!(app.new_list_focused, "focus moves to the surviving action");
}

#[test]
fn inline_script_keeps_the_modelled_contract() {
    let html = read_suite("campaigns/campaigns.html");
    let mut needed = BTreeSet::new();
    needed.insert("async function saveList()");
    needed.insert("async function deleteList(id, trigger)");
    needed.insert("window.GBModal.confirm(message");
    needed.insert("showListStatus");
    needed.insert("showListsStatus");
    needed.insert("if (deletingList) return;");
    needed.insert("if (savingList) return;");
    for needle in needed {
        assert!(html.contains(needle), "campaigns.html lost {needle}");
    }
}
