use serde_json::{json, Value};
use std::collections::BTreeMap;
pub const RECOVERY_KEY: &str = "gb-pos-cart-recovery";
#[derive(Clone, Debug, PartialEq)]
pub struct Product {
    pub id: String,
    pub name: String,
    pub price_cents: i64,
    pub stock: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: String,
    pub name: String,
    pub price_cents: i64,
    pub qty: i64,
    pub sample: bool,
}
#[derive(Clone, Debug)]
pub struct UndoEntry {
    pub cart: Vec<Line>,
    pub mode: &'static str,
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
pub struct QtyEdit {
    pub ok: bool,
    pub qty: i64,
    pub remove: bool,
    pub reason: &'static str,
    pub min: i64,
    pub max: i64,
}
pub struct Pos {
    pub products: Vec<Product>,
    pub cart: Vec<Line>,
    pub payment_method: String,
    pub checkout_reference: Option<String>,
    pub sample_mode: bool,
    sample_backup: Option<SampleBackup>,
    pub undo: Vec<UndoEntry>,
    pub pending_qty: Option<String>,
    pub qty_invalid: bool,
    pub qty_error: Option<String>,
    pub store: BTreeMap<String, String>,
    messages: Vec<String>,
    pub render_count: usize,
}
pub fn is_sample_line(line: &Line) -> bool {
    line.sample || line.id.starts_with("sample-")
}
fn product(id: &str, name: &str, price_cents: i64, stock: i64) -> Product {
    Product { id: id.to_string(), name: name.to_string(), price_cents, stock }
}
fn cart_json(cart: &[Line]) -> Vec<Value> {
    cart.iter()
        .map(|line| {
            json!({
                "id": line.id, "name": line.name,
                "price": line.price_cents as f64 / 100.0,
                "qty": line.qty, "sample": line.sample,
            })
        })
        .collect()
}
fn restored_line(item: &Value) -> Option<Line> {
    let id = match item.get("id").and_then(Value::as_str) {
        Some(value) if !value.starts_with("sample-") => value.to_string(),
        _ => return None,
    };
    if item.get("sample").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let qty = match item.get("qty").and_then(Value::as_i64) {
        Some(value) if value > 0 => value,
        _ => return None,
    };
    let price = match item.get("price").and_then(Value::as_f64) {
        Some(value) if value.is_finite() => value,
        _ => 0.0,
    };
    let name = item.get("name").and_then(Value::as_str).map_or(String::new(), str::to_string);
    Some(Line { id, name, price_cents: (price * 100.0).round() as i64, qty, sample: false })
}
impl Pos {
    pub fn new() -> Self {
        let mut pos = Self {
            products: vec![
                product("p-coffee", "Coffee", 400, 5),
                product("p-cake", "Cake", 250, 4),
            ],
            cart: Vec::new(),
            payment_method: "cash".to_string(),
            checkout_reference: None,
            sample_mode: false,
            sample_backup: None,
            undo: Vec::new(),
            pending_qty: None,
            qty_invalid: false,
            qty_error: None,
            store: BTreeMap::new(),
            messages: Vec::new(),
            render_count: 0,
        };
        pos.persist();
        pos
    }
    fn announce(&mut self, message: String) {
        self.messages.push(message);
    }
    pub fn last_message(&self) -> String {
        self.messages.last().cloned().unwrap_or_default()
    }
    pub fn line(&self, id: &str) -> Option<&Line> {
        self.cart.iter().find(|line| line.id == id)
    }
    pub fn line_qty(&self, id: &str) -> i64 {
        self.line(id).map_or(0, |line| line.qty)
    }
    pub fn line_total_cents(&self, id: &str) -> i64 {
        self.line(id)
            .map_or(0, |line| if line.qty > 0 { line.price_cents * line.qty } else { 0 })
    }
    pub fn total_cents(&self) -> i64 {
        self.cart
            .iter()
            .map(|line| if line.qty > 0 { line.price_cents * line.qty } else { 0 })
            .sum()
    }
    fn snapshot(&mut self) {
        self.undo.push(UndoEntry {
            cart: self.cart.clone(),
            mode: if self.sample_mode { "sample" } else { "normal" },
        });
        if self.undo.len() > 20 {
            self.undo.remove(0);
        }
        self.checkout_reference = None;
    }
    fn persist(&mut self) {
        if self.sample_mode {
            return;
        }
        if self.cart.is_empty() {
            self.store.remove(RECOVERY_KEY);
            return;
        }
        let undo_values: Vec<Value> = self
            .undo
            .iter()
            .filter(|entry| entry.mode == "normal")
            .map(|entry| {
                let lines: Vec<Line> = entry
                    .cart
                    .iter()
                    .filter(|line| !is_sample_line(line))
                    .cloned()
                    .collect();
                json!({ "mode": "normal", "cart": cart_json(&lines) })
            })
            .collect();
        let payload = json!({
            "version": 1,
            "cart": cart_json(&self.cart),
            "pendingOrder": null,
            "checkoutReference": self.checkout_reference,
            "paymentMethod": self.payment_method,
            "undo": undo_values,
        });
        if let Ok(text) = serde_json::to_string(&payload) {
            self.store.insert(RECOVERY_KEY.to_string(), text);
        }
    }
    fn render(&mut self) {
        self.render_count += 1;
        self.pending_qty = None;
        self.persist();
    }
    pub fn add_product(&mut self, id: &str) {
        let product = match self.products.iter().find(|item| item.id == id) {
            Some(value) if value.stock > 0 => value.clone(),
            _ => return,
        };
        self.snapshot();
        if let Some(line) = self.cart.iter_mut().find(|line| line.id == id) {
            if line.qty < product.stock {
                line.qty += 1;
            }
            if self.sample_mode {
                line.sample = true;
            }
        } else {
            self.cart.push(Line {
                id: product.id,
                name: product.name,
                price_cents: product.price_cents,
                qty: 1,
                sample: self.sample_mode,
            });
        }
        self.render();
    }
    fn qty_bounds(&self, id: &str) -> Option<(i64, i64)> {
        let item = self.line(id)?;
        let stock = self.products.iter().find(|product| product.id == id).map_or(0, |p| p.stock);
        let max = if stock > 0 { stock } else { item.qty.max(1) };
        Some((1, max))
    }
    pub fn qty_edit(&self, id: &str, raw: &str) -> QtyEdit {
        let (min, max) = match self.qty_bounds(id) {
            Some(bounds) => bounds,
            None => return QtyEdit { ok: false, qty: 0, remove: false, reason: "missing", min: 1, max: 1 },
        };
        let text = raw.trim();
        if text.is_empty() {
            return QtyEdit { ok: false, qty: 0, remove: false, reason: "blank", min, max };
        }
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return QtyEdit { ok: false, qty: 0, remove: false, reason: "integer", min, max };
        }
        let value = match text.parse::<i64>() {
            Ok(number) => number,
            Err(_) => return QtyEdit { ok: false, qty: 0, remove: false, reason: "integer", min, max },
        };
        if value == 0 {
            return QtyEdit { ok: true, qty: 0, remove: true, reason: "ok", min, max };
        }
        if value < min || value > max {
            return QtyEdit { ok: false, qty: 0, remove: false, reason: "range", min, max };
        }
        QtyEdit { ok: true, qty: value, remove: false, reason: "ok", min, max }
    }
    fn qty_message(&self, id: &str, edit: &QtyEdit) -> String {
        let name = self.line(id).map_or(String::new(), |line| line.name.clone());
        let committed = self.line_qty(id);
        if edit.reason == "blank" {
            format!("{name}: enter a quantity from {} to {}. The line still has {committed}.", edit.min, edit.max)
        } else {
            format!("{name}: enter a whole number from {} to {}. The line still has {committed}.", edit.min, edit.max)
        }
    }
    pub fn show_qty_error(&mut self, id: &str, edit: &QtyEdit) {
        let message = self.qty_message(id, edit);
        self.pending_qty = Some(id.to_string());
        self.qty_invalid = true;
        self.qty_error = Some(message);
    }
    pub fn clear_qty_error(&mut self) {
        self.qty_invalid = false;
        self.qty_error = None;
    }
    pub fn preview_qty(&mut self, id: &str, raw: &str) {
        if self.line(id).is_none() {
            return;
        }
        self.pending_qty = Some(id.to_string());
        let edit = self.qty_edit(id, raw);
        if edit.ok {
            self.clear_qty_error();
        } else {
            self.show_qty_error(id, &edit);
        }
    }
    pub fn reset_qty(&mut self, id: &str) {
        self.pending_qty = None;
        self.clear_qty_error();
        let name = self.line(id).map(|line| line.name.clone());
        if let Some(name) = name {
            self.announce(format!("Restored the committed quantity for {name}."));
        }
    }
    pub fn set_qty(&mut self, id: &str, raw: &str) -> bool {
        if self.line(id).is_none() {
            return false;
        }
        let edit = self.qty_edit(id, raw);
        if !edit.ok {
            self.show_qty_error(id, &edit);
            return false;
        }
        self.pending_qty = None;
        self.clear_qty_error();
        self.snapshot();
        let name = self.line(id).map_or(String::new(), |line| line.name.clone());
        if edit.remove {
            self.cart.retain(|line| line.id != id);
            self.render();
            self.announce(format!("{name} was removed from the cart."));
            return true;
        }
        if let Some(line) = self.cart.iter_mut().find(|line| line.id == id) {
            line.qty = edit.qty;
        }
        self.render();
        true
    }
    pub fn remove_line(&mut self, id: &str) {
        if self.line(id).is_none() {
            return;
        }
        self.snapshot();
        self.cart.retain(|line| line.id != id);
        self.render();
    }
    pub fn update_qty(&mut self, id: &str, delta: i64) {
        let (current, name) = match self.line(id) {
            Some(line) => (line.qty, line.name.clone()),
            None => return,
        };
        let stock = self.products.iter().find(|product| product.id == id).map_or(0, |p| p.stock);
        let max = if stock > 0 { Some(stock) } else { None };
        if let Some(limit) = max {
            if current + delta > limit {
                self.announce(format!("Only {limit} in stock for {name}."));
                return;
            }
        }
        self.snapshot();
        let next = current + delta;
        if next <= 0 {
            self.cart.retain(|line| line.id != id);
            self.render();
            self.announce(format!("{name} was removed from the cart."));
            return;
        }
        if let Some(line) = self.cart.iter_mut().find(|line| line.id == id) {
            line.qty = next;
        }
        self.render();
    }
    pub fn undo(&mut self) {
        let mode = if self.sample_mode { "sample" } else { "normal" };
        let mut previous: Option<Vec<Line>> = None;
        while let Some(candidate) = self.undo.pop() {
            if candidate.mode == mode {
                previous = Some(candidate.cart);
                break;
            }
        }
        if let Some(cart) = previous {
            self.cart = cart;
            self.checkout_reference = None;
            self.render();
            self.announce("Last cart change undone.".to_string());
        }
    }
    fn sample_products() -> Vec<Product> {
        vec![
            product("sample-1", "Sample product 1", 990, 10),
            product("sample-2", "Sample product 2", 450, 5),
        ]
    }
    pub fn toggle_sample_mode(&mut self) {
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
            self.products = Self::sample_products();
            self.render();
        } else if let Some(saved) = self.sample_backup.take() {
            self.sample_mode = false;
            self.products = saved.products;
            self.cart = saved.cart.into_iter().filter(|line| !is_sample_line(line)).collect();
            self.payment_method = saved.payment_method;
            self.checkout_reference = saved.checkout_reference;
            self.undo.clear();
            for entry in saved.undo {
                if entry.mode != "sample" {
                    self.undo.push(entry);
                }
            }
            self.render();
        }
    }
    pub fn restore(&mut self) {
        let raw = match self.store.get(RECOVERY_KEY).cloned() {
            Some(value) => value,
            None => return,
        };
        let data = match serde_json::from_str::<Value>(&raw) {
            Ok(value) => value,
            Err(_) => return,
        };
        let cart_values = match data.get("cart").and_then(Value::as_array) {
            Some(values) => values,
            None => return,
        };
        let cart: Vec<Line> = cart_values.iter().filter_map(restored_line).collect();
        if !cart.is_empty() {
            self.cart = cart;
        }
        if let Some(reference) = data.get("checkoutReference").and_then(Value::as_str) {
            if !reference.is_empty() {
                self.checkout_reference = Some(reference.to_string());
            }
        }
        if let Some(payment) = data.get("paymentMethod").and_then(Value::as_str) {
            if !payment.is_empty() {
                self.payment_method = payment.to_string();
            }
        }
        if self.cart.is_empty() {
            return;
        }
        self.undo.clear();
        if let Some(entries) = data.get("undo").and_then(Value::as_array) {
            for entry in entries {
                if entry.get("mode").and_then(Value::as_str) == Some("sample") {
                    continue;
                }
                let lines: Vec<Line> = match entry.get("cart").and_then(Value::as_array) {
                    Some(values) => values.iter().filter_map(restored_line).collect(),
                    None => continue,
                };
                self.undo.push(UndoEntry { cart: lines, mode: "normal" });
            }
            while self.undo.len() > 20 {
                self.undo.remove(0);
            }
        }
        self.render();
    }
}
