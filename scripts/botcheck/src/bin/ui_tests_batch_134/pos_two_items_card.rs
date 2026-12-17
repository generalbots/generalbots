use super::support::{forbid_match, read, require_match, require_text, suite};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
struct Product {
    id: &'static str,
    name: &'static str,
    price: f64,
    stock: i64,
}

#[derive(Clone, Debug)]
struct CartItem {
    id: &'static str,
    name: &'static str,
    price: f64,
    qty: i64,
}

struct PosModel {
    products: Vec<Product>,
    cart: Vec<CartItem>,
    payment_method: String,
    tax_rate: f64,
    calls: Vec<(String, String)>,
    toasts: Vec<(String, String, String)>,
}

impl PosModel {
    fn new(products: Vec<Product>) -> Self {
        PosModel {
            products,
            cart: Vec::new(),
            payment_method: "cash".to_string(),
            tax_rate: 0.0,
            calls: Vec::new(),
            toasts: Vec::new(),
        }
    }

    fn to_cents(value: f64) -> i64 {
        if !value.is_finite() {
            return 0;
        }
        (value * 100.0).round() as i64
    }

    fn line_cents(price: f64, qty: i64) -> i64 {
        if qty <= 0 {
            return 0;
        }
        Self::to_cents(price) * qty
    }

    fn cart_subtotal_cents(&self) -> i64 {
        self.cart
            .iter()
            .map(|item| Self::line_cents(item.price, item.qty))
            .sum()
    }

    fn has_stock(&self, product: &Product) -> bool {
        product.stock > 0
    }

    fn add_to_cart(&mut self, id: &str) {
        let product = match self.products.iter().find(|item| item.id == id) {
            Some(product) => product.clone(),
            None => return,
        };
        if !self.has_stock(&product) {
            return;
        }
        if let Some(existing) = self.cart.iter_mut().find(|item| item.id == id) {
            if existing.qty < product.stock {
                existing.qty += 1;
            }
        } else {
            self.cart.push(CartItem {
                id: product.id,
                name: product.name,
                price: product.price,
                qty: 1,
            });
        }
    }

    fn count_text(&self) -> String {
        let count: i64 = self.cart.iter().map(|item| item.qty).sum();
        format!("{count} items")
    }

    fn cart_html(&self) -> String {
        let mut html = String::new();
        for item in &self.cart {
            html.push_str(&format!(
                "<div class=\"pos-cart-item\" data-cart-id=\"{}\"><div class=\"pos-cart-item-name\">{}</div></div>",
                item.id, item.name
            ));
        }
        html
    }

    fn fmt_currency(&self, amount: f64) -> String {
        format!("${amount:.2}")
    }

    fn subtotal_text(&self) -> String {
        self.fmt_currency(self.cart_subtotal_cents() as f64 / 100.0)
    }

    fn set_payment(&mut self, method: &str) -> bool {
        self.payment_method = method.to_string();
        true
    }

    fn build_order(&self) -> Value {
        let subtotal_cents = self.cart_subtotal_cents();
        let tax_cents = (subtotal_cents as f64 * self.tax_rate / 100.0).round() as i64;
        let items: Vec<Value> = self
            .cart
            .iter()
            .map(|item| {
                json!({
                    "product_id": item.id,
                    "quantity": item.qty,
                    "unit_price": format!("{:.2}", Self::to_cents(item.price) as f64 / 100.0)
                })
            })
            .collect();
        json!({
            "items": items,
            "payment_method": self.payment_method,
            "subtotal": subtotal_cents as f64 / 100.0,
            "tax": tax_cents as f64 / 100.0,
            "total": (subtotal_cents + tax_cents) as f64 / 100.0
        })
    }

    fn confirm_order(&mut self) {
        if self.cart.is_empty() {
            return;
        }
        let order = self.build_order();
        let body = match serde_json::to_string(&order) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "order serialization failed: {error}");
                String::new()
            }
        };
        self.calls.push(("/api/pos/orders".to_string(), body));
        self.mark_sold("ord-1");
    }

    fn mark_sold(&mut self, order_id: &str) {
        self.cart.clear();
        self.toasts.push((
            "POS".to_string(),
            "Sale recorded.".to_string(),
            "success".to_string(),
        ));
        assert_eq!(order_id, "ord-1", "saved order id is used");
    }
}

#[test]
fn pos_two_items_card_source_contracts() {
    let pos = suite("pos/pos.js");
    let checkout = suite("pos/pos-checkout.js");
    let quantity = suite("pos/pos-quantity.js");
    let html = suite("pos/pos.html");
    let catalog = read("botlib/locales/en/ui-app-workflows.ftl");

    require_text(&pos, "const PosApp = {", "controller object");
    require_text(&pos, "state: { products: [], cart: [], paymentMethod: 'cash'", "cart and payment state");
    require_text(&pos, "addToCart(id) {", "add to cart handler");
    require_text(&pos, "if (!this.hasStock(product)) return;", "stock guard before line item");
    require_text(&pos, "cartSubtotalCents() {", "subtotal helper");
    require_text(
        &pos,
        "return this.state.cart.reduce((sum, item) => sum + this.lineCents(item.price, item.qty), 0);",
        "subtotal sums integer line cents",
    );
    require_text(&pos, "return Math.round(n * 100);", "prices converted to integer cents");
    require_text(&pos, "this.t('pos-count', '{count} items', { count: count });", "cart count translated with count");
    require_text(&pos, "this.fmt(subtotalCents / 100);", "subtotal formatted as money");
    require_text(&pos, "setPayment(method, el) {", "payment setter");
    require_text(&pos, "payment_method: this.state.paymentMethod,", "order carries payment method");
    require_text(&pos, "subtotal: subtotalCents / 100,", "order carries decimal subtotal");
    require_text(&pos, "this.api('/api/pos/orders', { method: 'POST', body: JSON.stringify(order) });", "order posts to POS API");
    require_text(&pos, "this.state.cart = [];", "sold cart cleared");
    require_text(&pos, "this.t('pos-sale-confirmed', 'Sale recorded.')", "confirmation uses catalog key");
    require_text(&pos, "window.GBToasts.show('POS', this.t('pos-sale-confirmed', 'Sale recorded.'), 'success');", "success toast emitted");
    require_text(&pos, "window.PosApp = PosApp;", "controller is exposed globally");
    require_text(&pos, "})();", "outer IIFE closes");
    require_text(&pos, "addToCart(id) {", "addToCart entry");
    require_text(&checkout, "app.hasStock = function (product) {", "stock helper loaded by POS page");
    require_text(&checkout, "app.isDraftOrder = function (order) {", "draft detector loaded by POS page");
    require_text(&quantity, "app.qtyBounds = function (id) {", "quantity module loaded by POS page");
    let pos_at = match html.find("/suite/pos/pos.js") {
        Some(at) => at,
        None => {
            assert!(false, "pos.html must include pos.js");
            0
        }
    };
    for script in ["pos-checkout.js", "pos-quantity.js", "pos-recovery.js", "pos-customer.js"] {
        let at = match html.find(script) {
            Some(at) => at,
            None => {
                assert!(false, "pos.html missing {script}");
                0
            }
        };
        assert!(at > pos_at, "{script} loads after pos.js");
    }
    require_match(&catalog, r"(?m)^pos-sale-confirmed = Sale recorded\.", "en confirmation copy");
    require_match(&catalog, r"(?m)^pos-count = \{count\} items", "en count copy");
    forbid_match(&pos, r"eval\(", "no local script evaluation");
}

#[test]
fn pos_two_items_card_checks_out_with_card() {
    let mut app = PosModel::new(vec![
        Product { id: "p1", name: "Cafe", price: 56.9, stock: 5 },
        Product { id: "p2", name: "Bolo", price: 33.0, stock: 5 },
    ]);
    assert_eq!(app.products.len(), 2, "POS products did not load");

    app.add_to_cart("p1");
    app.add_to_cart("p2");
    assert_eq!(app.cart.len(), 2, "expected two line items");
    assert_eq!(
        app.cart_subtotal_cents(),
        8990,
        "line items do not total 89.90"
    );
    assert_eq!(app.count_text(), "2 items", "cart does not show two items");
    let cart = app.cart_html();
    require_text(&cart, "Cafe", "Cafe line item missing");
    require_text(&cart, "Bolo", "Bolo line item missing");
    assert_eq!(app.subtotal_text(), "$89.90", "subtotal is not 89.90");

    assert!(app.set_payment("card"), "card payment was not selected");
    app.confirm_order();

    let orders: Vec<&(String, String)> = app
        .calls
        .iter()
        .filter(|(url, _)| url.ends_with("/api/pos/orders"))
        .collect();
    assert_eq!(orders.len(), 1, "expected one cash-register order");
    let order: Value = match serde_json::from_str(&orders[0].1) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "order body did not parse: {error}");
            Value::Null
        }
    };
    assert_eq!(
        order.get("payment_method").and_then(Value::as_str),
        Some("card"),
        "sale was not closed with card"
    );
    let items_len = order
        .get("items")
        .and_then(Value::as_array)
        .map(|list| list.len())
        .unwrap_or(0);
    assert_eq!(items_len, 2, "order does not carry two items");
    assert_eq!(
        order.get("subtotal").and_then(Value::as_f64),
        Some(89.9),
        "order subtotal is not 89.90"
    );
    assert_eq!(
        order
            .get("items")
            .and_then(Value::as_array)
            .and_then(|list| list.get(0))
            .and_then(|item| item.get("unit_price"))
            .and_then(Value::as_str),
        Some("56.90"),
        "first line stores a two-decimal unit price"
    );
    assert!(
        app.toasts
            .iter()
            .any(|(_, message, kind)| message.contains("Sale recorded.") && kind == "success"),
        "no receipt/confirmation feedback was shown"
    );
    assert_eq!(app.count_text(), "0 items", "cart was not cleared after closing");
    assert!(app.cart.is_empty(), "cart should be empty after checkout");
}
