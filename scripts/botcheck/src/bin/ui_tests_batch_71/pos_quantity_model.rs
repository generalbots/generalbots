use serde_json::{json, Value};
use std::collections::BTreeMap;
pub const RECOVERY_KEY: &str = "gb-pos-cart-recovery";
#[derive(Clone, Debug)] pub struct Product {
    pub id: String,
    pub name: String,
    pub price_cents: i64,
    pub stock: i64,
}
#[derive(Clone, Debug)] pub struct CartLine {
    pub id: String,
    pub name: String,
    pub price_cents: i64,
    pub qty: i64,
}
#[derive(Clone, Debug)] pub struct QtyNodes {
    pub input_value: String,
    pub attrs: BTreeMap<String, String>,
    pub hint: String,
    pub error_hidden: bool,
    pub error_text: String,
}
impl QtyNodes {
    pub fn new() -> Self {
        Self {
            input_value: String::new(),
            attrs: BTreeMap::new(),
            hint: String::new(),
            error_hidden: false,
            error_text: String::new(),
        }
    }
}
#[derive(Clone, Debug)] pub struct QtyEdit {
    pub ok: bool,
    pub qty: i64,
    pub remove: bool,
    pub reason: &'static str,
    pub min: i64,
    pub max: i64,
}
pub struct PosModel {
    pub products: Vec<Product>,
    pub cart: Vec<CartLine>,
    pub store: BTreeMap<String, String>,
    pub undo: Vec<Vec<CartLine>>,
    pub pending_qty: Option<String>,
    pub live_status: String,
    pub confirm_disabled: bool,
    pub total_text: String,
    pub nodes: BTreeMap<String, QtyNodes>,
    pub order_posts: usize,
}
impl PosModel {
    pub fn new() -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert("p-amer".to_string(), QtyNodes::new());
        Self {
            products: vec![
                Product {
                    id: "p-amer".to_string(),
                    name: "Cafe Americano".to_string(),
                    price_cents: 400,
                    stock: 5,
                },
                Product {
                    id: "p-caf".to_string(),
                    name: "Cafe".to_string(),
                    price_cents: 450,
                    stock: 5,
                },
                Product {
                    id: "p-latte".to_string(),
                    name: "Cafe Latte".to_string(),
                    price_cents: 500,
                    stock: 5,
                },
            ],
            cart: Vec::new(),
            store: BTreeMap::new(),
            undo: Vec::new(),
            pending_qty: None,
            live_status: String::new(),
            confirm_disabled: true,
            total_text: "$0.00".to_string(),
            nodes,
            order_posts: 0,
        }
    }
    pub fn product(&self, id: &str) -> Option<&Product> {
        self.products.iter().find(|product| product.id == id)
    }
    pub fn line_index(&self, id: &str) -> Option<usize> {
        self.cart.iter().position(|item| item.id == id)
    }
    pub fn line_name(&self, id: &str) -> String {
        match self.cart.iter().find(|item| item.id == id) {
            Some(item) => item.name.clone(),
            None => String::new(),
        }
    }
    pub fn qty_bounds(&self, id: &str) -> Option<(i64, i64)> {
        let item = self.cart.iter().find(|item| item.id == id)?;
        let stock = match self.product(id) {
            Some(product) => product.stock,
            None => 0,
        };
        let max = if stock > 0 { stock } else { item.qty.max(1) };
        Some((1, max))
    }
    pub fn range_text(min: i64, max: i64) -> String {
        format!("Qty {min}–{max}")
    }
    pub fn qty_edit(&self, id: &str, raw: &str) -> QtyEdit {
        let bounds = match self.qty_bounds(id) {
            Some((min, max)) => (min, max),
            None => {
                return QtyEdit {
                    ok: false,
                    qty: 0,
                    remove: false,
                    reason: "missing",
                    min: 1,
                    max: 1,
                }
            }
        };
        let (min, max) = bounds;
        let text = raw.trim();
        if text.is_empty() {
            return QtyEdit {
                ok: false,
                qty: 0,
                remove: false,
                reason: "blank",
                min,
                max,
            };
        }
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return QtyEdit { ok: false, qty: 0, remove: false, reason: "integer", min, max };
        }
        let value = match text.parse::<i64>() {
            Ok(number) => number,
            Err(_) => { return QtyEdit { ok: false, qty: 0, remove: false, reason: "integer", min, max }; }
        };
        if value == 0 {
            return QtyEdit {
                ok: true,
                qty: 0,
                remove: true,
                reason: "ok",
                min,
                max,
            };
        }
        if value < min || value > max {
            return QtyEdit {
                ok: false,
                qty: 0,
                remove: false,
                reason: "range",
                min,
                max,
            };
        }
        QtyEdit {
            ok: true,
            qty: value,
            remove: false,
            reason: "ok",
            min,
            max,
        }
    }
    pub fn qty_message(&self, id: &str, edit: &QtyEdit) -> String {
        let name = self.line_name(id);
        let committed = match self.cart.iter().find(|item| item.id == id) {
            Some(item) => item.qty,
            None => 0,
        };
        if edit.reason == "blank" {
            format!(
                "{name}: enter a quantity from {} to {}. The line still has {committed}.",
                edit.min, edit.max
            )
        } else {
            format!(
                "{name}: enter a whole number from {} to {}. The line still has {committed}.",
                edit.min, edit.max
            )
        }
    }
    pub fn announce(&mut self, text: &str) {
        self.live_status = text.to_string();
    }
    pub fn paint_qty_error(&mut self, id: &str, edit: &QtyEdit, spoken: bool) -> String {
        let message = self.qty_message(id, edit);
        let hint = Self::range_text(edit.min, edit.max);
        if let Some(node) = self.nodes.get_mut(id) {
            node.attrs
                .insert("aria-invalid".to_string(), "true".to_string());
            node.attrs.insert(
                "aria-describedby".to_string(),
                format!("pos-qty-hint-{id} pos-qty-error-{id}"),
            );
            node.hint = hint;
            node.error_hidden = false;
            node.error_text = message.clone();
        }
        if spoken {
            self.announce(&message);
        }
        message
    }
    pub fn clear_qty_error(&mut self, id: &str) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.attrs.remove("aria-invalid");
            node.attrs
                .insert("aria-describedby".to_string(), format!("pos-qty-hint-{id}"));
            node.error_hidden = true;
            node.error_text.clear();
        }
    }
    pub fn preview_qty(&mut self, id: &str, raw: &str) {
        if self.line_index(id).is_none() {
            return;
        }
        self.pending_qty = Some(id.to_string());
        let edit = self.qty_edit(id, raw);
        if edit.ok {
            self.clear_qty_error(id);
        } else {
            self.paint_qty_error(id, &edit, false);
        }
    }
    pub fn show_qty_error(&mut self, id: &str, edit: &QtyEdit) {
        self.pending_qty = Some(id.to_string());
        self.paint_qty_error(id, edit, true);
    }
    pub fn has_pending_qty_edit(&self) -> bool {
        self.pending_qty.is_some()
    }
    pub fn reset_qty(&mut self, id: &str) {
        let item = self.cart.iter().find(|item| item.id == id).cloned();
        self.pending_qty = None;
        self.clear_qty_error(id);
        if let Some(item) = item {
            if let Some(node) = self.nodes.get_mut(id) {
                node.input_value = item.qty.to_string();
            }
            let message = format!("Restored the committed quantity for {}.", item.name);
            self.announce(&message);
        }
    }
    pub fn render_cart(&mut self) {
        self.pending_qty = None;
        let subtotal = self
            .cart
            .iter()
            .map(|item| {
                if item.qty > 0 {
                    item.price_cents * item.qty
                } else {
                    0
                }
            })
            .sum::<i64>();
        self.total_text = format!("${}.{:02}", subtotal / 100, subtotal % 100);
        self.confirm_disabled = self.cart.is_empty();
        self.persist_cart();
    }
    pub fn persist_cart(&mut self) {
        if self.cart.is_empty() {
            self.store.remove(RECOVERY_KEY);
            return;
        }
        let lines = self
            .cart
            .iter()
            .map(|item| {
                json!({
                    "id": item.id,
                    "name": item.name,
                    "price": item.price_cents as f64 / 100.0,
                    "qty": item.qty
                })
            })
            .collect::<Vec<_>>();
        let payload = json!({
            "version": 1,
            "cart": lines,
            "pendingOrder": null,
            "checkoutReference": null,
            "paymentMethod": "cash"
        });
        if let Ok(text) = serde_json::to_string(&payload) {
            self.store.insert(RECOVERY_KEY.to_string(), text);
        }
    }
    pub fn snapshot_cart(&mut self) {
        self.undo.push(self.cart.clone());
        if self.undo.len() > 20 {
            self.undo.remove(0);
        }
    }
    pub fn base_set_qty(&mut self, id: &str, value: &str) -> bool {
        let edit = self.qty_edit(id, value);
        if !edit.ok {
            return false;
        }
        let name = self.line_name(id);
        self.pending_qty = None;
        self.clear_qty_error(id);
        if edit.remove {
            self.cart.retain(|item| item.id != id);
            self.render_cart();
            self.announce(&format!("{name} was removed from the cart."));
            return true;
        }
        if let Some(item) = self.cart.iter_mut().find(|item| item.id == id) {
            item.qty = edit.qty;
        }
        self.render_cart();
        true
    }
    pub fn set_qty(&mut self, id: &str, value: &str) -> bool {
        if self.line_index(id).is_none() {
            return false;
        }
        let edit = self.qty_edit(id, value);
        if !edit.ok {
            self.show_qty_error(id, &edit);
            return false;
        }
        self.snapshot_cart();
        self.base_set_qty(id, value)
    }
    pub fn base_update_qty(&mut self, id: &str, delta: i64) {
        let stock = match self.product(id) {
            Some(product) => product.stock,
            None => 0,
        };
        let max = if stock > 0 { Some(stock) } else { None };
        let name = self.line_name(id);
        let current = match self.cart.iter().find(|item| item.id == id) {
            Some(item) => item.qty,
            None => return,
        };
        if delta > 0 {
            if let Some(limit) = max {
                if current >= limit {
                    self.announce(&format!("Only {limit} in stock for {name}."));
                    return;
                }
            }
        }
        let next = current + delta;
        if let Some(limit) = max {
            if next > limit { self.announce(&format!("Only {limit} in stock for {name}.")); return; }
        }
        if next <= 0 {
            self.cart.retain(|item| item.id != id);
            self.render_cart();
            self.announce(&format!("{name} was removed from the cart."));
            return;
        }
        if let Some(item) = self.cart.iter_mut().find(|item| item.id == id) {
            item.qty = next;
        }
        self.render_cart();
    }
    pub fn update_qty(&mut self, id: &str, delta: i64) {
        if self.line_index(id).is_none() {
            return;
        }
        self.snapshot_cart();
        self.base_update_qty(id, delta);
    }
    pub fn add_to_cart(&mut self, id: &str) {
        let product = match self.product(id) {
            Some(product) if product.stock > 0 => product.clone(),
            _ => return,
        };
        self.snapshot_cart();
        let existing = self.cart.iter().position(|item| item.id == id);
        match existing {
            Some(index) => {
                if self.cart[index].qty < product.stock {
                    self.cart[index].qty += 1;
                }
            }
            None => self.cart.push(CartLine {
                id: product.id,
                name: product.name,
                price_cents: product.price_cents,
                qty: 1,
            }),
        }
        self.render_cart();
    }
    pub fn undo_cart(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.cart = previous;
            self.render_cart();
            self.announce("Last cart change undone.");
        }
    }
    pub fn confirm_order(&mut self) {
        if self.cart.is_empty() {
            return;
        }
        if let Some(pending_id) = self.pending_qty.clone() {
            let name = self.line_name(&pending_id);
            self.announce(&format!(
                "Fix the highlighted quantity for {name} before confirming."
            ));
            return;
        }
        self.order_posts += 1;
    }
    pub fn saved_cart(&self) -> Option<Value> {
        let raw = self.store.get(RECOVERY_KEY)?;
        let parsed = serde_json::from_str::<Value>(raw).ok()?;
        parsed.get("cart").cloned()
    }
    pub fn committed_three() -> Self {
        let mut model = Self::new();
        model.add_to_cart("p-amer");
        model.set_qty("p-amer", "3");
        assert_eq!(
            model.cart[0].qty, 3,
            "the line starts with three units"
        );
        assert_eq!(
            model.total_text, "$12.00",
            "three units at $4.00 total $12.00"
        );
        model
    }
}
