use super::pos_quantity_model::{PosModel, RECOVERY_KEY};
use super::support::{require_absent, require_locale_key_line, require_text, suite};
use serde_json::Value;

#[test]
fn invalid_quantities_keep_line_total_recovery_and_announce() {
    let mut model = PosModel::committed_three();
    let saved = model.store.get(RECOVERY_KEY).cloned();
    let total = model.total_text.clone();
    let cases = [
        ("2.9", "whole number from 1 to 5"),
        ("8", "whole number from 1 to 5"),
        ("", "enter a quantity from 1 to 5"),
        ("-1", "whole number from 1 to 5"),
        ("abc", "whole number from 1 to 5"),
    ];
    for (value, pattern) in cases {
        model.preview_qty("p-amer", value);
        let accepted = model.set_qty("p-amer", value);
        assert!(!accepted, "{value:?} is refused");
        assert_eq!(model.cart.len(), 1, "{value:?} keeps the cart line");
        assert_eq!(model.cart[0].qty, 3, "{value:?} keeps the committed three units");
        assert_eq!(model.total_text, total, "{value:?} keeps the $12.00 total");
        assert_eq!(
            model.store.get(RECOVERY_KEY),
            saved.as_ref(),
            "{value:?} leaves the recovery record untouched"
        );
        let node = match model.nodes.get("p-amer") {
            Some(node) => node,
            None => {
                assert!(false, "quantity node exists");
                return;
            }
        };
        assert_eq!(
            node.attrs.get("aria-invalid").map(String::as_str),
            Some("true"),
            "{value:?} marks the input invalid"
        );
        assert_eq!(node.hint, "Qty 1–5", "{value:?} shows the allowed range");
        assert!(
            node.error_text.contains(pattern),
            "{value:?} explains the accepted range: {}",
            node.error_text
        );
        assert!(
            node.error_text.contains("Cafe Americano"),
            "{value:?} names the item"
        );
        assert!(
            node.error_text.contains("still has 3"),
            "{value:?} states the committed quantity"
        );
        assert!(model.has_pending_qty_edit(), "{value:?} stays an unresolved edit");

        model.confirm_order();
        assert_eq!(
            model.order_posts, 0,
            "{value:?} blocks confirmation before any order is posted"
        );
        assert!(
            model.live_status.contains("Fix the highlighted quantity"),
            "{value:?} explains why confirmation was refused"
        );
        assert_eq!(model.cart[0].qty, 3, "{value:?} still has three units after refused confirm");

        model.reset_qty("p-amer");
        let node = match model.nodes.get("p-amer") {
            Some(node) => node,
            None => {
                assert!(false, "quantity node exists after reset");
                return;
            }
        };
        assert_eq!(node.input_value, "3", "Escape after {value:?} restores the committed value");
        assert_eq!(
            node.attrs.get("aria-invalid"),
            None,
            "Escape after {value:?} clears aria-invalid"
        );
        assert!(node.error_hidden, "Escape after {value:?} hides the inline error");
        assert!(!model.has_pending_qty_edit(), "Escape after {value:?} resolves the edit");
        assert_eq!(model.cart[0].qty, 3, "Escape after {value:?} keeps the three units");
    }

    let mut no_undo = PosModel::committed_three();
    no_undo.set_qty("p-amer", "8");
    no_undo.undo_cart();
    assert_eq!(
        no_undo.cart[0].qty, 1,
        "one Undo after an invalid entry steps back to the state before the last valid commit"
    );
    assert_eq!(no_undo.cart.len(), 1, "the line is still present");

    let mut valid = PosModel::committed_three();
    valid.set_qty("p-amer", "4");
    assert_eq!(valid.cart[0].qty, 4, "four commits once");
    assert_eq!(valid.total_text, "$16.00", "four units total $16.00");
    let saved_cart = valid.saved_cart();
    let saved_qty = saved_cart
        .as_ref()
        .and_then(|cart| cart.get(0))
        .and_then(|line| line.get("qty"))
        .and_then(Value::as_i64);
    assert_eq!(saved_qty, Some(4), "the committed four units reach the recovery record");
    valid.undo_cart();
    assert_eq!(valid.cart[0].qty, 3, "Undo restores the committed three units");
    assert_eq!(valid.total_text, "$12.00", "Undo restores the $12.00 total");

    let mut removal = PosModel::committed_three();
    removal.set_qty("p-amer", "0");
    assert!(removal.cart.is_empty(), "an explicit zero is the deliberate removal");
    assert!(
        removal.live_status.contains("Cafe Americano was removed"),
        "the removal names the item"
    );
    assert!(removal.confirm_disabled, "an empty cart cannot be confirmed");
    assert_eq!(
        removal.store.get(RECOVERY_KEY),
        None,
        "the removal clears the recovery record"
    );
    removal.undo_cart();
    assert_eq!(removal.cart.len(), 1, "Undo restores the removed line");
    assert_eq!(removal.cart[0].qty, 3, "Undo restores its three units");

    let mut stock = PosModel::committed_three();
    if let Some(product) = stock.products.iter_mut().find(|product| product.id == "p-amer") {
        product.stock = 2;
    }
    stock.preview_qty("p-amer", "3");
    stock.set_qty("p-amer", "3");
    assert_eq!(stock.cart[0].qty, 3, "the committed line is not clamped by the new stock");
    if let Some(node) = stock.nodes.get("p-amer") {
        assert_eq!(node.hint, "Qty 1–2", "the range follows the current stock");
        assert!(
            node.error_text.contains("from 1 to 2"),
            "the error states the narrowed range"
        );
    }
    assert!(stock.has_pending_qty_edit(), "the over-stock edit stays unresolved");
    stock.set_qty("p-amer", "2");
    assert_eq!(stock.cart[0].qty, 2, "a value inside the new range commits");
    stock.update_qty("p-amer", 1);
    assert_eq!(stock.cart[0].qty, 2, "the increase control does not exceed stock");
    assert!(
        stock.live_status.contains("Only 2 in stock for Cafe Americano"),
        "the stock limit is announced instead of silently capped"
    );
}

#[test]
fn pos_template_and_catalogs_match_contract() {
    let pos = suite("pos/pos.js");
    require_text(&pos, "oninput=\"PosApp.previewQty", "quantity input validates while typing");
    require_text(&pos, "onchange=\"PosApp.setQty", "quantity input commits on change or blur");
    require_text(&pos, "PosApp.resetQty", "quantity input lets Escape restore committed value");
    require_text(
        &pos,
        "aria-describedby=\"pos-qty-hint-",
        "input points at the inline range",
    );
    require_absent(&pos, r"Math\.floor\(Number\(value\)\)", "old flooring coercion is gone");
    let quantity = suite("pos/pos-quantity.js");
    require_text(&quantity, "app.qtyEdit = function", "quantity validation module is shipped");
    require_text(&quantity, "app.setQty = function", "setQty validation is shipped");
    let recovery = suite("pos/pos-recovery.js");
    require_text(&recovery, "app.undoCart = function", "cart undo module is shipped");

    let html = suite("pos/pos.html");
    let order = [
        html.find("/suite/pos/pos.js"),
        html.find("/suite/pos/pos-quantity.js"),
        html.find("/suite/pos/pos-recovery.js"),
    ];
    match order {
        [Some(first), Some(second), Some(third)] => {
            assert!(
                second > first && third > second,
                "the page loads the quantity module after pos.js and before recovery"
            );
        }
        _ => assert!(false, "pos.html loads all three POS modules in order"),
    }

    let keys = [
        "pos-qty-range",
        "pos-qty-invalid",
        "pos-qty-blank",
        "pos-qty-removed",
        "pos-qty-restored",
        "pos-qty-confirm-blocked",
        "pos-qty-stock-limit",
    ];
    for key in keys {
        require_locale_key_line("botlib/locales/{locale}/ui-app-workflows.ftl", key);
    }
}

#[cfg(test)]
#[path = "pos_split_uses_usable_container_width_and_height.rs"]
mod pos_split_uses_usable_container_width_and_height;
