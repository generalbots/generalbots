use crate::business::batch_22::folder_root::helpers::{has, has_ci, matches, suite};
use crate::business::batch_22::folder_root::models::{PluginWorkflow, PosModel, VaultModel};
use serde_json::json;

#[test]
fn confirmed_rows_vault_masking_contract() {
    let events = suite("vault/modules/03_events.js");
    let state = suite("vault/modules/01_state.js");
    has(&state, "Vault.clearReveal", "vault exposes clearReveal");
    has(&events, "id.indexOf(\"vault-\") === 0", "vault window prefix check");

    let mut boot = VaultModel::new();
    boot.show_secret();
    assert!(boot.revealed.is_some());

    boot.hide_timer = Some(42);
    let generation = boot.reveal_generation;
    boot.close_window("vault");
    assert!(boot.revealed.is_none(), "closing vault masks secret");
    assert!(boot.hide_timer.is_none(), "closing vault cancels hide timer");
    assert!(boot.cleared.contains(&42), "pending hide timer is cleared");
    assert_eq!(boot.reveal_generation, generation + 1);
    assert_eq!(boot.draws, 1, "drawer repainted once without secret");

    boot.show_secret();
    let before_other = boot.reveal_generation;
    boot.close_window("mail");
    assert!(boot.revealed.is_some(), "closing another app leaves vault secret");
    assert_eq!(boot.reveal_generation, before_other);
    boot.close_window("vault-detail");
    assert!(boot.revealed.is_none(), "vault-prefixed window close masks secret");

    boot.show_secret();
    boot.document_hidden = true;
    boot.visibility_changed();
    assert!(boot.revealed.is_none(), "hidden tab masks secret");
    boot.document_hidden = false;
    boot.visibility_changed();
    assert!(boot.revealed.is_none(), "visible again does not restore secret");

    assert_eq!(boot.observers, 1, "host is observed for minimize");
    boot.show_secret();
    boot.hide_timer = Some(77);
    boot.host_hidden = true;
    boot.observer_callback();
    assert!(boot.revealed.is_none(), "minimized host masks secret");
    assert!(boot.hide_timer.is_none(), "minimize cancels hide timer");
    assert!(boot.cleared.contains(&77), "minimize clears timer");
    assert_eq!(boot.selected_id.as_deref(), Some("item-1"), "selection survives masking");

    boot.show_secret();
    boot.host_hidden = false;
    boot.host_display_none = true;
    boot.observer_callback();
    assert!(boot.revealed.is_none(), "display:none masks secret");

    boot.show_secret();
    assert_eq!(boot.pagehide_listeners, 1, "pagehide is watched");
    boot.pagehide();
    assert!(boot.revealed.is_none(), "pagehide masks secret");
}

#[test]
fn confirmed_rows_vault_stale_reveal_ignored() {
    let events = suite("vault/modules/03_events.js");
    has(&events, "generation !== (Vault.state.revealGeneration", "in-flight reveal check");

    let mut vault = VaultModel::new();
    vault.selected_id = Some("item-1".to_string());
    vault.step_up_token = Some("step-up-token".to_string());
    let captured = vault.begin_reveal("item-1");
    assert_eq!(vault.reveal_requests.len(), 1, "reveal request issued once");
    assert_eq!(
        vault.reveal_requests[0],
        ("item-1".to_string(), Some("step-up-token".to_string()))
    );
    assert!(vault.revealed.is_none(), "nothing revealed before response");

    vault.close_window("vault");
    let generation = vault.reveal_generation;
    assert_eq!(vault.selected_id.as_deref(), Some("item-1"));
    assert!(!vault.settle_reveal(captured, "item-1", "too-late"));
    assert!(vault.revealed.is_none(), "stale reveal response ignored");
    assert_eq!(vault.reveal_generation, generation, "stale response does not mask again");
    assert!(vault.hide_timer.is_none(), "stale response does not arm timer");
}

const MANIFEST: &str = r#"{"name":"acme","version":"1.2.3","description":"Acme","functions":[],"permissions":[]}"#;

#[test]
fn confirmed_rows_plugin_fails_closed_before_fragment() {
    let html = suite("plugins/plugins.html");
    matches(
        &html,
        r#"id="plugin-list"[^>]*hx-swap="outerHTML""#,
        "initial list swaps outerHTML so data-signing reaches outer element",
    );
    let workflow = suite("plugins/plugins-workflow.js");
    has(&workflow, "htmx:afterSwap", "signing state refreshes after list swap");

    let mut boot = PluginWorkflow::new(None, Some("supported"));
    assert!(boot.upload_disabled, "upload fails closed before fragment");
    assert_eq!(boot.upload_aria_disabled, "true");
    boot.set_list_signing(Some("configured"));
    assert!(!boot.upload_disabled, "configured fragment enables upload");
    assert_eq!(boot.upload_aria_disabled, "false");
    boot.set_list_signing(Some("missing"));
    assert!(boot.upload_disabled, "missing key disables upload again");
}

#[test]
fn confirmed_rows_plugin_signing_gate() {
    let workflow = suite("plugins/plugins-workflow.js");
    has(&workflow, "data-plugin-preview-install", "preview install action");
    has(&workflow, "syncSigningState", "single signing state sync");

    let mut missing = PluginWorkflow::new(Some("missing"), Some("supported"));
    assert!(missing.upload_disabled);
    assert_eq!(missing.upload_aria_disabled, "true");
    assert!(missing.upload_title.clone().unwrap_or_default().to_ascii_lowercase().contains("signing"));
    assert!(missing.install_disabled, "preview install disabled without signing");
    assert!(!missing.upload_title.clone().unwrap_or_default().is_empty());

    missing.choose_file("acme.json", MANIFEST);
    assert!(missing.calls.is_empty(), "file never uploaded without key");
    assert!(missing.status_html.contains("alert-error"), "typed error rendered");
    has_ci(&missing.status_message, "signing is not configured", "refusal names missing config");
    assert!(missing.input_value.is_empty(), "refused input cleared");
    assert!(missing.upload_disabled, "upload stays disabled after refusal");

    let mut configured = PluginWorkflow::new(Some("configured"), Some("supported"));
    assert!(!configured.upload_disabled);
    assert_eq!(configured.upload_aria_disabled, "false");
    assert!(configured.upload_title.is_none(), "warning title removed");
}

#[test]
fn confirmed_rows_plugin_rejected_upload() {
    let mut boot = PluginWorkflow::new(Some("configured"), Some("supported"));
    boot.choose_file("acme.json", MANIFEST);
    assert!(!boot.preview_hidden, "valid manifest opens preview");
    assert!(!boot.install_disabled, "install offered before upload");

    boot.install_click(false);
    assert_eq!(boot.calls.len(), 1, "one upload request made");
    let call = &boot.calls[0];
    assert_eq!(call.url, "/api/ui/plugins/upload");
    assert_eq!(call.method, "POST");
    assert!(call.body_is_form_data, "upload body is FormData");
    assert_eq!(call.manifest_name, "manifest");
    assert_eq!(call.manifest_value, "acme.json");
    assert_eq!(call.credentials, "same-origin");

    assert!(boot.status_html.contains("alert-error"));
    assert_eq!(boot.status_kind.as_deref(), Some("error"));
    assert_eq!(boot.status_role.as_deref(), Some("alert"));
    assert!(boot.status_message.contains("did not accept"));
    assert!(boot.status_message.contains("Nothing was installed"));
    assert!(!boot.list_replaced, "rejected upload keeps installed list");
    assert!(!boot.preview_hidden, "rejected upload keeps preview open");
    assert!(!boot.install_disabled, "install can be retried after rejection");
}

#[test]
fn confirmed_rows_plugin_accepted_upload() {
    let mut boot = PluginWorkflow::new(Some("configured"), Some("supported"));
    boot.choose_file("acme.json", MANIFEST);
    boot.install_click(true);
    assert_eq!(boot.calls.len(), 1, "one signed upload made");
    assert!(boot.calls[0].body_is_form_data);
    assert_eq!(boot.calls[0].manifest_value, "acme.json");

    assert!(boot.list_replaced && boot.list_marker.as_deref() == Some("installed"));
    assert!(boot.list_html.contains("data-plugin-upload=\"installed\""));
    assert!(boot
        .list_html
        .contains("plugin-card\" data-plugin-name=\"acme\""));
    assert!(boot
        .list_html
        .contains("data-plugin-version=\"1.2.3\""));
    assert!(boot.status_html.contains("alert-success"));
    assert_eq!(boot.status_kind.as_deref(), Some("success"));
    assert!(boot.status_message.to_ascii_lowercase().contains("installed"));
    assert!(boot.preview_hidden, "preview closes after successful install");
}

#[test]
fn confirmed_rows_pos_tax_and_double_tap() {
    let pos_source = suite("pos/pos.js");
    for anchor in ["taxCents", "buildOrder", "receiptFor", "pendingOrder", "submitting"] {
        has(&pos_source, anchor, "POS model contract");
    }

    let mut boot = PosModel::new(Some(7.5), Some(5.0), true);
    assert_eq!(boot.catalog_state, "ready");
    assert_eq!(boot.tax_rate, 7.5, "configured fragment rate wins over stored");
    assert_eq!(boot.tax_cents(1000), 75);
    assert_eq!(boot.tax_label, "Tax (7.5%)");

    boot.add_to_cart("p1");
    assert_eq!(boot.cart.len(), 1);
    assert_eq!(boot.cart[0].name, "Cafe");
    assert_eq!(boot.cart_subtotal_cents(), 1000);
    assert!(boot.tax_display.contains("0.75"));
    assert!(boot.total_display.contains("10.75"));

    let order = boot.build_order();
    assert_eq!(order["tax"].as_f64(), Some(0.75));
    assert_eq!(order["total"].as_f64(), Some(10.75));
    assert_eq!(order["subtotal"].as_f64(), Some(10.0));
    assert_eq!(
        order["items"][0],
        json!({"product_id": "p1", "quantity": 1, "unit_price": "10.00"})
    );

    let first = boot.confirm_order();
    let second = boot.confirm_order();
    assert!(first);
    assert!(!second, "second tap is ignored without throwing");
    fn posts(model: &PosModel) -> usize {
        model
            .calls
            .iter()
            .filter(|call| call.url.ends_with("/api/pos/orders") && call.method == "POST")
            .count()
    }
    assert_eq!(posts(&boot), 1, "double tap posts exactly one order");
    assert_eq!(boot.settled_orders, 1);
    assert!(boot.submitting, "first confirmation still in flight");

    boot.settle_deferred();
    assert_eq!(posts(&boot), 1, "after response still one order");
    assert!(boot.cart.is_empty(), "recorded sale clears cart");
    assert_eq!(boot.receipt_for.as_deref(), Some("ord-1"));
}
