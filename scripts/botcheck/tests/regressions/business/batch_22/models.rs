use crate::business::batch_22::folder_root::helpers::format_rate;
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Revealed {
    pub item_id: String,
    pub password: String,
}

#[derive(Clone, Debug)]
pub struct VaultModel {
    pub selected_id: Option<String>,
    pub revealed: Option<Revealed>,
    pub hide_timer: Option<u32>,
    pub reveal_generation: u64,
    pub draws: u32,
    pub cleared: Vec<u32>,
    pub observers: usize,
    pub visibility_listeners: usize,
    pub pagehide_listeners: usize,
    pub document_hidden: bool,
    pub host_hidden: bool,
    pub host_display_none: bool,
    pub reveal_requests: Vec<(String, Option<String>)>,
    pub step_up_token: Option<String>,
}

impl VaultModel {
    pub fn new() -> Self {
        Self {
            selected_id: None,
            revealed: None,
            hide_timer: None,
            reveal_generation: 0,
            draws: 0,
            cleared: Vec::new(),
            observers: 1,
            visibility_listeners: 1,
            pagehide_listeners: 1,
            document_hidden: false,
            host_hidden: false,
            host_display_none: false,
            reveal_requests: Vec::new(),
            step_up_token: None,
        }
    }

    pub fn show_secret(&mut self) {
        self.selected_id = Some("item-1".to_string());
        self.revealed = Some(Revealed {
            item_id: "item-1".to_string(),
            password: "s3cret".to_string(),
        });
    }

    fn has_sensitive_state(&self) -> bool {
        self.selected_id.is_some() || self.revealed.is_some() || self.hide_timer.is_some()
    }

    pub fn clear_reveal(&mut self) {
        self.reveal_generation += 1;
        if let Some(id) = self.hide_timer.take() {
            self.cleared.push(id);
        }
        self.revealed = None;
        self.draws += 1;
    }

    pub fn mask_sensitive(&mut self) {
        if self.has_sensitive_state() {
            self.clear_reveal();
        }
    }

    pub fn close_window(&mut self, id: &str) {
        if id == "vault" || id.starts_with("vault-") {
            self.mask_sensitive();
        }
    }

    pub fn visibility_changed(&mut self) {
        if self.document_hidden {
            self.mask_sensitive();
        }
    }

    pub fn observer_callback(&mut self) {
        if self.host_hidden || self.host_display_none {
            self.mask_sensitive();
        }
    }

    pub fn pagehide(&mut self) {
        self.mask_sensitive();
    }

    pub fn begin_reveal(&mut self, item_id: &str) -> u64 {
        self.reveal_requests
            .push((item_id.to_string(), self.step_up_token.clone()));
        self.reveal_generation
    }

    pub fn settle_reveal(&mut self, captured_generation: u64, item_id: &str, password: &str) -> bool {
        if captured_generation != self.reveal_generation {
            return false;
        }
        if self.selected_id.as_deref() != Some(item_id) {
            return false;
        }
        self.revealed = Some(Revealed {
            item_id: item_id.to_string(),
            password: password.to_string(),
        });
        self.hide_timer = Some(50);
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PluginCall {
    pub url: String,
    pub method: String,
    pub credentials: String,
    pub body_is_form_data: bool,
    pub manifest_name: String,
    pub manifest_value: String,
}

#[derive(Clone, Debug)]
pub struct PluginWorkflow {
    pub signing: Option<String>,
    pub support: String,
    pub upload_disabled: bool,
    pub upload_aria_disabled: String,
    pub upload_title: Option<String>,
    pub install_disabled: bool,
    pub calls: Vec<PluginCall>,
    pub status_message: String,
    pub status_kind: Option<String>,
    pub status_role: Option<String>,
    pub status_html: String,
    pub preview_hidden: bool,
    pub list_html: String,
    pub list_marker: Option<String>,
    pub list_replaced: bool,
    pub input_value: String,
    pending_file: Option<(String, String)>,
}

impl PluginWorkflow {
    pub fn new(signing: Option<&str>, support: Option<&str>) -> Self {
        let mut model = Self {
            signing: signing.map(str::to_string),
            support: support.unwrap_or("supported").to_string(),
            upload_disabled: true,
            upload_aria_disabled: "true".to_string(),
            upload_title: Some("Plugin signing is not configured".to_string()),
            install_disabled: true,
            calls: Vec::new(),
            status_message: String::new(),
            status_kind: None,
            status_role: None,
            status_html: String::new(),
            preview_hidden: true,
            list_html: "<div id=\"plugin-list\"></div>".to_string(),
            list_marker: None,
            list_replaced: false,
            input_value: String::new(),
            pending_file: None,
        };
        model.sync_signing_state();
        model
    }

    pub fn signing_missing(&self) -> bool {
        self.signing.as_deref() != Some("configured")
    }

    pub fn sync_signing_state(&mut self) {
        let missing = self.signing_missing();
        self.upload_disabled = missing;
        self.upload_aria_disabled = if missing { "true" } else { "false" }.to_string();
        self.upload_title = if missing {
            Some("Plugin signing is not configured".to_string())
        } else {
            None
        };
        if missing {
            self.install_disabled = true;
        }
    }

    pub fn set_list_signing(&mut self, signing: Option<&str>) {
        self.signing = signing.map(str::to_string);
        self.sync_signing_state();
    }

    pub fn choose_file(&mut self, name: &str, text: &str) {
        if self.signing_missing() {
            self.status_message = "Plugin signing is not configured on the server".to_string();
            self.status_kind = Some("error".to_string());
            self.status_role = Some("alert".to_string());
            self.status_html = format!(
                "<div class=\"alert alert-error\" role=\"alert\">{}</div>",
                self.status_message
            );
            self.input_value.clear();
            self.pending_file = None;
            return;
        }
        self.pending_file = Some((name.to_string(), text.to_string()));
        self.preview_hidden = false;
        self.install_disabled = false;
        self.status_message.clear();
        self.status_kind = None;
        self.status_role = None;
        self.status_html.clear();
    }

    pub fn install_click(&mut self, accepted: bool) {
        if self.signing_missing() || self.install_disabled {
            return;
        }
        let name = self
            .pending_file
            .as_ref()
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        self.calls.push(PluginCall {
            url: "/api/ui/plugins/upload".to_string(),
            method: "POST".to_string(),
            credentials: "same-origin".to_string(),
            body_is_form_data: true,
            manifest_name: "manifest".to_string(),
            manifest_value: name,
        });
        if accepted {
            self.list_replaced = true;
            self.list_marker = Some("installed".to_string());
            self.list_html = "<div id=\"plugin-list\" data-signing=\"configured\" data-support=\"supported\" data-plugin-upload=\"installed\"><div class=\"plugin-card\" data-plugin-name=\"acme\" data-plugin-version=\"1.2.3\" data-plugin-status=\"disabled\"><span class=\"plugin-name\">Acme</span></div></div>".to_string();
            self.status_message = "Plugin installed".to_string();
            self.status_kind = Some("success".to_string());
            self.status_role = Some("status".to_string());
            self.status_html = "<div class=\"alert alert-success\" role=\"status\">Plugin installed</div>".to_string();
            self.preview_hidden = true;
            self.install_disabled = true;
        } else {
            self.list_replaced = false;
            self.status_message =
                "The server did not accept the manifest. Nothing was installed.".to_string();
            self.status_kind = Some("error".to_string());
            self.status_role = Some("alert".to_string());
            self.status_html = format!(
                "<div class=\"alert alert-error\" role=\"alert\">{}</div>",
                self.status_message
            );
            self.preview_hidden = false;
            self.install_disabled = false;
        }
    }
}

#[derive(Clone, Debug)]
pub struct CartItem {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub qty: i64,
}

#[derive(Clone, Debug)]
pub struct PosCall {
    pub url: String,
    pub method: String,
    pub body: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct PosModel {
    pub catalog_state: String,
    pub tax_rate: f64,
    pub subtotal_label: String,
    pub tax_label: String,
    pub cart: Vec<CartItem>,
    pub tax_display: String,
    pub total_display: String,
    pub submitting: bool,
    pub pending_order: Option<Value>,
    pub receipt_for: Option<String>,
    pub calls: Vec<PosCall>,
    pub defer_orders: bool,
    pub settled_orders: u32,
}

impl PosModel {
    fn valid_rate(value: f64) -> bool {
        value.is_finite() && value >= 0.0
    }

    pub fn new(rate: Option<f64>, stored: Option<f64>, defer_orders: bool) -> Self {
        let tax_rate = match rate.filter(|value| Self::valid_rate(*value)) {
            Some(value) => value.min(100.0),
            None => stored
                .filter(|value| Self::valid_rate(*value))
                .unwrap_or(0.0)
                .min(100.0),
        };
        let mut model = Self {
            catalog_state: "ready".to_string(),
            tax_rate,
            subtotal_label: "Subtotal".to_string(),
            tax_label: "Tax".to_string(),
            cart: Vec::new(),
            tax_display: "$0.00".to_string(),
            total_display: "$0.00".to_string(),
            submitting: false,
            pending_order: None,
            receipt_for: None,
            calls: Vec::new(),
            defer_orders,
            settled_orders: 0,
        };
        model.update_tax_label();
        model
    }

    pub fn update_tax_label(&mut self) {
        if self.tax_rate > 0.0 {
            self.tax_label = format!("Tax ({}%)", format_rate(self.tax_rate));
        } else {
            self.tax_label = "Tax".to_string();
        }
    }

    pub fn tax_cents(&self, subtotal_cents: i64) -> i64 {
        (subtotal_cents as f64 * self.tax_rate / 100.0).round() as i64
    }

    pub fn cart_subtotal_cents(&self) -> i64 {
        self.cart
            .iter()
            .map(|item| (item.price * 100.0).round() as i64 * item.qty)
            .sum()
    }

    pub fn add_to_cart(&mut self, id: &str) {
        if id != "p1" {
            return;
        }
        if self.cart.iter().any(|item| item.id == id) {
            return;
        }
        self.cart.push(CartItem {
            id: "p1".to_string(),
            name: "Cafe".to_string(),
            price: 10.0,
            qty: 1,
        });
        self.render_cart();
    }

    pub fn render_cart(&mut self) {
        let subtotal = self.cart_subtotal_cents();
        let tax = self.tax_cents(subtotal);
        let total = subtotal + tax;
        self.tax_display = format!("${:.2}", tax as f64 / 100.0);
        self.total_display = format!("${:.2}", total as f64 / 100.0);
    }

    pub fn build_order(&self) -> Value {
        let subtotal = self.cart_subtotal_cents();
        let tax = self.tax_cents(subtotal);
        let total = subtotal + tax;
        let items: Vec<Value> = self
            .cart
            .iter()
            .map(|item| {
                json!({
                    "product_id": item.id,
                    "quantity": item.qty,
                    "unit_price": format!("{:.2}", item.price),
                })
            })
            .collect();
        json!({
            "items": items,
            "payment_method": "cash",
            "subtotal": subtotal as f64 / 100.0,
            "tax": tax as f64 / 100.0,
            "total": total as f64 / 100.0,
        })
    }

    pub fn confirm_order(&mut self) -> bool {
        if self.cart.is_empty() || self.submitting {
            return false;
        }
        self.submitting = true;
        let order = self.build_order();
        self.settled_orders += 1;
        self.calls.push(PosCall {
            url: "/api/pos/orders".to_string(),
            method: "POST".to_string(),
            body: Some(order.clone()),
        });
        if self.defer_orders {
            self.pending_order = Some(order);
        } else {
            self.complete_order();
        }
        true
    }

    pub fn settle_deferred(&mut self) {
        if self.pending_order.is_some() {
            self.complete_order();
        }
    }

    fn complete_order(&mut self) {
        self.submitting = false;
        self.pending_order = None;
        self.cart.clear();
        self.receipt_for = Some("ord-1".to_string());
    }
}
