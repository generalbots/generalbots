use super::*;

impl PosApp {
    pub(super) fn mark_sold(&mut self, order_id: &str) {
        self.undo.clear();
        self.checkout_reference = None;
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
        self.receipt_hidden = false;
        self.announce("Sale recorded.");
    }

    pub fn toggle_sample_mode(&mut self) {
        if self.submitting || self.pending_order.is_some() {
            self.announce("Check the pending sale status before switching sample mode.");
            return;
        }
        if !self.sample_mode {
            self.sample_backup = Some(SampleBackup {
                products: self.products.clone(),
                cart: self.cart.clone(),
                payment_method: self.payment_method.clone(),
                checkout_reference: self.checkout_reference.clone(),
                undo: self.undo.clone(),
            });
            self.undo.clear();
            self.sample_mode = true;
            self.cart.clear();
            self.checkout_reference = None;
            self.products = vec![
                Product {
                    id: "sample-1".to_string(),
                    name: "Sample product 1".to_string(),
                    price: 9.9,
                    stock: 10,
                },
                Product {
                    id: "sample-2".to_string(),
                    name: "Sample product 2".to_string(),
                    price: 4.5,
                    stock: 5,
                },
            ];
            self.render_cart();
            self.announce(
                "Sample mode is on: these products are synthetic and no sale is recorded.",
            );
        } else {
            let saved = match self.sample_backup.take() {
                Some(value) => value,
                None => SampleBackup {
                    products: Vec::new(),
                    cart: Vec::new(),
                    payment_method: "cash".to_string(),
                    checkout_reference: None,
                    undo: Vec::new(),
                },
            };
            self.sample_mode = false;
            self.products = saved.products;
            self.cart = saved
                .cart
                .into_iter()
                .filter(|line| !is_sample_line(line))
                .collect();
            self.payment_method = if saved.payment_method.is_empty() {
                "cash".to_string()
            } else {
                saved.payment_method.clone()
            };
            self.active_pay = self.payment_method.clone();
            self.checkout_reference = saved.checkout_reference;
            self.undo = saved
                .undo
                .into_iter()
                .filter(|entry| entry.mode != "sample")
                .collect();
            self.render_cart();
            self.announce("Sample mode is off. The previous basket was restored.");
        }
    }

    pub fn confirm_order(&mut self) {
        if !self.sample_mode && self.cart.iter().any(is_sample_line) {
            self.announce("Sample lines cannot be confirmed. Exit sample mode first.");
            self.render_cart();
            return;
        }
        if self.cart.is_empty() || self.submitting {
            return;
        }
        if self.sample_mode {
            self.announce(
                "Sample mode is on: these products are synthetic and no sale is recorded.",
            );
            return;
        }
        if self.pending_order.is_some() {
            self.check_sale_status();
            if self.pending_order.is_some() {
                return;
            }
        }
        if self.checkout_reference.is_none() {
            self.checkout_reference = Some("pos-generated".to_string());
        }
        self.submitting = true;
        self.calls.push(PosCall {
            url: "/api/pos/orders".to_string(),
            method: "POST".to_string(),
        });
        self.submitting = false;
    }

    pub fn posts(&self) -> usize {
        self.calls
            .iter()
            .filter(|call| call.url.ends_with("/api/pos/orders") && call.method == "POST")
            .count()
    }

    pub fn stored_cart_ids(&self) -> Vec<String> {
        let raw = match self.store.get(RECOVERY_KEY) {
            Some(value) => value,
            None => return Vec::new(),
        };
        let parsed: Value = match serde_json::from_str(raw) {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
        parsed
            .get("cart")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get("id").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }
}
