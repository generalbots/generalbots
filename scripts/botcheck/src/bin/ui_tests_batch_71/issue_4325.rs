use super::pos_4325_model::{is_sample_line, Pos, RECOVERY_KEY};
use super::support::{require_locale_key_line, require_text, suite};

#[test]
fn invalid_quantity_entries_keep_line_total_recovery_and_undo() {
    let mut pos = Pos::new();
    pos.add_product("p-coffee");
    pos.add_product("p-cake");
    pos.add_product("p-cake");
    assert!(pos.set_qty("p-coffee", "3"));
    assert_eq!(pos.line_qty("p-coffee"), 3, "coffee starts at three units");
    assert_eq!(pos.line_qty("p-cake"), 2, "the second product stays at two units");
    assert_eq!(pos.line_total_cents("p-coffee"), 1200, "coffee line is $12.00");
    assert_eq!(pos.total_cents(), 1700, "the two-product cart totals $17.00");

    let saved = pos.store.get(RECOVERY_KEY).cloned();
    let lines = pos.cart.clone();
    let total = pos.total_cents();
    let undo_len = pos.undo.len();
    let renders = pos.render_count;
    let cases = [
        ("", "enter a quantity from 1 to 5"),
        ("-1", "enter a whole number from 1 to 5"),
        ("-0", "enter a whole number from 1 to 5"),
        ("2.9", "enter a whole number from 1 to 5"),
        ("0.0", "enter a whole number from 1 to 5"),
        ("8", "enter a whole number from 1 to 5"),
        ("abc", "enter a whole number from 1 to 5"),
        ("1e0", "enter a whole number from 1 to 5"),
    ];
    for (value, pattern) in cases {
        pos.preview_qty("p-coffee", value);
        assert!(!pos.set_qty("p-coffee", value), "{value:?} is refused");
        assert_eq!(pos.cart, lines, "{value:?} keeps both cart lines");
        assert_eq!(pos.line_qty("p-coffee"), 3, "{value:?} keeps the committed three units");
        assert_eq!(pos.total_cents(), total, "{value:?} keeps the $17.00 total");
        assert_eq!(pos.store.get(RECOVERY_KEY), saved.as_ref(), "{value:?} keeps recovery unchanged");
        assert_eq!(pos.undo.len(), undo_len, "{value:?} adds no undo step");
        assert_eq!(pos.render_count, renders, "{value:?} does not re-render the cart");
        assert!(pos.qty_invalid, "{value:?} marks the input invalid");
        let message = pos.qty_error.clone().unwrap_or_default();
        assert!(message.contains(pattern), "{value:?} explains the range: {message}");
        assert!(message.contains("Coffee"), "{value:?} names the item: {message}");
        assert!(message.contains("still has 3"), "{value:?} states the committed units: {message}");
        assert_eq!(pos.pending_qty.as_deref(), Some("p-coffee"), "{value:?} stays unresolved");
        pos.reset_qty("p-coffee");
        assert!(!pos.qty_invalid, "Escape after {value:?} clears the inline error");
        assert!(pos.pending_qty.is_none(), "Escape after {value:?} closes the edit");
        assert_eq!(pos.cart, lines, "Escape after {value:?} keeps both lines");
    }
}

#[test]
fn valid_commit_updates_once_and_undo_survives_reopen() {
    let mut pos = Pos::new();
    pos.add_product("p-coffee");
    pos.add_product("p-cake");
    pos.add_product("p-cake");
    assert!(pos.set_qty("p-coffee", "3"));
    assert_eq!(pos.total_cents(), 1700);

    let renders = pos.render_count;
    let undo_len = pos.undo.len();
    assert!(pos.set_qty("p-coffee", "4"), "four units commits");
    assert_eq!(pos.render_count, renders + 1, "a valid commit renders the cart once");
    assert_eq!(pos.undo.len(), undo_len + 1, "a valid commit records one undo step");
    assert_eq!(pos.line_qty("p-coffee"), 4);
    assert_eq!(pos.line_total_cents("p-coffee"), 1600, "the line total updates once to $16.00");
    assert_eq!(pos.total_cents(), 2100, "the cart total updates once to $21.00");
    let saved_cart = pos.store.get(RECOVERY_KEY).cloned().unwrap_or_default();
    assert!(saved_cart.contains("\"qty\":4"), "the committed four units reach recovery");
    pos.undo();
    assert_eq!(pos.line_qty("p-coffee"), 3, "Undo restores the previous quantity");
    assert_eq!(pos.total_cents(), 1700, "Undo restores the previous total");
    assert_eq!(pos.line_qty("p-cake"), 2, "Undo keeps the other line intact");

    assert!(pos.set_qty("p-coffee", "5"));
    assert_eq!(pos.total_cents(), 2500);
    let mut reopened = Pos::new();
    reopened.store = pos.store.clone();
    reopened.restore();
    assert_eq!(reopened.line_qty("p-coffee"), 5, "reopening restores the cart quantity");
    assert_eq!(reopened.line_qty("p-cake"), 2, "reopening restores the second line");
    assert_eq!(reopened.total_cents(), 2500, "reopening restores the total");
    assert!(!reopened.undo.is_empty(), "recovery restores the undo history");
    reopened.undo();
    assert_eq!(reopened.line_qty("p-coffee"), 3, "Undo after reopening restores the previous quantity");
    assert_eq!(reopened.total_cents(), 1700, "Undo after reopening restores the previous total");
}

#[test]
fn explicit_remove_and_stock_change_never_silently_change_a_line() {
    let mut pos = Pos::new();
    pos.add_product("p-coffee");
    pos.add_product("p-cake");
    pos.add_product("p-cake");
    assert!(pos.set_qty("p-coffee", "3"));
    pos.remove_line("p-cake");
    assert_eq!(pos.cart.len(), 1, "the explicit remove drops only that line");
    assert_eq!(pos.line_qty("p-coffee"), 3, "the other line stays intact");
    assert_eq!(pos.total_cents(), 1200, "the total follows the removed line");
    pos.undo();
    assert_eq!(pos.line_qty("p-cake"), 2, "Undo restores the removed line and quantity");
    assert_eq!(pos.total_cents(), 1700, "Undo restores the total before removal");

    if let Some(item) = pos.products.iter_mut().find(|item| item.id == "p-coffee") {
        item.stock = 2;
    }
    let saved = pos.store.get(RECOVERY_KEY).cloned();
    let undo_len = pos.undo.len();
    pos.preview_qty("p-coffee", "3");
    assert!(!pos.set_qty("p-coffee", "3"), "a newly over-stock committed value is refused, not capped");
    assert_eq!(pos.line_qty("p-coffee"), 3, "the stock change does not silently cap the line");
    assert_eq!(pos.total_cents(), 1700, "the stock change does not alter the total");
    assert_eq!(pos.store.get(RECOVERY_KEY), saved.as_ref(), "the stock change does not rewrite recovery");
    assert_eq!(pos.undo.len(), undo_len, "the refused over-stock edit adds no undo step");
    let message = pos.qty_error.clone().unwrap_or_default();
    assert!(message.contains("from 1 to 2"), "the edit discloses the narrowed range: {message}");
    assert!(message.contains("still has 3"), "the edit keeps the committed units: {message}");

    let renders = pos.render_count;
    let undo_before = pos.undo.len();
    pos.update_qty("p-coffee", 1);
    assert_eq!(pos.line_qty("p-coffee"), 3, "increase over stock never silently caps or removes the line");
    assert_eq!(pos.total_cents(), 1700, "the refused increase leaves the total intact");
    assert_eq!(pos.render_count, renders, "the refused increase does not re-render the cart");
    assert_eq!(pos.undo.len(), undo_before, "the refused increase adds no undo step");
    assert!(pos.last_message().contains("Only 2 in stock for Coffee"));

    assert!(pos.set_qty("p-coffee", "2"), "a value inside the narrowed range commits");
    assert_eq!(pos.line_qty("p-coffee"), 2);
    assert_eq!(pos.total_cents(), 1300, "coffee 2 at $4.00 plus cake 2 at $2.50 totals $13.00");
}

#[test]
fn sample_and_ordinary_carts_stay_separate() {
    let mut pos = Pos::new();
    pos.add_product("p-coffee");
    pos.add_product("p-cake");
    pos.add_product("p-cake");
    assert!(pos.set_qty("p-coffee", "3"));
    pos.payment_method = "card".to_string();
    pos.checkout_reference = Some("ref-normal".to_string());
    let saved_cart = pos.store.get(RECOVERY_KEY).cloned();
    let total = pos.total_cents();

    pos.toggle_sample_mode();
    assert!(pos.sample_mode, "sample mode is on");
    assert!(pos.cart.is_empty(), "the demonstration starts from an empty basket");
    assert_eq!(pos.total_cents(), 0, "the demonstration total starts at zero");
    assert_eq!(pos.store.get(RECOVERY_KEY), saved_cart.as_ref(), "entering sample mode keeps normal recovery");
    pos.add_product("sample-1");
    pos.add_product("sample-1");
    assert_eq!(pos.cart.len(), 1, "the demonstration owns its own line");
    assert_eq!(pos.line_qty("sample-1"), 2, "sample lines use the sample quantity");
    assert!(pos.line("sample-1").map_or(false, is_sample_line), "demo lines carry provenance");
    assert_eq!(pos.total_cents(), 1980, "the sample line prices from the sample catalog");
    assert_eq!(pos.store.get(RECOVERY_KEY), saved_cart.as_ref(), "sample lines never reach recovery");

    pos.toggle_sample_mode();
    assert!(!pos.sample_mode, "sample mode is off");
    assert_eq!(pos.line_qty("p-coffee"), 3, "the ordinary line quantity is restored");
    assert_eq!(pos.line_qty("p-cake"), 2, "the ordinary second line is restored");
    assert_eq!(pos.total_cents(), total, "the ordinary total is restored");
    assert_eq!(pos.payment_method, "card", "the ordinary payment selection is restored");
    assert_eq!(pos.checkout_reference.as_deref(), Some("ref-normal"), "the ordinary checkout reference is restored");
    assert!(!pos.undo.is_empty(), "the ordinary undo stack is restored");
    let raw = pos.store.get(RECOVERY_KEY).cloned().unwrap_or_default();
    assert!(!raw.contains("sample-"), "no sample line is stored for normal checkout");
    pos.undo();
    assert_eq!(pos.line_qty("p-coffee"), 1, "Undo stays inside the ordinary history");
    assert_eq!(pos.total_cents(), 900, "one ordinary change is undone, not a sample change");

    pos.toggle_sample_mode();
    pos.add_product("sample-2");
    let mut reloaded = Pos::new();
    reloaded.store = pos.store.clone();
    reloaded.restore();
    assert!(!reloaded.sample_mode, "reloading during sample mode opens the ordinary cart");
    assert_eq!(reloaded.line_qty("p-coffee"), 1, "reloading during sample mode restores the parked quantity");
    assert_eq!(reloaded.line_qty("p-cake"), 2, "reloading during sample mode restores the parked second line");
    assert!(reloaded.cart.iter().all(|line| !is_sample_line(line)), "no sample line survives a reload");
}

#[test]
fn pos_template_catalogs_and_recovery_contract_are_present() {
    let quantity = suite("pos/pos-quantity.js");
    require_text(
        &quantity,
        "if (!/^[0-9]+$/.test(text))",
        "quantity validation checks the typed text is whole digits before Number()",
    );
    require_text(&quantity, "app.qtyEdit = function", "quantity validator is shipped");
    require_text(&quantity, "app.setQty = function", "setQty validator is shipped");
    let pos = suite("pos/pos.js");
    require_text(&pos, "oninput=\"PosApp.previewQty", "quantity input previews validation");
    require_text(&pos, "onchange=\"PosApp.setQty", "quantity input commits on change");
    require_text(&pos, "PosApp.resetQty", "quantity input supports Escape restore");
    let recovery = suite("pos/pos-recovery.js");
    require_text(&recovery, "undo: storageUndo(undo)", "recovery persists the normal undo history");
    require_text(&recovery, "if (Array.isArray(data.undo))", "recovery restores the undo history");
    require_text(&recovery, "app.undoCart = function", "cart undo action is shipped");
    require_text(&recovery, "app.toggleSampleMode = function", "sample mode isolation is shipped");
    let keys = [
        "pos-qty-range",
        "pos-qty-invalid",
        "pos-qty-blank",
        "pos-qty-removed",
        "pos-qty-restored",
        "pos-qty-confirm-blocked",
        "pos-qty-stock-limit",
        "pos-undo",
        "pos-undo-done",
    ];
    for key in keys {
        require_locale_key_line("botlib/locales/{locale}/ui-app-workflows.ftl", key);
    }
}
