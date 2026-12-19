//! Offline source contracts for POS mobile reflow and keyboard handling (#4444).

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn layout_tracks_visual_viewport_and_reveals_keyboard_fields() {
    let layout = read("botui/ui/suite/pos/pos-layout.js");
    for needle in [
        "window.visualViewport",
        "--pos-visible-height",
        "data-pos-layout",
        "data-pos-height",
        "pos-keyboard-open",
        "orientationchange",
        "visualViewport.addEventListener('resize'",
        "visualViewport.addEventListener('scroll'",
        "container.addEventListener('focusin'",
        "revealActiveField",
        "revealQtyLine",
    ] {
        assert!(layout.contains(needle), "layout contract missing `{needle}`");
    }
}

#[test]
fn css_keeps_touch_targets_and_checkout_reachable_in_compact_carts() {
    let css = read("botui/ui/suite/pos/pos.css");
    for needle in [
        "max-height:var(--pos-visible-height",
        "overflow:hidden",
        "@container pos-cart (max-width:420px)",
        "@container pos-cart (max-width:340px)",
        "@container pos (max-height:560px)",
        "pos-container.pos-keyboard-open .pos-cart",
        ".pos-cart-qty button{width:44px;height:44px",
        ".pos-cart-item-remove{width:44px;height:44px",
        ".pos-confirm-btn{width:100%;min-height:44px",
    ] {
        assert!(css.contains(needle), "POS mobile CSS contract missing `{needle}`");
    }
}

#[test]
fn checkout_markup_keeps_tax_payment_confirm_and_recovery_controls() {
    let html = read("botui/ui/suite/pos/pos.html");
    for needle in [
        "id=\"posTaxRate\"",
        "inputmode=\"decimal\"",
        "id=\"pos-confirm\"",
        "id=\"pos-undo\"",
        "id=\"pos-clear\"",
        "data-method=\"cash\"",
        "data-method=\"card\"",
        "data-method=\"pix\"",
    ] {
        assert!(html.contains(needle), "checkout control missing `{needle}`");
    }
}
