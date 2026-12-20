use super::common::read_repo;
use serde_json::{json, Value};
use std::collections::HashMap;

#[path = "pos_model.rs"]
mod pos_model;
#[path = "pos_ops.rs"]
mod pos_ops;

use self::pos_model::{PendingOrder, PosApp, KEY};

#[test]
fn issue_3528_pos_sources() -> Result<(), String> {
    let pos = read_repo("botui/ui/suite/pos/pos.js")?;
    let quantity = read_repo("botui/ui/suite/pos/pos-quantity.js")?;
    let recovery = read_repo("botui/ui/suite/pos/pos-recovery.js")?;
    for needle in [
        "window.PosApp = PosApp;",
        "lineCents(price, qty)",
        "buildOrder()",
        "confirmOrder()",
    ] {
        assert!(pos.contains(needle), "pos.js contains {needle:?}");
    }
    for needle in [
        "app.qtyEdit = function (id, raw)",
        "if (value === 0) return { ok: true, qty: 0, remove: true",
        "app.setQty = function (id, value)",
    ] {
        assert!(quantity.contains(needle), "pos-quantity.js contains {needle:?}");
    }
    for needle in [
        "var KEY = 'gb-pos-cart-recovery';",
        "String(this.state.products[i].sku || '').toLowerCase() === needle",
        "?client_reference=",
        "app.handleShortcut = function (event)",
        "app.undoCart = function ()",
        "app.persistCart = function ()",
        "app.restoreCart = function ()",
        "this.announce(t('pos-cart-locked'",
        "order.client_reference = this.state.checkoutReference;",
    ] {
        assert!(recovery.contains(needle), "pos-recovery.js contains {needle:?}");
    }
    Ok(())
}

#[test]
fn issue_3528_exact_scan_and_corrections() {
    let mut app = PosApp::boot(HashMap::new(), &[]);
    app.search_value = "CAF".into();
    app.submit_scan();
    assert_eq!(app.cart.len(), 1, "the scanned code adds one line");
    assert_eq!(app.cart[0].id, "p-caf", "the exact SKU wins over the first visible match");
    app.search_value = "999".into();
    let before = app.cart.len();
    app.submit_scan();
    assert_eq!(app.cart.len(), before, "an unknown code adds nothing");
    assert!(app.live_status.contains("999"), "the miss is announced");

    let mut app = PosApp::boot(HashMap::new(), &[]);
    app.add_to_cart("p-caf");
    app.set_qty("p-caf", "3").unwrap_or_default();
    assert_eq!(app.cart[0].qty, 3, "a typed quantity is accepted");
    assert_eq!(app.cart_total, "$13.50", "the total follows the typed quantity");
    app.remove_from_cart("p-caf");
    assert_eq!(app.cart.len(), 0, "removing empties the cart");
    app.undo_cart();
    assert_eq!(app.cart.len(), 1, "undo restores the removed line");
    assert_eq!(app.cart[0].qty, 3, "undo restores its quantity");
    app.undo_cart();
    assert_eq!(app.cart[0].qty, 1, "a second undo steps back one more change");
    app.set_qty("p-caf", "0").unwrap_or_default();
    assert_eq!(app.cart.len(), 0, "zero removes the line");
    app.undo_cart();
    assert_eq!(app.cart.len(), 1, "undo restores a zeroed line");
}

#[test]
fn issue_3528_persistence_and_recovery() -> Result<(), String> {
    let mut first = PosApp::boot(HashMap::new(), &[]);
    first.add_to_cart("p-caf");
    first.set_qty("p-caf", "2").unwrap_or_default();
    let saved_text = first
        .store
        .get(KEY)
        .ok_or_else(|| "cart recovery entry missing".to_string())?;
    let saved: Value =
        serde_json::from_str(saved_text).map_err(|error| format!("saved cart JSON: {error}"))?;
    assert_eq!(
        saved.get("cart").and_then(|cart| cart.get(0)).and_then(|line| line.get("qty")).and_then(Value::as_i64),
        Some(2)
    );
    let second = PosApp::boot(first.store.clone(), &[]);
    assert_eq!(second.cart.len(), 1, "a reload restores the cart");
    assert_eq!(second.cart[0].qty, 2, "the restored quantity survives");

    let mut store = HashMap::new();
    let checkout = json!({
        "version": 1,
        "cart": [{"id": "p-caf", "name": "Cafe", "price": 4.5, "qty": 2}],
        "pendingOrder": {
            "order": {
                "items": [{"product_id": "p-caf", "quantity": 2, "unit_price": "4.50"}],
                "total": 9,
                "client_reference": "ref-9"
            },
            "at": 1
        },
        "checkoutReference": "ref-9",
        "paymentMethod": "card"
    });
    store.insert(KEY.to_string(), checkout.to_string());
    let recovered = PosApp::boot(
        store,
        &[json!({"id": "ord-9", "total": "9.00", "client_reference": "ref-9", "payment_method": "card"})],
    );
    let looked_up = recovered
        .calls
        .iter()
        .any(|call| call.url.contains("client_reference=ref-9"));
    assert!(looked_up, "recovery asks for the exact reference, not a total");
    assert_eq!(recovered.cart.len(), 0, "a recovered sale clears the cart");
    assert_eq!(recovered.store.get(KEY), None, "the cleared cart is no longer persisted");
    assert!(!recovered.receipt_hidden, "the recovered sale shows a receipt");
    Ok(())
}

#[test]
fn issue_3528_order_reference_and_lock() -> Result<(), String> {
    let mut app = PosApp::boot(HashMap::new(), &[]);
    app.add_to_cart("p-caf");
    let first = app.build_order();
    let second = app.build_order();
    let first_ref = first
        .get("client_reference")
        .and_then(Value::as_str)
        .ok_or_else(|| "first order missing client_reference".to_string())?
        .to_string();
    let second_ref = second
        .get("client_reference")
        .and_then(Value::as_str)
        .unwrap_or("");
    assert!(!first_ref.is_empty(), "the order carries a recovery key");
    assert_eq!(first_ref, second_ref, "the same cart reuses its key");
    app.confirm_order(&[]);
    let posted = app
        .calls
        .iter()
        .find(|call| call.url == "/api/pos/orders" && call.method.as_deref() == Some("POST"))
        .ok_or_else(|| "POST /api/pos/orders missing".to_string())?;
    let body: Value = serde_json::from_str(posted.body.as_deref().unwrap_or(""))
        .map_err(|error| format!("posted order JSON: {error}"))?;
    assert_eq!(
        body.get("client_reference").and_then(Value::as_str),
        Some(first_ref.as_str()),
        "the posted order uses the same key"
    );
    assert_eq!(app.cart.len(), 0, "a confirmed sale clears the cart");

    let mut app = PosApp::boot(HashMap::new(), &[]);
    assert!(app.handle_shortcut("F2", "body", "", false, false, false, false));
    assert!(app.search_focused, "F2 focuses the scan field");
    assert!(app.handle_shortcut("7", "body", "", false, false, false, false));
    assert_eq!(app.search_value, "7", "a scan fired outside the field lands there");
    let prevented = app.handle_shortcut(" ", "div", "button", false, false, false, false);
    assert!(
        !prevented,
        "buttons and role=button cards keep their own Space/Enter handling"
    );
    app.add_to_cart("p-caf");
    app.pending_order = Some(PendingOrder {
        order: json!({"client_reference": "ref-lock", "total": 4.5}),
        at: 1,
    });
    let before = app.cart.len();
    app.add_to_cart("p-amer");
    assert_eq!(app.cart.len(), before, "a pending sale locks cart changes");
    assert!(
        app.live_status.contains("pending") || app.live_status.contains("Check"),
        "the lock is explained"
    );
    Ok(())
}
