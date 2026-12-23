//! Offline Rust contracts for #4310 (campaign recovery and duplicate publish).
//! Reads the shipped sources without spawning node or python.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn index_of(source: &str, needle: &str, label: &str) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| panic!("{label}: missing `{needle}`"))
}

#[test]
fn recovery_is_installed_before_the_initial_load_and_denial_has_no_retry() {
    let html = repo_file("botui/ui/suite/campaigns/campaigns.html");
    let recovery = index_of(&html, "campaigns-recovery.js", "campaigns fragment");
    let init = index_of(&html, "/suite/js/campaigns/99_init.js", "campaigns fragment");
    assert!(recovery < init, "recovery guard must wrap the initial monitor load");

    let recovery_js = repo_file("botui/ui/suite/campaigns/campaigns-recovery.js");
    assert_contains(
        &recovery_js,
        "denied.state !== \"permission\"",
        "recovery",
    );
    assert_contains(
        &recovery_js,
        "t(\"campaigns-publish-failed\", \"Publish failed: {error}\", {",
        "recovery publish failure keeps catalog params",
    );
    assert_contains(
        &recovery_js,
        "Object.keys(params || {}).forEach",
        "recovery helper substitutes catalog placeholders",
    );

    let monitor = repo_file("botui/ui/suite/js/campaigns/04_monitor.js");
    assert_contains(
        &monitor,
        "st.igCampaigns = [];\n    var ig = await window.CampStudio.api.listInstagram();",
        "previous Instagram rows cleared before reload",
    );
    let state = repo_file("botui/ui/suite/js/campaigns/01_state.js");
    assert_contains(
        &state,
        "throw campaignApiError(\"Failed to list campaigns: \" + resp.status, resp.status);",
        "list denial keeps HTTP status",
    );
}

#[test]
fn draft_reopen_is_revision_safe_and_publish_failure_uses_catalog_key() {
    let actions = repo_file("botui/ui/suite/js/campaigns/05_actions.js");
    assert_contains(&actions, "this.editRequestSeq = (this.editRequestSeq || 0) + 1;", "edit open revision");
    assert_contains(&actions, "if (requestSeq !== self.editRequestSeq) return;", "late draft response ignored");
    assert_contains(&actions, "window.CampStudio.state.channelImages = {};", "draft images reset");
    assert_contains(
        &actions,
        "campaignsT(\"campaigns-publish-failed\",\n          \"Publish failed: {error}\", { error: err.message })",
        "publish failure uses catalog placeholder",
    );
    let audience = repo_file("botui/ui/suite/js/campaigns/08_audience.js");
    assert_contains(
        &audience,
        "this.selected = metrics.list_id || \"\";",
        "saved audience restored with draft",
    );
}

#[test]
fn monitor_row_commands_resolve_to_campaign_actions() {
    let monitor = repo_file("botui/ui/suite/js/campaigns/04_monitor.js");
    let actions = repo_file("botui/ui/suite/js/campaigns/05_actions.js");
    let table_start = index_of(&monitor, "var MONITOR_ACTIONS = {", "monitor actions");
    let table = monitor[table_start..].split("};").next().unwrap_or_default();
    let template = monitor.split("visible.forEach").next().unwrap_or(&monitor);
    let rendered: Vec<_> = template.split("monitorActionButton(\"").skip(1)
        .filter_map(|call| call.split('"').next()).collect();
    assert_eq!(
        rendered,
        [
            "request",
            "approve",
            "reject",
            "resume",
            "pause",
            "stop",
            "addRecipients",
            "publish",
            "edit",
            "remove"
        ]
    );

    for command in rendered {
        let prefix = format!(r#"{command}: [""#);
        let method = table.lines().find_map(|line| {
            line.trim_start().strip_prefix(prefix.as_str())?.split('"').next()
        }).unwrap_or_default();
        assert!(!method.is_empty(), "rendered command {command} has no handler");
        let signature = format!("{method}(");
        assert!(actions.lines().any(|line| {
            let line = line.trim_start();
            line.strip_prefix("async ").unwrap_or(line).starts_with(signature.as_str())
        }), "rendered command {command} points to missing handler {method}");
    }

    assert_contains(table, r#"edit: ["showModal""#, "edit opens the existing editor");
    assert_contains(&monitor, "tbody.addEventListener(\"click\", dispatchMonitorAction)", "dynamic rows dispatch through the table");
    assert_contains(&monitor, "actions[action[0]](row.dataset.id, action[3])", "approval dispatch preserves selected row and decision");
    assert!(!monitor.contains("onclick="), "monitor controls must not emit inline handlers");
}

#[test]
fn publish_retry_replays_before_resolving_recipients_again() {
    let publish = repo_file("botserver/crates/botmarketing/src/publish.rs");
    let lookup = index_of(&publish, "lookup_publish_result(&mut conn, campaign_id", "publish");
    let resolve = index_of(&publish, "resolve_recipients(&mut conn, &campaign, list_id)", "publish");
    let claim = index_of(&publish, "begin_publish(&mut conn, campaign_id", "publish");
    assert!(lookup < resolve, "stored result replay must precede recipient resolution");
    assert!(resolve < claim, "idempotency claim must remain after validation");
    assert_contains(&publish, "idempotency_key.as_deref()", "publish keeps key for replay");
    assert_contains(&publish, "finish_publish(&mut conn, campaign_id, idempotency_key.as_deref()", "publish stores result");

    let support = repo_file("botserver/crates/botmarketing/src/publish_support.rs");
    assert_contains(&support, "pub(crate) fn lookup_publish_result(", "replay helper");
    assert_contains(&support, "fn validated_publish_key(", "key validation");
    assert_contains(&support, "object.insert(\"deduped\".to_string(), json!(true));", "replay marker");
    assert_contains(&support, "marketing_publish_keys::table", "durable publish ledger");
}
