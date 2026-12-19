use crate::apps_ui::batch_71::folder_root::support::{require_absent, require_locale_key_line, require_text, suite};
use regex::escape;

const COMPACT_WIDTH: i32 = 720;
const SHORT_HEIGHT: i32 = 560;
const KEYBOARD_INSET: i32 = 120;

#[derive(Debug, PartialEq, Eq)]
enum LayoutMode {
    Stack,
    Side,
}

#[derive(Debug, PartialEq, Eq)]
enum HeightMode {
    Short,
    Tall,
}

#[derive(Debug, PartialEq, Eq)]
struct LayoutState {
    layout: LayoutMode,
    height: HeightMode,
    keyboard: bool,
}

fn resolve_layout(width: i32, available_height: i32, keyboard_inset: i32) -> LayoutState {
    LayoutState {
        layout: if width > 0 && width <= COMPACT_WIDTH {
            LayoutMode::Stack
        } else {
            LayoutMode::Side
        },
        height: if available_height <= SHORT_HEIGHT {
            HeightMode::Short
        } else {
            HeightMode::Tall
        },
        keyboard: keyboard_inset > KEYBOARD_INSET,
    }
}

#[test]
fn pos_split_uses_usable_container_width_and_height() {
    assert_eq!(
        resolve_layout(360, 800, 0),
        LayoutState {
            layout: LayoutMode::Stack,
            height: HeightMode::Tall,
            keyboard: false,
        },
        "360x800 stacks and keeps the tall cart budget"
    );
    assert_eq!(
        resolve_layout(390, 844, 0),
        LayoutState {
            layout: LayoutMode::Stack,
            height: HeightMode::Tall,
            keyboard: false,
        },
        "390x844 stacks and keeps the tall cart budget"
    );
    assert_eq!(
        resolve_layout(844, 390, 0),
        LayoutState {
            layout: LayoutMode::Side,
            height: HeightMode::Short,
            keyboard: false,
        },
        "short landscape keeps the side split but enters the short-height cart"
    );
    assert_eq!(
        resolve_layout(600, 742, 0),
        LayoutState {
            layout: LayoutMode::Stack,
            height: HeightMode::Tall,
            keyboard: false,
        },
        "a narrow suite window on a wide desktop stacks from its own width"
    );
    assert_eq!(
        resolve_layout(390, 320, 240),
        LayoutState {
            layout: LayoutMode::Stack,
            height: HeightMode::Short,
            keyboard: true,
        },
        "an open keyboard reduces usable height and marks keyboard-open"
    );
    assert_eq!(
        resolve_layout(844, 300, 190),
        LayoutState {
            layout: LayoutMode::Side,
            height: HeightMode::Short,
            keyboard: true,
        },
        "landscape with the keyboard open shortens the whole cart surface"
    );
    assert_eq!(resolve_layout(720, 600, 0).layout, LayoutMode::Stack);
    assert_eq!(resolve_layout(721, 600, 0).layout, LayoutMode::Side);

    let layout = suite("pos/pos-layout.js");
    for needle in [
        "var COMPACT_WIDTH = 720;",
        "var SHORT_HEIGHT = 560;",
        "var KEYBOARD_INSET = 120;",
        "container.style.setProperty('--pos-visible-height', heightText);",
        "container.setAttribute('data-pos-layout', layout);",
        "container.setAttribute('data-pos-height', short);",
        "container.classList.toggle('pos-keyboard-open', keyboard);",
        "window.visualViewport",
        "window.addEventListener('orientationchange'",
        "window.addEventListener('resize'",
        "container.addEventListener('focusin'",
        "new window.ResizeObserver(scheduleLayout)",
        "app.revealQtyLine = revealQtyLine;",
        "revealElement(active);",
    ] {
        require_text(&layout, needle, "POS layout controller tracks usable size and focus");
    }
    for forbidden in [
        "fetch(",
        "loadProducts(",
        "renderCart(",
        "confirmOrder(",
        "persistCart(",
        "restoreCart(",
        "setInterval(",
    ] {
        require_absent(
            &layout,
            &escape(forbidden),
            "resize/rotation updates CSS only and never re-renders, refetches or resubmits the sale",
        );
    }
}

#[test]
fn pos_cart_line_reflows_without_hiding_identity_or_shrinking_targets() {
    let pos = suite("pos/pos.js");
    for needle in [
        "class=\"pos-cart-item-amount\"",
        "class=\"pos-cart-item-info\"",
        "class=\"pos-cart-qty\"",
        "class=\"pos-cart-item-total\"",
        "class=\"pos-cart-item-remove\"",
        "pos-qty-hint-",
        "pos-qty-error-",
        "pos-remove-item",
        "pos-decrease",
        "pos-increase",
    ] {
        require_text(&pos, needle, "POS line keeps identity, quantity, total, remove and validation");
    }
    let info = match pos.find("class=\"pos-cart-item-info\"") {
        Some(index) => index,
        None => {
            assert!(false, "POS line info wrapper exists");
            return;
        }
    };
    let qty = match pos.find("class=\"pos-cart-qty\"") {
        Some(index) => index,
        None => {
            assert!(false, "POS line quantity wrapper exists");
            return;
        }
    };
    let amount = match pos.find("class=\"pos-cart-item-amount\"") {
        Some(index) => index,
        None => {
            assert!(false, "POS line amount wrapper exists");
            return;
        }
    };
    assert!(
        info < qty && qty < amount,
        "the line keeps info, quantity/validation and amount/remove in one row template"
    );
    let qty_end = amount;
    let qty_markup = &pos[qty..qty_end];
    assert!(
        qty_markup.contains("pos-qty-hint-") && qty_markup.contains("pos-qty-error-"),
        "quantity validation remains attached to that line"
    );

    let css = suite("pos/pos.css");
    for needle in [
        "container-type:size;container-name:pos",
        "container-type:inline-size;container-name:pos-cart",
        "@container pos-cart (max-width:420px)",
        "@container pos-cart (max-width:340px)",
        "@container pos (max-width:720px)",
        "@container pos (max-height:560px)",
        "grid-template-areas:\"info info\" \"qty amount\"",
        "grid-template-areas:\"info\" \"qty\" \"amount\"",
        "white-space:normal;overflow:visible;text-overflow:clip;overflow-wrap:anywhere",
        "max-height:var(--pos-visible-height,var(--gb-vv-height,100dvh))",
        ".pos-cart{width:360px;min-width:0;display:flex;flex-direction:column;overflow-y:auto;",
        ".pos-cart-items{flex:0 0 auto;overflow:visible;padding:8px 16px}",
        ".pos-container.pos-keyboard-open .pos-cart{scroll-padding-bottom:12px}",
        ".pos-cart-qty button{width:44px;height:44px;",
        ".pos-cart-qty input{width:52px;height:44px;",
        ".pos-cart-item-remove{width:44px;height:44px;",
        "box-shadow:var(--id-focus)",
        "#pos-clear{color:var(--id-danger-text);border-color:var(--id-danger-line)}",
    ] {
        require_text(&css, needle, "POS responsive CSS covers line reflow, cart scrolling and focus");
    }
    require_absent(&css, r"max-height:50vh", "the old 50vh cart cap is gone");
    require_absent(&css, r"\b100vh\b", "the cart never relies on a fixed 100vh viewport");
}

#[test]
fn pos_layout_is_wired_after_cart_modules_and_keeps_recovery_controls_localized() {
    let html = suite("pos/pos.html");
    let pos = match html.find("/suite/pos/pos.js") {
        Some(index) => index,
        None => {
            assert!(false, "pos.js is loaded");
            return;
        }
    };
    let quantity = match html.find("/suite/pos/pos-quantity.js") {
        Some(index) => index,
        None => {
            assert!(false, "pos-quantity.js is loaded");
            return;
        }
    };
    let recovery = match html.find("/suite/pos/pos-recovery.js") {
        Some(index) => index,
        None => {
            assert!(false, "pos-recovery.js is loaded");
            return;
        }
    };
    let layout = match html.find("/suite/pos/pos-layout.js") {
        Some(index) => index,
        None => {
            assert!(false, "pos-layout.js is loaded");
            return;
        }
    };
    assert!(
        pos < quantity && quantity < recovery && recovery < layout,
        "the layout module loads after the cart, quantity and recovery modules"
    );
    for needle in [
        "class=\"pos-cart-actions\"",
        "class=\"pos-cart-recovery\"",
        "id=\"pos-confirm\"",
        "id=\"pos-undo\"",
        "id=\"pos-clear\"",
        "data-i18n=\"pos-confirm-order\"",
        "data-i18n=\"pos-undo\"",
        "data-i18n=\"pos-clear-cart\"",
    ] {
        require_text(&html, needle, "Confirm, Undo and Clear stay distinct and wired");
    }
    let layout_js = suite("pos/pos-layout.js");
    require_text(
        &layout_js,
        "Resizing only updates CSS variables/classes and reveals",
        "layout module documents that resize never re-renders or reloads",
    );
    let quantity_js = suite("pos/pos-quantity.js");
    require_text(
        &quantity_js,
        "if (typeof app.revealQtyLine === 'function') app.revealQtyLine(id);",
        "inline validation brings its own line into view",
    );
    let recovery_js = suite("pos/pos-recovery.js");
    for needle in [
        "order.client_reference = this.state.checkoutReference;",
        "?client_reference=",
        "app.restoreCart = function ()",
    ] {
        require_text(&recovery_js, needle, "the existing single-submit and recovery path stays intact");
    }
    for key in ["pos-confirm-order", "pos-undo", "pos-clear-cart"] {
        require_locale_key_line("botlib/locales/{locale}/ui-app-workflows.ftl", key);
    }
}
