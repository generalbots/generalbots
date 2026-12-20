//! Port of `webtest-sheet-connect/12_sheets_connect_more.js` (16 JS tests).

use super::connect_core_model::{empty_state, FREQUENCIES};
use super::connect_feed_model::refresh_now;
use super::connect_harness::{module_source, MODULES};
use super::connect_more_model::{
    feed_state, lineage_render_flags, param_change, params_defaults, params_defaults_disabled,
    params_input_count, params_reset, refresh_model, refresh_render_flags, run_check, select_cell,
    short_time, snapshot_state, status_text, step_label, BootModel,
};
use super::connect_ui_model::Ctx;
use super::support::{forbid_match, forbid_text, require_match, require_text};
use serde_json::{json, Value};

#[test]
fn params_render_and_reset_bind_workbook_state() {
    let source = module_source("69_connect_params.js");
    require_text(&source, "sheet-connect-param-default", "default field key");
    require_text(&source, "sheet-connect-param-value", "value field key");
    require_text(&source, "sheet-connect-param-reset", "reset button key");
    require_text(&source, "def.input.disabled = true", "default input disabled");
    require_text(&source, "sheet-connect-param-saved", "saved status key");
    require_text(&source, "sheet-connect-param-reset-done", "reset status key");

    let mut state = empty_state();
    let mut ctx = Ctx::default();
    assert_eq!(params_input_count(&state), 3);
    assert_eq!(params_defaults(&state).len(), 3);
    assert!(params_defaults_disabled());
    assert!(param_change(&mut state, 0, "2026-04-01", &mut ctx));
    assert_eq!(state["parameters"][0]["value"], json!("2026-04-01"));
    assert_eq!(
        ctx.statuses.last().map(|s| s.message.clone()),
        Some("{sheet-connect-param-saved}".to_string())
    );

    let mut state = empty_state();
    let mut ctx = Ctx::default();
    params_reset(&mut state, &mut ctx);
    for parameter in state["parameters"].as_array().cloned().unwrap_or_default() {
        assert_eq!(parameter["value"], parameter["defaultValue"]);
    }
    assert_eq!(
        ctx.statuses.last().map(|s| s.message.clone()),
        Some("{sheet-connect-param-reset-done}".to_string())
    );
    assert!(ctx.renders > 0);
}

#[test]
fn refresh_formatting_and_facade_are_deterministic() {
    assert_eq!(FREQUENCIES, ["daily", "weekly", "monthly"].as_slice());
    assert_eq!(short_time(&json!("2026-03-01T06:00:00.000Z")), "2026-03-01 06:00");
    assert_eq!(short_time(&Value::Null), "");
    assert_eq!(status_text("success"), "{sheet-connect-status-success}");
    assert_eq!(status_text("failed"), "{sheet-connect-status-failed}");
    assert_eq!(status_text("never"), "{sheet-connect-status-never}");
    let source = module_source("70_connect_refresh.js");
    require_text(&source, "function shortTime(iso)", "shortTime helper");
    require_text(&source, "function statusText(status)", "statusText helper");

    let mut state = empty_state();
    let mut ctx = Ctx::default();
    let failed = refresh_model(&mut state, &mut ctx);
    assert_eq!(failed["ok"], json!(false));
    assert_eq!(ctx.renders, 0);
    assert!(ctx.statuses[0].is_error);
    assert!(ctx.statuses[0].message.starts_with("{sheet-connect-refresh-failed}"));

    let mut state = feed_state();
    let again = refresh_model(&mut state, &mut ctx);
    assert_eq!(again["ok"], json!(false));
    assert_eq!(again["errorKey"], json!("sheet-connect-refresh-unavailable"));
    assert_eq!(ctx.renders, 0);
    assert_eq!(state["snapshot"], Value::Null);
    assert_eq!(state["audit"].as_array().map(|v| v.len()), Some(0));
    assert!(ctx.statuses.last().map(|s| s.message.starts_with("{sheet-connect-refresh-failed}")).unwrap_or(false));
}

#[test]
fn refresh_render_explains_unavailable_source_and_stale_snapshot() {
    let source = module_source("70_connect_refresh.js");
    require_text(&source, "sheet-connect-refresh-unavailable", "unavailable note key");
    require_text(&source, "refreshButton.disabled = true", "refresh disabled");
    require_text(&source, "sheet-connect-refresh-now", "refresh button key");
    require_text(&source, "sheet-connect-no-snapshot", "no snapshot key");
    require_text(&source, "ss-connect-stale", "stale badge class");
    require_text(&source, "if (target.offline)", "offline stale branch");
    require_text(&source, "U.table(target.snapshot.columns", "snapshot grid rendering");

    let state = feed_state();
    let _ = refresh_now(&state);
    let flags = refresh_render_flags(&state);
    assert!(flags.unavailable_note);
    assert!(flags.refresh_disabled);
    assert!(!flags.has_table);
    assert!(flags.no_snapshot_note);
    assert!(!flags.stale);

    let mut state = snapshot_state();
    state["offline"] = json!(true);
    let flags = refresh_render_flags(&state);
    assert!(flags.stale);
    assert!(flags.has_table);
    assert!(!flags.no_snapshot_note);
}

#[test]
fn lineage_step_label_and_cell_provenance() {
    let mut state = feed_state();
    state["steps"] = json!([{"id": "s1", "type": "filter"}]);
    assert_eq!(step_label(&state, Some("source")), "{sheet-connect-lineage-source-step}");
    assert_eq!(step_label(&state, None), "{sheet-connect-lineage-source-step}");
    assert_eq!(step_label(&state, Some("missing-id")), "missing-id");
    assert_eq!(step_label(&state, Some("s1")), "{sheet-connect-step-filter}");

    let mut state = snapshot_state();
    let columns_len = state["snapshot"]["columns"].as_array().map(|v| v.len()).unwrap_or(0);
    let rows_len = state["snapshot"]["rows"].as_array().map(|v| v.len()).unwrap_or(0);
    assert_eq!(columns_len * rows_len, 24);
    let mut ctx = Ctx::default();
    assert!(select_cell(&mut state, 1, 2));
    ctx.rerender();
    assert_eq!(
        state["selectedCell"],
        json!({"row": 1, "col": 2, "stepId": "source", "sourceField": "amount"})
    );
    assert!(ctx.renders > 0);
    let source = module_source("71_connect_lineage.js");
    require_text(&source, "function selectCell(row, col, ctx)", "selectCell handler");
    require_text(&source, "target.selectedCell = {", "selectedCell state write");
}

#[test]
fn lineage_list_check_and_self_check() {
    let mut state = feed_state();
    state["connectors"][0]["config"]["credentialRef"] = json!("vault://secret/gbo/db");
    let mut ctx = Ctx::default();
    let result = run_check(&mut state, &mut ctx);
    assert_eq!(result["pass"], json!(true));
    assert_eq!(ctx.statuses[0].message, "{sheet-connect-check-pass}");
    state["connectors"][0]["config"]["password"] = json!("plaintext");
    let result = run_check(&mut state, &mut ctx);
    assert_eq!(result["pass"], json!(false));
    assert!(ctx.statuses[1].is_error);
    assert!(ctx.statuses[1].message.starts_with("{sheet-connect-check-fail}"));

    let mut state = snapshot_state();
    let flags = lineage_render_flags(&state);
    assert!(flags.has_grid);
    assert!(!flags.has_panel);
    assert!(select_cell(&mut state, 0, 0));
    assert_eq!(state["selectedCell"]["row"], json!(0));
    assert_eq!(state["selectedCell"]["col"], json!(0));
    let flags = lineage_render_flags(&state);
    assert!(flags.has_panel);
    let source = module_source("71_connect_lineage.js");
    require_text(&source, "ss-connect-lineage-panel", "lineage panel class");
    require_text(&source, "function renderPanel(container, target)", "panel renderer");
    require_text(&source, "selectCell(row, col, ctx)", "grid cell wiring");
}

#[test]
fn boot_dialog_tabs_relocalize_and_contracts() {
    let boot_src = module_source("72_connect_boot.js");
    let core_src = module_source("66_connect_core.js");
    for key in [
        "sheet-connect-tab-connectors",
        "sheet-connect-tab-query",
        "sheet-connect-tab-parameters",
        "sheet-connect-tab-refresh",
        "sheet-connect-tab-lineage",
    ] {
        require_text(&boot_src, key, "boot tab key");
    }
    require_text(&core_src, r#"root.setAttribute("role", "dialog")"#, "dialog role");
    require_text(&core_src, r#"root.setAttribute("aria-modal", "true")"#, "dialog modal");
    require_text(&core_src, r#"status.setAttribute("role", "status")"#, "status role");
    require_text(&core_src, r#"status.setAttribute("aria-live", "polite")"#, "status live");
    require_text(&boot_src, "function open(trigger)", "boot open");
    require_text(&boot_src, "function close()", "boot close");
    require_text(&boot_src, "function toggle(trigger)", "boot toggle");
    require_text(&boot_src, "function relocalize()", "boot relocalize");
    require_text(&boot_src, r#"querySelectorAll("[data-i18n]")"#, "relocalize data-i18n");
    require_text(&boot_src, "gb-sheet-locale", "locale event name");

    let mut boot = BootModel::new();
    boot.switch_tab("connectors");
    boot.open();
    assert_eq!(boot.role, "dialog");
    assert_eq!(boot.aria_modal, "true");
    assert_eq!(boot.status_role, "status");
    assert_eq!(boot.status_live, "polite");
    assert_eq!(boot.tabs.len(), 5);
    boot.switch_tab("lineage");
    assert_eq!(boot.active_tab(), "lineage");
    assert!(boot.tab_selected("lineage"));
    assert!(!boot.tab_selected("query"));
    boot.close();
    assert!(!boot.root_connected());
    boot.toggle();
    assert!(boot.root_connected());
    boot.close();

    let mut boot = BootModel::new();
    boot.open();
    let key = boot.i18n_key.clone();
    boot.relocalize();
    assert_eq!(boot.i18n_text, format!("{{{key}}}"));
    boot.close();
    boot.switch_tab("connectors");
    assert_eq!(boot.active_tab(), "connectors");
}

#[test]
fn static_connect_modules_marker_network_credentials_and_i18n() {
    for &name in MODULES {
        let source = module_source(name);
        require_text(&source, "#2492", name);
    }
    let forbidden = ["fetch(", "XMLHttpRequest", "setInterval", "setTimeout", "axios", "WebSocket", "new Worker"];
    for &name in MODULES {
        let source = module_source(name);
        for token in forbidden {
            forbid_text(&source, token, &format!("{name} network/cron"));
        }
    }
    let connectors = module_source("67_connect_connectors.js");
    forbid_match(
        &connectors,
        r"\.textContent\s*=\s*[^\n]*credentialRef",
        "credentialRef never written to textContent",
    );
    let feed = module_source("66a_connect_feed.js");
    require_match(&feed, r"vault://", "feed vault reference check");
    require_match(&feed, r"function sanitizeConfig", "feed sanitizeConfig");
    for name in ["66_connect_core.js", "70_connect_refresh.js"] {
        let source = module_source(name);
        require_text(&source, r#"setAttribute("role", "status")"#, name);
        require_text(&source, r#"setAttribute("aria-live", "polite")"#, name);
    }
    for &name in MODULES {
        let source = module_source(name);
        forbid_match(
            &source,
            r#".textContent\s*=\s*["'][A-Za-z][A-Za-z ]{6,}["']"#,
            &format!("{name} literal DOM write"),
        );
    }
}
