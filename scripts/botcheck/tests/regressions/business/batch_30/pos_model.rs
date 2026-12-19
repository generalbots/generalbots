use serde_json::{json, Value};
use std::collections::HashMap;

pub const KEY: &str = "gb-pos-cart-recovery";

#[derive(Clone, Debug, PartialEq)]
pub struct CartLine {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub qty: i64,
}

#[derive(Clone, Debug)]
pub struct Product {
    pub id: String,
    pub sku: String,
    pub name: String,
    pub price: f64,
    pub stock: i64,
}

#[derive(Clone, Debug)]
pub struct PendingOrder {
    pub order: Value,
    pub at: i64,
}

#[derive(Clone, Debug)]
pub struct ApiCall {
    pub url: String,
    pub method: Option<String>,
    pub body: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct QtyEdit {
    pub remove: bool,
    pub qty: i64,
}

fn fixture_products() -> Vec<Product> {
    vec![
        Product {
            id: "p-amer".into(),
            sku: "AMER".into(),
            name: "Cafe Americano".into(),
            price: 3.0,
            stock: 5,
        },
        Product {
            id: "p-caf".into(),
            sku: "CAF".into(),
            name: "Cafe".into(),
            price: 4.5,
            stock: 5,
        },
        Product {
            id: "p-latte".into(),
            sku: "LATTE".into(),
            name: "Cafe Latte".into(),
            price: 5.0,
            stock: 5,
        },
    ]
}

fn to_cents(value: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    (value * 100.0).round() as i64
}

fn money(cents: i64) -> String {
    let whole = cents / 100;
    let fraction = (cents % 100).abs();
    format!("${whole}.{fraction:02}")
}

#[derive(Clone, Debug)]
pub struct PosApp {
    pub products: Vec<Product>,
    pub cart: Vec<CartLine>,
    pub payment_method: String,
    pub pending_order: Option<PendingOrder>,
    pub checkout_reference: Option<String>,
    pub receipt_for: Option<String>,
    pub submitting: bool,
    pub search_value: String,
    pub search_focused: bool,
    pub live_status: String,
    pub receipt_hidden: bool,
    pub cart_total: String,
    pub store: HashMap<String, String>,
    pub calls: Vec<ApiCall>,
    pub(crate) undo: Vec<Vec<CartLine>>,
    pub(crate) next_reference: u64,
}

impl PosApp {
    pub fn boot(store: HashMap<String, String>, orders: &[Value]) -> Self {
        let mut app = Self {
            products: Vec::new(),
            cart: Vec::new(),
            payment_method: "cash".into(),
            pending_order: None,
            checkout_reference: None,
            receipt_for: None,
            submitting: false,
            search_value: String::new(),
            search_focused: false,
            live_status: String::new(),
            receipt_hidden: true,
            cart_total: "$0.00".into(),
            store,
            calls: Vec::new(),
            undo: Vec::new(),
            next_reference: 0,
        };
        app.load_products();
        app.restore_cart(orders);
        app
    }

    pub(crate) fn load_products(&mut self) {
        self.products = fixture_products();
        self.calls.push(ApiCall {
            url: "/api/pos/products".into(),
            method: None,
            body: None,
        });
    }

    pub(crate) fn announce(&mut self, text: &str) {
        self.live_status = text.to_string();
    }

    pub(crate) fn snapshot(&mut self) {
        self.undo.push(self.cart.clone());
        if self.undo.len() > 20 {
            self.undo.remove(0);
        }
        self.checkout_reference = None;
    }

    fn line_cents(&self, price: f64, qty: i64) -> i64 {
        if qty <= 0 {
            return 0;
        }
        to_cents(price) * qty
    }

    pub(crate) fn cart_subtotal_cents(&self) -> i64 {
        self.cart
            .iter()
            .map(|line| self.line_cents(line.price, line.qty))
            .sum()
    }

    pub(crate) fn render_cart(&mut self) {
        let subtotal = self.cart_subtotal_cents();
        let tax = 0;
        let total = subtotal + tax;
        self.cart_total = money(total);
        self.persist_cart();
    }

    pub(crate) fn persist_cart(&mut self) {
        if self.cart.is_empty() && self.pending_order.is_none() {
            self.store.remove(KEY);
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
                    "qty": line.qty
                })
            })
            .collect();
        let pending = self.pending_order.as_ref().map(|pending| {
            json!({"order": pending.order.clone(), "at": pending.at})
        });
        let payload = json!({
            "version": 1,
            "cart": cart,
            "pendingOrder": pending,
            "checkoutReference": self.checkout_reference,
            "paymentMethod": self.payment_method
        });
        self.store.insert(KEY.to_string(), payload.to_string());
    }

    fn restore_cart(&mut self, orders: &[Value]) {
        let Some(raw) = self.store.get(KEY).cloned() else {
            return;
        };
        let data: Value = match serde_json::from_str(&raw) {
            Ok(value) => value,
            Err(_) => return,
        };
        let Some(cart_items) = data.get("cart").and_then(Value::as_array) else {
            return;
        };
        let mut restored = Vec::new();
        for item in cart_items {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            if id.starts_with("sample-")
                || item.get("sample").and_then(Value::as_bool) == Some(true)
            {
                continue;
            }
            let qty = item.get("qty").and_then(Value::as_f64).unwrap_or(0.0).floor();
            if !qty.is_finite() || qty <= 0.0 {
                continue;
            }
            restored.push(CartLine {
                id: id.to_string(),
                name: item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                price: item.get("price").and_then(Value::as_f64).unwrap_or(0.0),
                qty: qty as i64,
            });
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
        }
        if let Some(pending) = data.get("pendingOrder") {
            if let Some(order) = pending.get("order") {
                self.pending_order = Some(PendingOrder {
                    order: order.clone(),
                    at: pending.get("at").and_then(Value::as_f64).unwrap_or(0.0) as i64,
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
            self.check_sale_status(orders);
        } else {
            self.announce("Restored the cart from this window.");
        }
    }

    pub(crate) fn qty_bounds(&self, id: &str) -> Option<(i64, i64)> {
        let item = self.cart.iter().find(|item| item.id == id)?;
        let stock = self
            .products
            .iter()
            .find(|product| product.id == id)
            .map(|product| product.stock)
            .unwrap_or(0);
        let max = if stock > 0 { stock } else { item.qty.max(1) };
        Some((1, max))
    }

    pub(crate) fn qty_edit(&self, id: &str, raw: &str) -> Result<QtyEdit, String> {
        let Some((min, max)) = self.qty_bounds(id) else {
            return Err("missing".into());
        };
        let text = raw.trim();
        if text.is_empty() {
            return Err("blank".into());
        }
        let value: f64 = text.parse().map_err(|_| "integer".to_string())?;
        if !value.is_finite()
            || value.fract() != 0.0
            || value.abs() > 9_007_199_254_740_991.0
        {
            return Err("integer".into());
        }
        if value == 0.0 {
            return Ok(QtyEdit {
                remove: true,
                qty: 0,
            });
        }
        if value < min as f64 || value > max as f64 {
            return Err("range".into());
        }
        Ok(QtyEdit {
            remove: false,
            qty: value as i64,
        })
    }
}
