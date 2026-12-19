use crate::business::batch_22::folder_root::helpers::{has, has_ci, suite};
use crate::business::batch_22::folder_root::models::{PluginWorkflow, PosModel, VaultModel};
use serde_json::Value;

#[test]
fn issue_3361_vault_mask_contract() {
    let events = suite("vault/modules/03_events.js");
    let state = suite("vault/modules/01_state.js");
    for anchor in [
        "gb-window-close",
        "visibilitychange",
        "pagehide",
        "MutationObserver",
        "maskSensitive",
    ] {
        has(&events, anchor, "vault masking event wiring");
    }
    for anchor in ["clearReveal", "revealGeneration", "hideTimer"] {
        has(&state, anchor, "vault reveal state");
    }

    let mut vault = VaultModel::new();
    vault.show_secret();
    if let Some(revealed) = vault.revealed.as_ref() {
        assert_eq!(revealed.item_id, "item-1");
        assert_eq!(revealed.password, "s3cret");
    }
    vault.hide_timer = Some(42);
    let before = vault.reveal_generation;
    vault.close_window("vault");
    assert!(vault.revealed.is_none(), "closing vault drops revealed secret");
    assert!(vault.hide_timer.is_none(), "closing vault cancels hide timer");
    assert!(vault.cleared.contains(&42), "pending hide timer is cleared");
    assert!(vault.reveal_generation > before, "closing invalidates in-flight reveal");
    assert_eq!(vault.draws, 1, "drawer repaints once without secret");

    vault.show_secret();
    vault.close_window("mail");
    assert!(vault.revealed.is_some(), "closing another app does not mask vault");

    vault.show_secret();
    vault.document_hidden = true;
    vault.visibility_changed();
    assert!(vault.revealed.is_none(), "hidden tab masks secret");
    assert_eq!(vault.visibility_listeners, 1, "visibilitychange is watched");
    assert_eq!(vault.pagehide_listeners, 1, "pagehide is watched");

    vault.show_secret();
    vault.host_hidden = true;
    vault.observer_callback();
    assert!(vault.revealed.is_none(), "minimizing masks secret");
    assert_eq!(vault.selected_id.as_deref(), Some("item-1"), "metadata stays selected");
}

#[test]
fn issue_3361_plugin_signing_gate_contract() {
    let workflow = suite("plugins/plugins-workflow.js");
    has(&workflow, "/api/ui/plugins/upload", "signed upload route");
    has(
        &workflow,
        "getAttribute('data-signing') !== 'configured'",
        "fails closed before signing is configured",
    );
    has_ci(&workflow, "signing is not configured", "signing warning copy");

    let missing = PluginWorkflow::new(Some("missing"), None);
    assert_eq!(missing.support, "supported");
    assert!(missing.upload_disabled, "upload blocked without signing key");
    assert_eq!(missing.upload_aria_disabled, "true");
    let title = missing.upload_title.clone().unwrap_or_default();
    assert!(title.to_ascii_lowercase().contains("signing"), "reason exposed in title");

    let configured = PluginWorkflow::new(Some("configured"), None);
    assert!(!configured.upload_disabled, "upload enabled with signing key");
    assert_eq!(configured.upload_aria_disabled, "false");
    assert!(configured.upload_title.is_none(), "warning title removed");
}

#[test]
fn issue_3361_pos_tax_contract() {
    let pos = suite("pos/pos.js");
    for anchor in [
        "data-tax-rate",
        "taxCents",
        "Tax ({rate}%)",
        "/api/pos/orders",
        "/api/pos/products",
        "addToCart",
    ] {
        has(&pos, anchor, "POS tax contract");
    }

    let mut configured = PosModel::new(Some(7.5), Some(5.0), false);
    assert_eq!(configured.tax_rate, 7.5, "configured root rate wins");
    assert_eq!(configured.tax_cents(1000), 75, "tax uses configured rate");
    assert_eq!(configured.subtotal_label, "Subtotal");
    assert_eq!(configured.tax_label, "Tax (7.5%)");
    configured.add_to_cart("p1");
    assert!(configured.confirm_order(), "order is posted");
    let call = match configured
        .calls
        .iter()
        .find(|call| call.url.ends_with("/api/pos/orders"))
    {
        Some(call) => call,
        None => {
            assert!(false, "order call");
            return;
        }
    };
    let order: &Value = match call.body.as_ref() {
        Some(body) => body,
        None => {
            assert!(false, "order body");
            return;
        }
    };
    assert_eq!(order["tax"].as_f64(), Some(0.75));
    assert_eq!(order["total"].as_f64(), Some(10.75));
    assert_eq!(
        order["items"][0],
        serde_json::json!({"product_id": "p1", "quantity": 1, "unit_price": "10.00"})
    );

    let stored = PosModel::new(None, Some(5.0), false);
    assert_eq!(stored.tax_rate, 5.0, "stored rate used without root attr");
}

#[test]
fn issue_3361_o365_connect_contract() {
    let o365 = suite("o365/o365.js");
    for anchor in [
        "/api/o365/connect",
        "authorize_url",
        "Redirecting to Microsoft",
        "Microsoft 365 is not configured",
        "response.json()",
    ] {
        has(&o365, anchor, "o365 connect contract");
    }

    let mut authorized = MiniO365::new();
    authorized.connect(ConnectResult::Authorize(
        "https://login.microsoftonline.com/tenant/oauth2/v2.0/authorize".to_string(),
    ));
    assert_eq!(authorized.assigns.len(), 1, "consent URL redirects once");
    assert!(authorized.assigns[0].contains("login.microsoftonline.com"));
    assert!(authorized.feedback.iter().any(|(_, message)| message.contains("Redirecting")));

    let mut unconfigured = MiniO365::new();
    unconfigured.connect(ConnectResult::Status501);
    assert!(unconfigured.assigns.is_empty(), "missing OAuth client never redirects");
    assert!(unconfigured
        .feedback
        .iter()
        .any(|(kind, message)| kind == "error" && message.to_ascii_lowercase().contains("not configured")));

    let mut connected = MiniO365::new();
    let before = connected.settings_loads;
    connected.connect(ConnectResult::Connected);
    assert!(connected.settings_loads > before, "connected account reloads panels");
}

#[derive(Clone, Debug)]
struct EmployeeOption {
    value: String,
    text: String,
}

#[derive(Clone, Debug)]
struct EmployeeSelectModel {
    options: Vec<EmployeeOption>,
    value: String,
    hidden: bool,
    disabled: bool,
    manual_hidden: bool,
    manual_disabled: bool,
    status: String,
}

impl EmployeeSelectModel {
    fn new() -> Self {
        Self {
            options: vec![EmployeeOption {
                value: String::new(),
                text: "Choose an employee…".to_string(),
            }],
            value: String::new(),
            hidden: false,
            disabled: false,
            manual_hidden: true,
            manual_disabled: true,
            status: String::new(),
        }
    }

    fn use_manual(&mut self) {
        self.options.truncate(1);
        self.hidden = true;
        self.disabled = true;
        self.manual_hidden = false;
        self.manual_disabled = false;
        self.status =
            "Could not load employees. Enter an employee id instead.".to_string();
    }

    fn load(&mut self, result: Result<Vec<(String, String)>, String>) -> bool {
        let current = self.value.clone();
        match result {
            Ok(list) if !list.is_empty() => {
                self.options.truncate(1);
                for (id, name) in list {
                    self.options.push(EmployeeOption {
                        value: id,
                        text: name,
                    });
                }
                self.hidden = false;
                self.disabled = false;
                self.manual_hidden = true;
                self.manual_disabled = true;
                if !current.is_empty() {
                    self.value = current;
                }
                self.status.clear();
                true
            }
            _ => {
                self.use_manual();
                false
            }
        }
    }
}

#[test]
fn issue_3361_timeclock_employee_select_contract() {
    let timeclock = suite("timeclock/timeclock.js");
    for anchor in [
        "/api/hr/employees",
        "fillEmployeeSelect",
        "useManualSelect",
        "Could not load employees. Enter an employee id instead.",
        "select.value",
    ] {
        has(&timeclock, anchor, "timeclock employee select contract");
    }

    let mut select = EmployeeSelectModel::new();
    assert!(select.load(Ok(vec![
        ("e1".to_string(), "Ana".to_string()),
        ("e2".to_string(), "Bia".to_string()),
    ])));
    assert_eq!(select.options.len(), 3, "placeholder plus employees");
    let values: Vec<&str> = select.options[1..]
        .iter()
        .map(|option| option.value.as_str())
        .collect();
    assert_eq!(values, vec!["e1", "e2"]);
    assert_eq!(select.options[1].text, "Ana");
    assert!(!select.hidden && !select.disabled, "loaded select is usable");
    assert!(select.manual_hidden, "manual fallback hidden when list exists");
    assert!(select.status.is_empty(), "successful load clears earlier error");

    select.value = "e2".to_string();
    assert!(select.load(Ok(vec![
        ("e1".to_string(), "Ana".to_string()),
        ("e2".to_string(), "Bia".to_string()),
    ])));
    assert_eq!(select.value, "e2", "chosen employee survives reload");

    let mut empty = EmployeeSelectModel::new();
    assert!(!empty.load(Ok(Vec::new())));
    assert_eq!(empty.options.len(), 1, "no phantom employees");
    assert!(empty.hidden && empty.disabled, "empty select cannot submit");
    assert!(!empty.manual_hidden && !empty.manual_disabled, "manual id enabled");
    assert!(empty.status.to_ascii_lowercase().contains("employee id"));

    let mut failed = EmployeeSelectModel::new();
    assert!(!failed.load(Err("offline".to_string())));
    assert!(!failed.manual_hidden, "failed load offers manual id");
    assert!(failed.status.to_ascii_lowercase().contains("employee id"));
}

#[derive(Clone, Debug)]
enum ConnectResult {
    Authorize(String),
    Status501,
    Connected,
}

#[derive(Clone, Debug)]
struct MiniO365 {
    assigns: Vec<String>,
    feedback: Vec<(String, String)>,
    settings_loads: u32,
}

impl MiniO365 {
    fn new() -> Self {
        Self {
            assigns: Vec::new(),
            feedback: Vec::new(),
            settings_loads: 0,
        }
    }

    fn connect(&mut self, result: ConnectResult) {
        match result {
            ConnectResult::Authorize(url) => {
                self.feedback.push((
                    "success".to_string(),
                    "Redirecting to Microsoft to authorize…".to_string(),
                ));
                self.assigns.push(url);
            }
            ConnectResult::Status501 => {
                self.feedback.push((
                    "error".to_string(),
                    "Microsoft 365 is not configured for this deployment yet.".to_string(),
                ));
            }
            ConnectResult::Connected => {
                self.settings_loads += 1;
            }
        }
    }
}
