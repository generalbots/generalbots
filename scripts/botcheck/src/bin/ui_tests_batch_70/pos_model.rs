use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const RECOVERY_KEY: &str = "gb-pos-cart-recovery";

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub qty: i32,
    pub sample: bool,
}

#[derive(Clone, Debug)]
pub struct Product {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub stock: i32,
}

#[derive(Clone, Debug)]
pub struct UndoEntry {
    pub cart: Vec<Line>,
    pub mode: String,
}

#[derive(Clone, Debug)]
struct SampleBackup {
    products: Vec<Product>,
    cart: Vec<Line>,
    payment_method: String,
    checkout_reference: Option<String>,
    undo: Vec<UndoEntry>,
}

#[derive(Clone, Debug)]
pub struct OrderRef {
    pub client_reference: String,
    pub total: f64,
}

#[derive(Clone, Debug)]
pub struct PendingOrder {
    pub order: OrderRef,
    pub at: u64,
}

#[derive(Clone, Debug)]
pub struct Order {
    pub id: String,
    pub total: f64,
    pub client_reference: String,
}

#[derive(Clone, Debug)]
pub struct PosCall {
    pub url: String,
    pub method: String,
}

pub struct PosApp {
    pub products: Vec<Product>,
    pub cart: Vec<Line>,
    pub payment_method: String,
    pub submitting: bool,
    pub sample_mode: bool,
    sample_backup: Option<SampleBackup>,
    pub pending_order: Option<PendingOrder>,
    pub receipt_for: Option<String>,
    pub checkout_reference: Option<String>,
    pub undo: Vec<UndoEntry>,
    pub store: BTreeMap<String, String>,
    pub calls: Vec<PosCall>,
    pub orders: Vec<Order>,
    pub receipt_hidden: bool,
    pub live_status: String,
    pub active_pay: String,
    pub confirm_disabled: bool,
    pub undo_disabled: bool,
    pub total_text: String,
}

fn is_sample_line(line: &Line) -> bool {
    line.sample || line.id.starts_with("sample-")
}

fn to_cents(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

fn money(cents: i64) -> String {
    format!("${}.{:02}", cents / 100, (cents % 100).abs())
}

impl PosApp {
    pub fn boot(store: BTreeMap<String, String>, orders: Vec<Order>) -> Self {
        let products = vec![
            Product {
                id: "p-amer".to_string(),
                name: "Cafe Americano".to_string(),
                price: 4.0,
                stock: 10,
            },
            Product {
                id: "p-caf".to_string(),
                name: "Cafe".to_string(),
                price: 4.5,
                stock: 5,
            },
        ];
        let mut app = Self {
            products,
            cart: Vec::new(),
            payment_method: "cash".to_string(),
            submitting: false,
            sample_mode: false,
            sample_backup: None,
            pending_order: None,
            receipt_for: None,
            checkout_reference: None,
            undo: Vec::new(),
            store,
            calls: vec![PosCall {
                url: "/api/pos/products".to_string(),
                method: "GET".to_string(),
            }],
            orders,
            receipt_hidden: true,
            live_status: String::new(),
            active_pay: "cash".to_string(),
            confirm_disabled: true,
            undo_disabled: true,
            total_text: "$0.00".to_string(),
        };
        app.restore_cart();
        app.render_cart();
        app
    }

    fn announce(&mut self, message: &str) {
        self.live_status = message.to_string();
    }

    fn subtotal_cents(&self) -> i64 {
        self.cart
            .iter()
            .map(|line| to_cents(line.price) * i64::from(line.qty.max(0)))
            .sum()
    }

    pub fn render_cart(&mut self) {
        let cents = self.subtotal_cents();
        self.total_text = money(cents);
        let demo = self.sample_mode || self.cart.iter().any(is_sample_line);
        self.confirm_disabled = demo || self.cart.is_empty();
        self.undo_disabled = self.undo.is_empty();
        self.persist_cart();
    }

    fn sync_undo(&mut self) {
        self.undo_disabled = self.undo.is_empty();
    }

    fn snapshot(&mut self) {
        let mode = if self.sample_mode { "sample" } else { "normal" };
        self.undo.push(UndoEntry {
            cart: self.cart.clone(),
            mode: mode.to_string(),
        });
        if self.undo.len() > 20 {
            self.undo.remove(0);
        }
        self.checkout_reference = None;
    }

    pub fn add_to_cart(&mut self, id: &str) {
        if self.pending_order.is_some() {
            self.announce("Check the pending sale status before changing this cart.");
            return;
        }
        let product = match self.products.iter().find(|item| item.id == id) {
            Some(value) if value.stock > 0 => value.clone(),
            _ => return,
        };
        self.snapshot();
        let mut found = false;
        for line in &mut self.cart {
            if line.id == id {
                found = true;
                if line.qty < product.stock {
                    line.qty += 1;
                }
                if self.sample_mode {
                    line.sample = true;
                }
                break;
            }
        }
        if !found {
            self.cart.push(Line {
                id: product.id.clone(),
                name: product.name.clone(),
                price: product.price,
                qty: 1,
                sample: self.sample_mode,
            });
        }
        self.render_cart();
    }

    pub fn set_payment(&mut self, method: &str) {
        self.payment_method = method.to_string();
        self.active_pay = method.to_string();
        self.persist_cart();
    }

    pub fn undo_cart(&mut self) {
        if self.pending_order.is_some() {
            self.announce("Check the pending sale status before changing this cart.");
            return;
        }
        let mode = if self.sample_mode { "sample" } else { "normal" };
        let mut previous: Option<UndoEntry> = None;
        while let Some(candidate) = self.undo.pop() {
            if candidate.mode == mode {
                previous = Some(candidate);
                break;
            }
        }
        let entry = match previous {
            Some(value) => value,
            None => {
                self.sync_undo();
                return;
            }
        };
        let mut cart = entry.cart;
        if mode == "normal" {
            cart.retain(|line| !is_sample_line(line));
        }
        self.cart = cart;
        self.checkout_reference = None;
        self.render_cart();
        self.announce("Last cart change undone.");
    }

    fn persist_cart(&mut self) {
        if self.sample_mode {
            return;
        }
        if self.cart.is_empty() && self.pending_order.is_none() {
            self.store.remove(RECOVERY_KEY);
            return;
        }
        let cart: Vec<Value> = self
            .cart
            .iter()
            .map(|line| {
                json!({
                    "id": line.id,
                    "name": line.name,
                    "price": line.price,
                    "qty": line.qty,
                    "sample": line.sample
                })
            })
            .collect();
        let pending = match &self.pending_order {
            Some(value) => json!({
                "order": {
                    "client_reference": value.order.client_reference,
                    "total": value.order.total
                },
                "at": value.at
            }),
            None => Value::Null,
        };
        let payload = json!({
            "version": 1,
            "cart": cart,
            "pendingOrder": pending,
            "checkoutReference": self.checkout_reference,
            "paymentMethod": self.payment_method
        });
        self.store
            .insert(RECOVERY_KEY.to_string(), payload.to_string());
    }

    fn restore_cart(&mut self) {
        let raw = match self.store.get(RECOVERY_KEY) {
            Some(value) => value.clone(),
            None => return,
        };
        let data: Value = match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(_) => return,
        };
        let list = match data.get("cart").and_then(Value::as_array) {
            Some(value) => value.clone(),
            None => return,
        };
        let mut restored = Vec::new();
        for item in &list {
            if let Some(line) = restored_line(item) {
                restored.push(line);
            }
        }
        if !restored.is_empty() {
            self.cart = restored;
        }
        if let Some(reference) = data
            .get("checkoutReference")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            self.checkout_reference = Some(reference.to_string());
        }
        if let Some(method) = data
            .get("paymentMethod")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        {
            self.payment_method = method.to_string();
            self.active_pay = method.to_string();
        }
        if let Some(pending) = data.get("pendingOrder").and_then(Value::as_object) {
            if let Some(order) = pending.get("order").and_then(Value::as_object) {
                let reference = order
                    .get("client_reference")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let total = order.get("total").and_then(Value::as_f64).unwrap_or(0.0);
                let at = pending.get("at").and_then(Value::as_u64).unwrap_or(0);
                self.pending_order = Some(PendingOrder {
                    order: OrderRef {
                        client_reference: reference,
                        total,
                    },
                    at,
                });
            }
        }
        if self.cart.is_empty() && self.pending_order.is_none() {
            return;
        }
        self.render_cart();
        if self.pending_order.is_some() {
            self.announce(
                "An unconfirmed sale was restored. Check its status before charging again.",
            );
        } else {
            self.announce("Restored the cart from this window.");
        }
    }

    pub fn check_sale_status(&mut self) {
        let pending = match &self.pending_order {
            Some(value) => value.clone(),
            None => return,
        };
        let reference = if !pending.order.client_reference.is_empty() {
            pending.order.client_reference.clone()
        } else {
            self.checkout_reference.clone().unwrap_or_default()
        };
        let url = if reference.is_empty() {
            "/api/pos/orders".to_string()
        } else {
            format!("/api/pos/orders?client_reference={reference}")
        };
        self.calls.push(PosCall {
            url,
            method: "GET".to_string(),
        });
        let matched_reference = if reference.is_empty() {
            None
        } else {
            self.orders
                .iter()
                .find(|order| order.client_reference == reference)
                .cloned()
        };
        let matched = match matched_reference {
            Some(order) => Some(order),
            None => self
                .orders
                .iter()
                .find(|order| (order.total - pending.order.total).abs() < 0.005)
                .cloned(),
        };
        match matched {
            Some(order) => self.mark_sold(&order.id),
            None => {
                self.pending_order = None;
                self.persist_cart();
                self.render_cart();
                self.announce("No sale was found for this cart. You can retry the confirmation.");
            }
        }
    }

    fn mark_sold(&mut self, order_id: &str) {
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

fn restored_line(item: &Value) -> Option<Line> {
    let id = item.get("id")?.as_str()?.to_string();
    if id.starts_with("sample-") || item.get("sample").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let qty_value = item.get("qty").and_then(Value::as_f64)?;
    if !qty_value.is_finite() || qty_value <= 0.0 {
        return None;
    }
    let qty = qty_value.floor() as i32;
    let name = item
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let price = item.get("price").and_then(Value::as_f64).unwrap_or(0.0);
    Some(Line {
        id,
        name,
        price,
        qty,
        sample: false,
    })
}
