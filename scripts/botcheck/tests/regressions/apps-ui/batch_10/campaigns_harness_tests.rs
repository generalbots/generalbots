use crate::apps_ui::batch_10::batch_common::campaigns_harness::*;
use serde_json::json;
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn campaign_fixture_matches_expected_shape() {
    assert_eq!(
        campaign_fixture(),
        json!([{
            "id": "c1",
            "name": "Spring launch",
            "campaign_type": "email",
            "status": "draft",
            "created_at": "2026-12-01T10:00:00Z",
            "metrics": {
                "sent": 3,
                "approval": { "state": "none" }
            }
        }])
    );
    assert_ne!(campaign_fixture(), json!([]));
}

#[test]
fn boot_campaigns_wires_dom_fixture_and_attributes() {
    let harness = boot_campaigns();
    assert_eq!(harness.root.get_attribute("data-gb-app").as_deref(), Some("campaigns"));
    assert!(has_child(&harness.document.body(), &harness.root));
    assert!(has_child(&harness.root, &harness.body));
    assert!(has_child(&harness.root, &harness.list_sel));
    assert!(has_child(&harness.root, &harness.channel));
    assert!(has_child(&harness.root, &harness.ack));
    assert_eq!(harness.root.children().len(), 5);

    assert_eq!(harness.body.get_attribute("id").as_deref(), Some("studio-monitor-body"));
    assert_eq!(harness.body.tag_name(), "TBODY");
    assert_eq!(
        harness.body.inner_html(),
        "<tr><td colspan=\"11\">Loading campaigns…</td></tr>"
    );

    assert_eq!(harness.status.tag_name(), "P");
    assert_eq!(harness.status.get_attribute("id").as_deref(), Some("campaigns-status"));
    assert_eq!(harness.status.get_attribute("role").as_deref(), Some("status"));
    assert_eq!(harness.status.get_attribute("aria-live").as_deref(), Some("polite"));
    assert!(has_child(&harness.document.body(), &harness.status));
    assert!(!has_child(&harness.root, &harness.status));

    assert_eq!(harness.dialog.get_attribute("id").as_deref(), Some("studio-publish-dialog"));
    assert_eq!(harness.dialog.style_value("display").as_deref(), Some("flex"));
    assert_eq!(harness.publish_status.get_attribute("id").as_deref(), Some("studio-publish-status"));
    assert_eq!(harness.publish_status.style_value("display").as_deref(), Some("none"));
    assert_eq!(harness.publish_btn.get_attribute("id").as_deref(), Some("studio-publish-btn"));
    assert!(has_child(&harness.document.body(), &harness.publish_btn));

    assert_eq!(harness.list_sel.tag_name(), "SELECT");
    assert_eq!(harness.list_sel.get_attribute("id").as_deref(), Some("studio-publish-list"));
    assert_eq!(harness.list_sel.value(), "list-1");
    assert_eq!(harness.channel.get_attribute("data-publish-channel").as_deref(), Some("email"));
    assert!(harness.channel.is_checked());
    assert_eq!(harness.ack.get_attribute("id").as_deref(), Some("studio-publish-live-ack"));
    assert!(harness.ack.is_checked());
    assert_eq!(harness.document.body().children().len(), 5);
    assert!(harness.state.warns.is_empty());
    assert!(harness.state.posts.is_empty());
    assert_eq!(harness.state.list_calls, 0);
    assert_eq!(harness.state.publish_calls, 0);
}

#[test]
fn boot_handlers_and_setters_match_harness_contract() {
    let mut harness = boot_campaigns();
    assert_eq!(harness.api_list(), campaign_fixture());
    assert_eq!(harness.state.list_calls, 1);
    assert_eq!(harness.api_instagram(), json!({"campaigns": []}));
    assert_eq!(harness.api_recipients(), json!({"recipients": 5, "excluded": 0}));
    assert_eq!(
        harness.fetch("/api/instagram/campaigns"),
        json!({"ok": true, "json": {"campaigns": []}})
    );
    assert_eq!(harness.fetch("/api/other"), json!({"ok": true, "json": {}}));

    harness.set_list(|| json!([{"id": "c2", "name": "Custom"}]));
    harness.set_instagram(|| json!({"campaigns": [{"id": "ig1"}]}));
    harness.set_fetch(|url| json!({"ok": true, "url": url}));
    assert_eq!(harness.api_list(), json!([{"id": "c2", "name": "Custom"}]));
    assert_eq!(harness.state.list_calls, 2);
    assert_eq!(harness.api_instagram(), json!({"campaigns": [{"id": "ig1"}]}));
    assert_eq!(harness.fetch("/custom"), json!({"ok": true, "url": "/custom"}));

    let hook_ran = Rc::new(Cell::new(false));
    let flag = Rc::clone(&hook_ran);
    let mut hooked = boot_campaigns_with(Some(move |harness: &mut CampaignHarness| {
        flag.set(true);
        harness.dialog.set_style("display", "none");
    }));
    assert!(hook_ran.get());
    assert_eq!(hooked.dialog.style_value("display").as_deref(), Some("none"));
    assert_eq!(
        hooked.body.inner_html(),
        "<tr><td colspan=\"11\">Loading campaigns…</td></tr>"
    );
}

#[test]
fn offline_helpers_translate_and_escape_like_offline_utils() {
    assert_eq!(t("campaigns-loading", None, &[]), "campaigns-loading");
    assert_eq!(t("x", Some("Loading campaigns…"), &[]), "Loading campaigns…");
    assert_eq!(
        t("greet", Some("Hello {name}, {n} left"), &[("name", "Ada"), ("n", "2")]),
        "Hello Ada, 2 left"
    );
    assert_eq!(escape_html(None), "");
    assert_eq!(
        escape_html(Some("<a href=\"x\">'&</a>")),
        "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&lt;/a&gt;"
    );
}

#[test]
fn shipped_campaign_modules_and_recovery_contract_are_present() {
    let sources = load_shipped_sources();
    let Ok(sources) = sources else {
        assert!(false, "shipped campaign modules must be readable");
        return;
    };
    assert_eq!(sources.len(), 4);
    let names = sources.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>();
    assert_eq!(
        names,
        vec![
            "js/campaigns/01_state.js",
            "js/campaigns/04_monitor.js",
            "js/campaigns/05_actions.js",
            "campaigns/campaigns-recovery.js"
        ]
    );
    for (name, source) in &sources {
        assert!(!source.trim().is_empty(), "{name} must not be empty");
    }
    let state = sources.first().map(|(_, source)| source.as_str()).unwrap_or("");
    let monitor = sources.get(1).map(|(_, source)| source.as_str()).unwrap_or("");
    let actions = sources.get(2).map(|(_, source)| source.as_str()).unwrap_or("");
    let recovery = sources.get(3).map(|(_, source)| source.as_str()).unwrap_or("");
    assert!(state.contains("window.CampStudio = window.CampStudio || {};"));
    assert!(state.contains("window.CampStudio.api = {"));
    assert!(state.contains("listInstagram"));
    assert!(state.contains("recipients"));
    assert!(monitor.contains("window.CampStudio.monitor = {"));
    assert!(monitor.contains("studio-monitor-body"));
    assert!(monitor.contains("window.CampStudio.api.list"));
    assert!(actions.contains("window.CampStudio.actions = {"));
    assert!(actions.contains("doPublish"));
    assert!(recovery.contains("__gbRecovery"));
    assert!(recovery.contains("studio-monitor-body"));
    assert!(recovery.contains("studio-publish-btn"));
    assert!(recovery.contains("studio-publish-status"));
    assert!(recovery.contains("status === 401 || status === 403"));
    assert!(recovery.contains("campaigns-service-unavailable"));
    assert!(recovery.contains("error-permission-denied"));
    assert!(recovery.contains("publishPending"));
    assert!(recovery.contains("Campaigns: Instagram feed unavailable"));
    assert!(recovery.contains("[data-gb-app=\"campaigns\"]"));
}
