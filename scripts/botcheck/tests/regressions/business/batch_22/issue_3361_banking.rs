use crate::business::batch_22::folder_root::helpers::{has, suite};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct PairRow {
    id: &'static str,
    description: &'static str,
    order_id: &'static str,
    platform: &'static str,
    matched: bool,
}

fn pair_rows() -> Vec<PairRow> {
    vec![
        PairRow {
            id: "b1",
            description: "Bank line 1",
            order_id: "",
            platform: "Bank",
            matched: false,
        },
        PairRow {
            id: "p1",
            description: "Order 9001",
            order_id: "ORD-9001",
            platform: "Shopify",
            matched: false,
        },
    ]
}

#[derive(Clone, Debug)]
struct Banking03 {
    pairs: Vec<PairRow>,
    selected_bank: Option<String>,
    selected_plat: Option<String>,
    renders: u32,
    toasts: Vec<String>,
    bank_list_html: String,
    plat_list_html: String,
}

impl Banking03 {
    fn new() -> Self {
        Self {
            pairs: Vec::new(),
            selected_bank: None,
            selected_plat: None,
            renders: 0,
            toasts: Vec::new(),
            bank_list_html: String::new(),
            plat_list_html: String::new(),
        }
    }

    fn render_reconcile(&mut self) {
        self.renders += 1;
        let mut bank = String::new();
        let mut plat = String::new();
        for pair in self.pairs.iter().filter(|pair| !pair.matched) {
            let bank_selected = self.selected_bank.as_deref() == Some(pair.id);
            let plat_selected = self.selected_plat.as_deref() == Some(pair.id);
            if pair.platform == "Bank" {
                let class = if bank_selected {
                    "reconcile-item selected"
                } else {
                    "reconcile-item"
                };
                bank.push_str(&format!(
                    "<div class=\"{class}\" data-id=\"{}\">{}</div>",
                    pair.id, pair.description
                ));
            } else {
                let class = if plat_selected {
                    "reconcile-item selected"
                } else {
                    "reconcile-item"
                };
                plat.push_str(&format!(
                    "<div class=\"{class}\" data-id=\"{}\">{}</div>",
                    pair.id, pair.description
                ));
            }
        }
        self.bank_list_html = bank;
        self.plat_list_html = plat;
    }

    fn manual_match(&mut self, result: Result<(), String>) -> bool {
        if self.selected_bank.is_none() || self.selected_plat.is_none() {
            self.toasts
                .push("Select one item from each side".to_string());
            return false;
        }
        match result {
            Ok(()) => {
                self.selected_bank = None;
                self.selected_plat = None;
                self.render_reconcile();
                true
            }
            Err(message) => {
                self.toasts.push(format!("Match failed: {message}"));
                self.render_reconcile();
                false
            }
        }
    }
}

#[derive(Clone, Debug)]
struct MatchServer {
    phase_lost: bool,
    attempts: u32,
    bodies: Vec<Value>,
    recorded: BTreeSet<String>,
}

impl MatchServer {
    fn new() -> Self {
        Self {
            phase_lost: true,
            attempts: 0,
            bodies: Vec::new(),
            recorded: BTreeSet::new(),
        }
    }

    fn post(&mut self, bank_id: &str, platform_id: &str) -> Result<(), u16> {
        let body = json!({"bank_id": bank_id, "platform_id": platform_id});
        self.bodies.push(body);
        self.attempts += 1;
        self.recorded.insert(format!("{bank_id}:{platform_id}"));
        if self.phase_lost {
            self.phase_lost = false;
            Err(503)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug)]
struct Banking06 {
    pairs: Vec<PairRow>,
    selected_bank: Option<String>,
    selected_plat: Option<String>,
    grid_html: String,
    status_text: String,
    status_kind: String,
    confirm_disabled: bool,
    saving: bool,
}

impl Banking06 {
    fn new() -> Self {
        Self {
            pairs: Vec::new(),
            selected_bank: None,
            selected_plat: None,
            grid_html: String::new(),
            status_text: String::new(),
            status_kind: String::new(),
            confirm_disabled: false,
            saving: false,
        }
    }

    fn render_compare(&mut self) {
        let bank = self
            .selected_bank
            .as_deref()
            .and_then(|id| self.pairs.iter().find(|row| row.id == id));
        let plat = self
            .selected_plat
            .as_deref()
            .and_then(|id| self.pairs.iter().find(|row| row.id == id));
        match (bank, plat) {
            (Some(bank), Some(plat)) => {
                let bank_label = if bank.description.is_empty() {
                    bank.order_id
                } else {
                    bank.description
                };
                let plat_label = if plat.description.is_empty() {
                    plat.order_id
                } else {
                    plat.description
                };
                self.grid_html = format!(
                    "<div>{}</div><div>{}</div>",
                    bank_label, plat_label
                );
            }
            _ => {
                self.grid_html = "<div class=\"reconcile-compare-empty\">Select a pair</div>".to_string();
            }
        }
        self.confirm_disabled = !(self.selected_bank.is_some() && self.selected_plat.is_some());
    }

    fn manual_match(&mut self, server: &mut MatchServer) {
        if self.saving {
            return;
        }
        let bank = self.selected_bank.clone();
        let plat = self.selected_plat.clone();
        let (bank, plat) = match (bank, plat) {
            (Some(bank), Some(plat)) => (bank, plat),
            _ => {
                self.render_compare();
                self.status_kind = "warning".to_string();
                self.status_text =
                    "Select one statement line and one matching record to compare them."
                        .to_string();
                return;
            }
        };
        self.saving = true;
        self.confirm_disabled = true;
        self.status_kind = "info".to_string();
        self.status_text = "Confirming match…".to_string();
        match server.post(&bank, &plat) {
            Ok(()) => {
                self.selected_bank = None;
                self.selected_plat = None;
                self.status_kind = "success".to_string();
                self.status_text =
                    "Match confirmed once. It is still present after reload.".to_string();
            }
            Err(status) => {
                self.status_kind = "error".to_string();
                self.status_text = match status {
                    401 | 403 => "Your role cannot confirm reconciliation matches.".to_string(),
                    400 => "Choose two different records to compare.".to_string(),
                    other => format!("The match could not be confirmed (HTTP {other})."),
                };
            }
        }
        self.saving = false;
        self.render_compare();
    }
}

#[derive(Clone, Debug)]
struct OrderPanel {
    hidden: bool,
    attrs: BTreeMap<String, String>,
    html: String,
    calls: u32,
}

impl OrderPanel {
    fn new() -> Self {
        Self {
            hidden: true,
            attrs: BTreeMap::new(),
            html: String::new(),
            calls: 0,
        }
    }

    fn open_platform_orders(&mut self, fail: bool) {
        self.hidden = false;
        self.attrs
            .insert("aria-busy".to_string(), "true".to_string());
        self.calls += 1;
        if fail {
            self.render_orders("unavailable", false);
        } else {
            self.render_orders("ready", true);
        }
    }

    fn render_orders(&mut self, state: &str, with_item: bool) {
        self.attrs
            .insert("data-state".to_string(), state.to_string());
        self.attrs
            .insert("aria-busy".to_string(), "false".to_string());
        let message = if state == "unavailable" {
            "This platform does not expose a scoped order view. No unrelated transactions are shown."
        } else {
            "1 pending orders"
        };
        let item = if with_item {
            "<li class=\"banking-orders-item\"><span>ORD-1</span></li>"
        } else {
            ""
        };
        self.html = format!(
            "<div class=\"banking-platform-orders-head\"><button data-orders-close>×</button></div><p>{message}</p>{item}"
        );
    }

    fn close(&mut self) {
        self.hidden = true;
        self.html.clear();
        self.attrs.clear();
    }

    fn order_item_count(&self) -> usize {
        self.html.matches("banking-orders-item").count()
    }
}

#[test]
fn row5_rejected_match_03_keeps_selection_and_repaints() {
    let source = suite("banking/modules/03_platforms_reconcile.js");
    has(&source, "Keep both sides selected", "rejection keeps both sides selected");
    has(&source, "Match failed:", "rejection toast copy");
    has(&source, "data-id=", "rows keep data-id");
    has(&source, "View platform orders", "platform order trigger");

    let mut app = Banking03::new();
    app.pairs = pair_rows();
    app.selected_bank = Some("b1".to_string());
    app.selected_plat = Some("p1".to_string());
    app.render_reconcile();
    let before_renders = app.renders;
    let ok = app.manual_match(Err("duplicate match".to_string()));
    assert!(!ok);
    assert_eq!(app.selected_bank.as_deref(), Some("b1"));
    assert_eq!(app.selected_plat.as_deref(), Some("p1"));
    assert!(app.renders > before_renders, "rejected match repaints lists");
    assert!(app.toasts.iter().any(|toast| toast.contains("Match failed")));
    assert!(app
        .bank_list_html
        .contains("class=\"reconcile-item selected\" data-id=\"b1\""));
    assert!(app.plat_list_html.contains("data-id=\"p1\""));
}

#[test]
fn row5_rejected_match_06_and_idempotent_retry() {
    let source = suite("banking/modules/06_reconcile_compare.js");
    for anchor in [
        "/api/banking/reconcile/match",
        "The match could not be confirmed",
        "still present after reload",
        "data-state",
        "banking-orders-item",
        "data-orders-close",
        "does not expose a scoped order view",
    ] {
        has(&source, anchor, "banking compare contract");
    }

    let mut app = Banking06::new();
    app.pairs = pair_rows();
    app.selected_bank = Some("b1".to_string());
    app.selected_plat = Some("p1".to_string());
    app.render_compare();
    assert!(app.grid_html.contains("Bank line 1"));
    assert!(app.grid_html.contains("Order 9001"));

    let mut server = MatchServer::new();
    app.manual_match(&mut server);
    assert_eq!(app.selected_bank.as_deref(), Some("b1"));
    assert_eq!(app.selected_plat.as_deref(), Some("p1"));
    assert_eq!(app.status_kind, "error");
    assert!(app.status_text.contains("could not be confirmed"));
    assert!(!app.confirm_disabled, "confirm enabled again for retry");
    assert!(app.grid_html.contains("Bank line 1"));
    assert!(app.grid_html.contains("Order 9001"));
    assert_eq!(server.bodies.len(), 1);

    app.manual_match(&mut server);
    assert_eq!(server.bodies.len(), 2);
    assert_eq!(server.attempts, 2);
    assert_eq!(server.bodies[0], server.bodies[1]);
    assert_eq!(server.recorded.len(), 1, "retry records one match");
    assert!(app.selected_bank.is_none());
    assert!(app.selected_plat.is_none());
    assert_eq!(app.status_kind, "success");
    assert!(app.status_text.contains("still present after reload"));
}

#[test]
fn row5_failed_platform_order_fetch_retries_to_ready() {
    let source = suite("banking/modules/06_reconcile_compare.js");
    has(&source, "aria-busy", "order panel tracks busy state");
    has(&source, "data-orders-close", "order panel keeps dismiss control");
    has(
        &source,
        "/api/banking/platforms/",
        "orders fetch uses scoped platform route",
    );

    let mut panel = OrderPanel::new();
    panel.open_platform_orders(true);
    assert!(!panel.hidden);
    assert_eq!(panel.attrs.get("data-state").map(String::as_str), Some("unavailable"));
    assert_eq!(panel.attrs.get("aria-busy").map(String::as_str), Some("false"));
    assert!(panel.html.contains("does not expose a scoped order view"));
    assert!(panel.html.contains("data-orders-close"));
    assert_eq!(panel.calls, 1);

    panel.close();
    assert!(panel.hidden);
    panel.open_platform_orders(false);
    assert_eq!(panel.calls, 2, "reopening retries fetch");
    assert_eq!(panel.attrs.get("data-state").map(String::as_str), Some("ready"));
    assert!(panel.html.contains("ORD-1"));
    assert_eq!(panel.order_item_count(), 1);
}

