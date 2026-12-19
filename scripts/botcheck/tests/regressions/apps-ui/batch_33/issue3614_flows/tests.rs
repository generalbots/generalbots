//! Editor/tab/server/locale tests for `issue3614_flows.rs`.

use super::{BackRow, EditorModel, TabsDraft, TabsModel, TemplateFields};
use crate::apps_ui::batch_33::batch_common::common::{has_re, read_repo, read_suite};
use regex::Regex;
use std::collections::BTreeSet;

fn editor_fixture() -> TemplateFields {
    TemplateFields {
        id: "tpl-1".to_string(),
        name: "Welcome".to_string(),
        channel: "email".to_string(),
        subject: "Hi {{contact.name}}".to_string(),
        body: "Original {{contact.name}}".to_string(),
        ai_prompt: String::new(),
        updated_at: Some("2026-12-01T00:00:00Z".to_string()),
    }
}

#[test]
fn editor_draft_resume_remembers_selection_and_unsaved_fields() {
    let mut app = EditorModel::boot();
    app.open_template(&editor_fixture());
    app.edit(
        Some("Welcome edited"),
        Some("Hi {{contact.name}}"),
        Some("Edited {{contact.email}}"),
    );
    app.close();
    assert_eq!(app.snapshots.len(), 1, "closing the editor remembers one draft");
    let snapshot = app.snapshots[0].clone();
    assert_eq!(snapshot.template_id, "tpl-1", "the draft remembers selected template");
    assert_eq!(snapshot.template.name, "Welcome edited", "the draft remembers unsaved name");
    assert_eq!(
        snapshot.template.body,
        "Edited {{contact.email}}",
        "the draft remembers unsaved body"
    );
    assert_eq!(snapshot.revision.as_deref(), Some("2026-12-01T00:00:00Z"));
    assert!(
        snapshot.dirty && snapshot.loaded_hash != snapshot.content_hash,
        "the draft keeps the unsaved marker honest"
    );
    assert!(!app.open, "closing hides the editor");
    assert!(app.resume(&snapshot), "reopening restores the remembered draft");
    assert!(app.open, "the restored editor is visible");
    assert_eq!(app.template.name, "Welcome edited");
    assert_eq!(app.template.body, "Edited {{contact.email}}");
    assert!(app.revision_label().contains("Unsaved changes"));
}

#[test]
fn editor_back_to_campaign_keeps_draft_campaign_and_pinned_revision() {
    let row = BackRow {
        campaign_id: "c1".to_string(),
        id: "c1".to_string(),
        name: "Launch A".to_string(),
        status: "scheduled".to_string(),
        pinned_version: "v-aaaa".to_string(),
    };
    let mut app = EditorModel::boot();
    app.open_template(&editor_fixture());
    app.edit(None, None, Some("Edited {{contact.email}}"));
    app.submit();
    assert!(
        app.impact_open && app.impact_display == "flex",
        "a changed template opens the impact card"
    );
    app.click_impact_back(&row);
    assert_eq!(app.backs.len(), 1, "the return reaches the Campaigns host");
    let return_id = app.backs[0].0.clone();
    let snapshot = app.backs[0].1.clone();
    assert_eq!(return_id, "c1", "the return names the chosen campaign");
    assert_eq!(snapshot.template.body, "Edited {{contact.email}}");
    let campaign = snapshot.campaign.as_ref().map(|campaign| campaign.id.clone());
    assert_eq!(
        campaign.as_deref(),
        Some("c1"),
        "the draft remembers the chosen campaign"
    );
    assert_eq!(
        snapshot
            .campaign
            .as_ref()
            .and_then(|c| c.pinned_version.as_deref()),
        Some("v-aaaa"),
        "the draft remembers the campaign's pinned revision"
    );
    assert_eq!(
        snapshot.campaign.as_ref().and_then(|c| c.status.as_deref()),
        Some("scheduled"),
        "the draft remembers the campaign status"
    );
    assert!(
        !app.impact_open && !app.open && app.impact_display == "none",
        "returning closes the impact card and editor without saving"
    );
    assert!(app.resume(&snapshot), "the returned draft reopens");
    assert_eq!(app.template.body, "Edited {{contact.email}}");
    assert!(!app.back_button_hidden, "the restored editor offers the campaign return");
    assert!(app.back_button_title.contains("v-aaaa"));
    app.click_editor_back(&row);
    assert_eq!(app.backs.len(), 2, "the editor return reaches Campaigns again");
    assert_eq!(
        app.backs[1].1.campaign.as_ref().map(|c| c.id.as_str()),
        Some("c1"),
        "the editor return keeps the selected campaign"
    );
}

#[test]
fn campaigns_view_resume_and_return_restore_draft_and_focus_row() {
    let mut app = TabsModel::boot(vec![
        ("c1".to_string(), "Launch A".to_string()),
        ("c2".to_string(), "Launch B".to_string()),
    ]);
    assert_eq!(app.current, "templates", "the view opens on Templates");
    let snapshot = TabsDraft {
        template_id: "tpl-1".to_string(),
        template_name: "Welcome edited".to_string(),
        template_body: "Edited {{contact.email}}".to_string(),
        revision: "2026-12-01T00:00:00Z".to_string(),
        dirty: true,
        campaign_id: None,
    };
    app.suspend_snapshot = Some(snapshot);
    app.activate("all", None);
    assert_eq!(app.current, "all", "switching to Monitor closes template view");
    let draft = match &app.draft {
        Some(draft) => draft,
        None => {
            assert!(false, "draft missing");
            return;
        }
    };
    assert_eq!(draft.template_id, "tpl-1", "closed view remembers selected template");
    assert_eq!(draft.template_body, "Edited {{contact.email}}");
    assert_eq!(draft.revision, "2026-12-01T00:00:00Z");

    app.activate("templates", None);
    assert_eq!(app.resumed.len(), 1, "reopening restores draft once");
    assert!(app.resumed[0].template_id == "tpl-1" && app.resumed[0].dirty);
    assert!(app.status.contains("Restored your unsaved template draft"));

    let return_snapshot = TabsDraft {
        template_id: "tpl-1".to_string(),
        template_name: "Welcome edited".to_string(),
        template_body: "Edited {{contact.email}}".to_string(),
        revision: "2026-12-01T00:00:00Z".to_string(),
        dirty: true,
        campaign_id: Some("c1".to_string()),
    };
    let row = BackRow {
        campaign_id: "c1".to_string(),
        id: "c1".to_string(),
        name: "Launch A".to_string(),
        status: "scheduled".to_string(),
        pinned_version: "v-aaaa".to_string(),
    };
    app.on_back_to_campaign(&row, return_snapshot);
    assert_eq!(app.current, "all", "campaign return switches back to Monitor");
    assert_eq!(app.return_target.as_deref(), Some("c1"), "chosen row is marked");
    assert_eq!(app.focused.as_deref(), Some("c1"), "chosen row receives focus");
    assert!(app.status.contains("Back to Launch A"), "return names campaign");
    assert!(app.status.contains("v-aaaa"), "return names pinned revision");
    let draft = match &app.draft {
        Some(draft) => draft,
        None => {
            assert!(false, "draft missing after return");
            return;
        }
    };
    assert_eq!(draft.campaign_id.as_deref(), Some("c1"));
    assert_eq!(draft.template_body, "Edited {{contact.email}}");
    app.activate("templates", None);
    let last = match app.resumed.last() {
        Some(last) => last,
        None => {
            assert!(false, "resume missing");
            return;
        }
    };
    assert_eq!(last.template_id, "tpl-1");
    assert_eq!(last.campaign_id.as_deref(), Some("c1"));
}

#[test]
fn editor_and_campaign_wiring_pin_draft_helpers() {
    let editor = read_suite("templates/templates-editor.js");
    for needle in [
        "template: (result && result.template) || current || {}",
        "proposed: data",
        "variables: deps.variables",
        "onBackToCampaign: returnToCampaign",
        "function resume(snap)",
        "function suspend()",
    ] {
        assert!(editor.contains(needle), "editor lost {needle}");
    }
    let tabs = read_suite("campaigns/campaigns-tabs.js");
    for needle in [
        "var DRAFT_KEY = \"gb-campaigns-template-draft\"",
        "onSuspend: rememberDraft",
        "onSaved: clearDraft",
        "resumeDraft",
        "campaigns-template-draft-restored",
        "focusCampaignRow",
        "focusCampaign",
    ] {
        assert!(tabs.contains(needle), "campaigns tabs lost {needle}");
    }
    let html = read_suite("campaigns/campaigns.html");
    let draft_index = html.find("templates-editor-draft.js");
    let editor_index = html.find("templates-editor.js");
    assert!(
        draft_index.is_some() && editor_index.is_some() && draft_index < editor_index,
        "Campaigns loads the draft helper before the editor"
    );
}

#[test]
fn server_contract_pins_snapshot_and_review_gate() {
    let worker = read_repo("botserver/crates/botmarketing/src/campaign/worker.rs");
    assert!(
        worker.contains("metrics\n                    .get(\"subject\")"),
        "the worker prefers the campaign content snapshot (the pin)"
    );
    assert!(worker.contains("repin_affected"), "worker documents re-pin");
    assert!(worker.contains("pinned_review_reason"), "worker compares pinned fingerprint");
    assert!(
        worker.contains("mark_needs_review") && worker.contains("needs_review"),
        "mismatch moves campaign to needs_review"
    );
    assert!(
        worker.contains("\"review\"") && worker.contains("Some(reason.to_string())"),
        "enforcement records audit event with reason"
    );
    assert!(
        has_re(&worker, r"(?s)if let Some\(reason\) = review_reason \{.{0,400}return Ok\(false\);"),
        "enforcement returns before any recipient is sent"
    );

    let approval = read_repo("botserver/crates/botmarketing/src/campaign_approval.rs");
    assert!(approval.contains("approval[\"content_version\"] = content_version("));

    let gate = read_repo("botserver/crates/botmarketing/src/campaign_content_gate.rs");
    for needle in [
        "fn pinned_review_reason",
        "fn review_pending_metrics",
        "review_reason",
        "has no approval decision",
        "has no content fingerprint",
    ] {
        assert!(gate.contains(needle), "content gate lost {needle}");
    }

    let impact = read_repo("botserver/crates/botmarketing/src/template_impact.rs");
    for needle in [
        "pub pinned_subject",
        "pub pinned_version",
        "fn content_version",
        "pub(crate) fn content_version",
        "pub(crate) fn repin_affected",
    ] {
        assert!(impact.contains(needle), "template impact lost {needle}");
    }
    assert!(!impact.contains("template_revisions") && !impact.contains("revision_id"));

    let templates = read_repo("botserver/crates/botmarketing/src/templates.rs");
    assert!(templates.contains("crate::template_impact::repin_affected"));
}

#[test]
fn locale_parity_has_every_impact_key_in_all_catalogs() {
    let source = read_suite("templates/templates-impact.js");
    let re = match Regex::new(r#"t\(\s*"(templates-impact-[a-z-]+)""#) {
        Ok(re) => re,
        Err(_) => {
            assert!(false, "invalid key regex");
            return;
        }
    };
    let mut keys = BTreeSet::new();
    for caps in re.captures_iter(&source) {
        if let Some(key) = caps.get(1) {
            keys.insert(key.as_str().to_string());
        }
    }
    assert!(
        keys.len() >= 10,
        "the card uses its own localised keys: {}",
        keys.len()
    );
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read_repo(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in &keys {
            assert!(catalog.contains(&format!("{key} =")), "{locale} has {key}");
        }
    }
}
