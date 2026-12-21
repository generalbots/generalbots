use super::pos_model::{Line, Order, OrderRef, PendingOrder, PosApp};
use super::support::{suite, Checks};
use std::collections::BTreeMap;

fn sample_line(id: &str, name: &str, price: f64, sample: bool) -> Line {
    Line {
        id: id.to_string(),
        name: name.to_string(),
        price,
        qty: 1,
        sample,
    }
}

fn line_ids(app: &PosApp) -> String {
    app.cart
        .iter()
        .map(|line| line.id.clone())
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn pos_sample_mode_owns_its_basket_and_restores_working_state() {
    let mut checks = Checks::new();
    let mut app = PosApp::boot(BTreeMap::new(), Vec::new());
    app.set_payment("card");
    app.add_to_cart("p-amer");
    app.add_to_cart("p-amer");
    app.checkout_reference = Some("ref-working".to_string());
    checks.check(
        app.cart.first().map_or(false, |line| line.qty == 2),
        "the working basket starts with two units",
    );
    checks.check(app.total_text == "$8.00", "working total formats as $8.00");

    app.toggle_sample_mode();
    checks.check(app.sample_mode, "sample mode is on");
    checks.check(app.cart.is_empty(), "the demonstration starts from an empty basket");
    checks.check(
        app.checkout_reference.is_none(),
        "the working reference is not reused by the demo",
    );
    checks.check(
        app.confirm_disabled,
        "demo basket cannot be confirmed",
    );
    app.add_to_cart("sample-1");
    checks.check(app.cart.len() == 1, "the demo adds its own line");
    checks.check(
        app.cart.first().map_or(false, |line| line.sample),
        "demo lines carry provenance",
    );
    checks.check(app.confirm_disabled, "demo Confirm stays disabled");

    app.toggle_sample_mode();
    checks.check(!app.sample_mode, "sample mode is off");
    checks.check(app.cart.len() == 1, "the working basket is restored");
    checks.check(
        app.cart.first().map_or(false, |line| line.id == "p-amer"),
        "working basket restores the original line",
    );
    checks.check(
        app.cart.first().map_or(false, |line| line.qty == 2),
        "its quantity is preserved",
    );
    checks.check(
        app.cart.first().map_or(false, |line| line.price == 4.0),
        "its price is preserved",
    );
    checks.check(app.total_text == "$8.00", "its total is preserved");
    checks.check(app.payment_method == "card", "the payment selection is preserved");
    checks.check(app.active_pay == "card", "the card button stays selected");
    checks.check(
        app.checkout_reference.as_deref() == Some("ref-working"),
        "the working checkout reference is restored",
    );
    checks.check(!app.confirm_disabled, "the restored basket is confirmable");
    checks.check(!app.undo_disabled, "the pre-demo undo stack survives");
    app.undo_cart();
    checks.check(app.cart.len() == 1, "undo steps back inside the working history");
    checks.check(
        app.cart.first().map_or(false, |line| line.qty == 1),
        "one working change is undone, not a demo change",
    );

    // Demo undo never reaches checkout.
    let mut app = PosApp::boot(BTreeMap::new(), Vec::new());
    app.toggle_sample_mode();
    app.add_to_cart("sample-1");
    app.add_to_cart("sample-2");
    checks.check(app.cart.len() == 2, "the demo cart holds both samples");
    app.undo_cart();
    checks.check(app.cart.len() == 1, "undo works inside the demo");
    app.toggle_sample_mode();
    checks.check(!app.sample_mode, "leaving demo turns sample mode off");
    checks.check(app.cart.is_empty(), "no demo line survives the exit");
    checks.check(app.undo_disabled, "no demo undo step survives the exit");
    checks.check(app.confirm_disabled, "Confirm is disabled");
    app.undo_cart();
    checks.check(app.cart.is_empty(), "undo after the demo restores nothing");
    checks.check(app.confirm_disabled, "Confirm stays disabled");
    checks.check(app.posts() == 0, "no order was posted");
    checks.finish("4022_pos_basket_restore");
}

#[test]
fn pos_reload_legacy_and_pending_sale_guards() {
    let mut checks = Checks::new();
    let mut store = BTreeMap::new();
    let mut running = PosApp::boot(store.clone(), Vec::new());
    running.add_to_cart("p-amer");
    running.toggle_sample_mode();
    running.add_to_cart("sample-1");
    let stored_ids = running.stored_cart_ids();
    checks.check(!stored_ids.is_empty(), "the working basket is still persisted during the demo");
    checks.check(
        stored_ids.join(",") == "p-amer",
        "storage never receives a demo line",
    );
    store = running.store.clone();

    let reloaded = PosApp::boot(store.clone(), Vec::new());
    checks.check(!reloaded.sample_mode, "sample mode is off after reload");
    checks.check(
        line_ids(&reloaded) == "p-amer",
        "a reload during the demo restores the real basket",
    );
    checks.check(!reloaded.confirm_disabled, "restored cart is confirmable");

    let legacy_payload = serde_json::json!({
        "version": 1,
        "cart": [
            { "id": "sample-1", "name": "Sample product 1", "price": 9.9, "qty": 1 },
            { "id": "p-caf", "name": "Cafe", "price": 4.5, "qty": 1 }
        ],
        "paymentMethod": "cash"
    })
    .to_string();
    store.insert("gb-pos-cart-recovery".to_string(), legacy_payload);
    let repaired = PosApp::boot(store, Vec::new());
    checks.check(
        line_ids(&repaired) == "p-caf",
        "a stored demo line is never restored",
    );

    // A pending sale blocks the switch, and status recovery only reads.
    let orders = vec![Order {
        id: "ord-9".to_string(),
        total: 4.0,
        client_reference: "ref-pending".to_string(),
    }];
    let mut app = PosApp::boot(BTreeMap::new(), orders);
    app.add_to_cart("p-amer");
    app.checkout_reference = Some("ref-pending".to_string());
    app.pending_order = Some(PendingOrder {
        order: OrderRef {
            client_reference: "ref-pending".to_string(),
            total: 4.0,
        },
        at: 1,
    });
    let before = app.calls.len();
    app.toggle_sample_mode();
    checks.check(!app.sample_mode, "a pending sale blocks entering the demo");
    checks.check(
        app.pending_order
            .as_ref()
            .map_or(false, |pending| pending.order.client_reference == "ref-pending"),
        "the pending reference survives",
    );
    checks.check(
        app.checkout_reference.as_deref() == Some("ref-pending"),
        "the checkout reference survives",
    );
    app.submitting = true;
    app.toggle_sample_mode();
    checks.check(!app.sample_mode, "a submitting order blocks the switch");
    checks.check(
        app.calls.len() == before,
        "no order request occurs during the drill",
    );
    checks.check(app.posts() == 0, "no sale was submitted");
    checks.check(
        app.live_status.to_ascii_lowercase().contains("pending"),
        "the refusal is explained",
    );
    app.check_sale_status();
    checks.check(!app.receipt_hidden, "the recovery action still finds the sale");
    checks.check(app.cart.is_empty(), "the recovered sale clears the cart");
    checks.check(app.posts() == 0, "recovery only reads, it never posts");

    // Confirm refuses demo provenance.
    let mut app = PosApp::boot(BTreeMap::new(), Vec::new());
    app.add_to_cart("p-amer");
    app.cart.push(sample_line("sample-1", "Sample product 1", 9.9, true));
    app.render_cart();
    checks.check(
        app.confirm_disabled,
        "a stray demo line disables Confirm",
    );
    app.confirm_order();
    checks.check(app.posts() == 0, "Confirm never posts demo provenance");
    checks.check(
        app.live_status.to_ascii_lowercase().contains("sample"),
        "the refusal is explained",
    );
    checks.finish("4022_pos_reload_pending_provenance");
}

#[test]
fn pos_sample_mode_and_hardcoded_products_are_removed() {
    let mut checks = Checks::new();
    let recovery = suite("pos/pos-recovery.js");
    let html = suite("pos/pos.html");
    let pos = suite("pos/pos.js");
    for needle in [
        "var VERSION = 2;",
        "app.restoreCart = function () {",
        "if (!data || data.version !== VERSION || !Array.isArray(data.cart)) return;",
    ] {
        checks.contains(&recovery, needle, "POS recovery contract");
    }
    for (name, source) in [
        ("pos-recovery.js", recovery.as_str()),
        ("pos.html", html.as_str()),
        ("pos.js", pos.as_str()),
    ] {
        for removed in [
            "toggleSampleMode",
            "sampleMode",
            "sampleBackup",
            "pos-sample-toggle",
            "pos-sample-banner",
            "SAMPLE-1",
            "SAMPLE-2",
            "sample-1",
            "sample-2",
        ] {
            checks.check(
                !source.contains(removed),
                &format!("{name} must not ship local POS sample mode ({removed})"),
            );
        }
    }
    checks.finish("4022_pos_sample_removed");
}
