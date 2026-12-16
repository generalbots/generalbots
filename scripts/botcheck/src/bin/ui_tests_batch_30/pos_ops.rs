use super::pos_model::{ApiCall, CartLine, PosApp};
use serde_json::{json, Value};

impl PosApp {
    pub fn add_to_cart(&mut self, id: &str) {
        if self.pending_order.is_some() {
            self.announce("Check the pending sale status before changing this cart.");
            return;
        }
        let Some(product) = self.products.iter().find(|product| product.id == id).cloned() else {
            return;
        };
        if product.stock <= 0 {
            return;
        }
        self.snapshot();
        if let Some(line) = self.cart.iter_mut().find(|line| line.id == id) {
            if line.qty < product.stock {
                line.qty += 1;
            }
        } else {
            self.cart.push(CartLine {
                id: product.id,
                name: product.name,
                price: product.price,
                qty: 1,
            });
        }
        self.render_cart();
    }

    pub fn remove_from_cart(&mut self, id: &str) {
        if self.pending_order.is_some() {
            self.announce("Check the pending sale status before changing this cart.");
            return;
        }
        if !self.cart.iter().any(|line| line.id == id) {
            return;
        }
        self.snapshot();
        self.cart.retain(|line| line.id != id);
        self.render_cart();
    }

    pub fn set_qty(&mut self, id: &str, raw: &str) -> Result<(), String> {
        if self.pending_order.is_some() {
            self.announce("Check the pending sale status before changing this cart.");
            return Ok(());
        }
        if !self.cart.iter().any(|line| line.id == id) {
            return Ok(());
        }
        let edit = match self.qty_edit(id, raw) {
            Ok(edit) => edit,
            Err(_) => {
                let name = self
                    .cart
                    .iter()
                    .find(|line| line.id == id)
                    .map(|line| line.name.clone())
                    .unwrap_or_default();
                let (min, max) = self.qty_bounds(id).unwrap_or((1, 1));
                self.announce(&format!(
                    "{name}: enter a whole number from {min} to {max}."
                ));
                return Ok(());
            }
        };
        self.snapshot();
        if edit.remove {
            self.cart.retain(|line| line.id != id);
            self.render_cart();
            return Ok(());
        }
        if let Some(line) = self.cart.iter_mut().find(|line| line.id == id) {
            line.qty = edit.qty;
        }
        self.render_cart();
        Ok(())
    }

    pub fn undo_cart(&mut self) {
        if self.pending_order.is_some() {
            self.announce("Check the pending sale status before changing this cart.");
            return;
        }
        let Some(previous) = self.undo.pop() else {
            return;
        };
        self.cart = previous;
        self.checkout_reference = None;
        self.render_cart();
        self.announce("Last cart change undone.");
    }

    pub fn submit_scan(&mut self) {
        let raw = self.search_value.trim().to_string();
        if raw.is_empty() {
            return;
        }
        let needle = raw.to_lowercase();
        let exact_sku = self
            .products
            .iter()
            .find(|product| product.sku.to_lowercase() == needle)
            .cloned();
        let chosen = exact_sku.or_else(|| {
            self.products
                .iter()
                .find(|product| {
                    product.name.to_lowercase().contains(&needle)
                        || product.sku.to_lowercase().contains(&needle)
                })
                .cloned()
        });
        let Some(product) = chosen else {
            self.announce(&format!("No product matches {raw}."));
            return;
        };
        if product.stock <= 0 {
            self.announce(&format!("Out of stock — {}", product.name));
            return;
        }
        self.add_to_cart(&product.id);
    }

    pub fn build_order(&mut self) -> Value {
        if self.checkout_reference.is_none() {
            self.next_reference += 1;
            self.checkout_reference = Some(format!("pos-ref-{}", self.next_reference));
        }
        let subtotal_cents = self.cart_subtotal_cents();
        let tax_cents = 0;
        let items: Vec<Value> = self
            .cart
            .iter()
            .map(|line| {
                json!({
                    "product_id": line.id,
                    "quantity": line.qty,
                    "unit_price": format!("{:.2}", line.price)
                })
            })
            .collect();
        let reference = self.checkout_reference.clone().unwrap_or_default();
        json!({
            "items": items,
            "payment_method": self.payment_method.clone(),
            "subtotal": subtotal_cents as f64 / 100.0,
            "tax": tax_cents as f64 / 100.0,
            "total": (subtotal_cents + tax_cents) as f64 / 100.0,
            "client_reference": reference
        })
    }

    pub fn confirm_order(&mut self, orders: &[Value]) {
        if self.cart.is_empty() || self.submitting {
            return;
        }
        if self.pending_order.is_some() {
            self.check_sale_status(orders);
            if self.pending_order.is_some() {
                return;
            }
        }
        self.submitting = true;
        let order = self.build_order();
        self.calls.push(ApiCall {
            url: "/api/pos/orders".into(),
            method: Some("POST".into()),
            body: Some(order.to_string()),
        });
        self.mark_sold("ord-new");
        self.submitting = false;
    }

    pub fn check_sale_status(&mut self, orders: &[Value]) {
        let Some(pending) = self.pending_order.clone() else {
            return;
        };
        let reference = pending
            .order
            .get("client_reference")
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| self.checkout_reference.clone());
        let url = match reference.as_deref() {
            Some(value) if !value.is_empty() => {
                format!("/api/pos/orders?client_reference={value}")
            }
            _ => "/api/pos/orders".into(),
        };
        self.calls.push(ApiCall {
            url,
            method: None,
            body: None,
        });
        let match_order = reference.as_deref().and_then(|reference| {
            orders.iter().find(|order| {
                order.get("client_reference").and_then(Value::as_str) == Some(reference)
            })
        });
        let match_order = match_order.or_else(|| {
            let wanted = pending.order.get("total").and_then(Value::as_f64)?;
            orders.iter().find(|order| {
                let total = order
                    .get("total")
                    .and_then(|value| {
                        value
                            .as_f64()
                            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
                    })
                    .unwrap_or(f64::NAN);
                total.is_finite() && (total - wanted).abs() < 0.005
            })
        });
        if let Some(order) = match_order {
            let id = order
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            self.mark_sold(&id);
            return;
        }
        self.pending_order = None;
        self.render_cart();
        self.announce("No sale was found for this cart. You can retry the confirmation.");
    }

    fn mark_sold(&mut self, order_id: &str) {
        let key = if order_id.is_empty() {
            "pending".to_string()
        } else {
            order_id.to_string()
        };
        if self.receipt_for.as_deref() == Some(key.as_str()) {
            return;
        }
        self.receipt_for = Some(key);
        self.pending_order = None;
        self.cart.clear();
        self.render_cart();
        self.load_products();
        self.receipt_hidden = false;
        self.announce("Sale recorded.");
    }

    pub fn handle_shortcut(
        &mut self,
        key: &str,
        target_tag: &str,
        target_role: &str,
        content_editable: bool,
        ctrl: bool,
        meta: bool,
        alt: bool,
    ) -> bool {
        let tag = target_tag.to_lowercase();
        let role = target_role.to_lowercase();
        let editing = tag == "input" || tag == "textarea" || tag == "select" || content_editable;
        if editing {
            return false;
        }
        if key == "/" || key == "F2" {
            self.search_focused = true;
            return true;
        }
        if key == "Escape" {
            self.search_value.clear();
            self.search_focused = true;
            return true;
        }
        if tag == "button" || tag == "a" || role == "button" || role == "link" {
            return false;
        }
        if ctrl || meta || alt {
            return false;
        }
        if key.chars().count() != 1 {
            return false;
        }
        self.search_focused = true;
        self.search_value.push_str(key);
        true
    }
}
