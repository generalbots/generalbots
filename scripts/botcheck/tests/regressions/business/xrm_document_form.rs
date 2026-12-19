//! Offline Rust botcheck regression for #4406.
//!
//! A quote or order draft must not keep a previous deal's customer, amount or
//! title, a blank amount must stay blank for server inheritance, quote fields
//! must not leak into order mode, and a delayed response must never mutate a
//! different draft. Source-only checks: no Node, Python, server or browser.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn missing(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn deal_and_product_inheritance_tracks_auto_values_and_conflicts() {
    let form = read("botui/ui/suite/xrm/xrm-document-form.js");
    contains(&form, "function syncInherited()", "inherited sync");
    contains(&form, "function inheritedValue(fieldName)", "inherited resolver");
    contains(&form, "function fieldSourceKey(fieldName)", "source identity");
    contains(&form, "control.value = inheritedValue(name);", "auto recompute");
    contains(&form, "product.addEventListener('change', function () {\n            syncInherited();", "product change recompute");
    contains(&form, "deal.addEventListener('change', function () {\n            syncInherited();", "deal change recompute");
    contains(&form, "function markEdited(name, value)", "manual edits are tracked");
    contains(&form, "conflicts[name] = true;", "source conflict detected");
    contains(&form, "control.setAttribute('aria-invalid', 'true');", "conflict marks field");
    contains(&form, "if (hasConflicts()) {", "conflict blocks submit");
    contains(&form, "focusFirstConflict();", "conflict focuses the field to correct");
    contains(&form, "productPrice(product)", "product price has server precedence");
    contains(&form, "return price !== '' ? price : dealValue(deal);", "deal fallback after product");
    missing(&form, "value || '0'", "blank amount converted to zero");
    missing(&form, "name.value = name.value ||", "stale field only filled when empty");
    missing(&form, "amount.value = amount.value ||", "stale amount only filled when empty");
}

#[test]
fn blank_amount_and_deliberate_zero_stay_distinct() {
    let form = read("botui/ui/suite/xrm/xrm-document-form.js");
    contains(&form, "body.amount = ref.amount.value;", "quote sends amount verbatim");
    contains(&form, "body.total = ref.total.value;", "order sends total verbatim");
    contains(&form, "var blank = String(value || '').trim() === '';", "blank clears the override");
    contains(&form, "edits[name] = !blank;", "explicit zero is an override");
    missing(&form, "parseInt(ref.amount.value", "amount must not be coerced");
}

#[test]
fn quote_and_order_fields_and_currency_are_separate_and_clear() {
    let form = read("botui/ui/suite/xrm/xrm-document-form.js");
    contains(&form, "var title = input('text', 'title');", "quote title input");
    contains(&form, "var delivery = input('text', 'delivery');", "order delivery input");
    contains(&form, "var amount = input('number', 'amount');", "quote value input");
    contains(&form, "var total = input('number', 'total');", "order total input");
    contains(&form, "refs.titleGroup.hidden = orders;", "title hidden in order mode");
    contains(&form, "refs.deliveryGroup.hidden = !orders;", "delivery hidden in quote mode");
    contains(&form, "refs.amountGroup.hidden = orders;", "value hidden in order mode");
    contains(&form, "refs.totalGroup.hidden = !orders;", "total hidden in quote mode");
    contains(&form, "refs.itemsGroup.hidden = !orders;", "item count hidden in quote mode");
    contains(&form, "refs.validGroup.hidden = orders;", "validity hidden in order mode");
    contains(&form, "resetDraft();", "mode change resets the shared draft");
    contains(&form, "function effectiveCurrency()", "effective currency resolver");
    contains(&form, "currency.readOnly = true;", "currency is explicit and read-only");
    contains(&form, "refs.currency.value = effectiveCurrency();", "currency follows the selection");
    contains(&form, "currency: effectiveCurrency(),", "payload carries the effective currency");
}

#[test]
fn delayed_responses_do_not_touch_other_drafts_and_lists_refresh_once() {
    let form = read("botui/ui/suite/xrm/xrm-document-form.js");
    contains(&form, "var draftSeq = 0;", "draft sequence");
    contains(&form, "var activeDraftId = 0;", "active draft identity");
    contains(&form, "{ id: activeDraftId, kind: formKind }", "draft kind captured on submit");
    contains(&form, "refs.create.disabled = pending;", "repeat submit disabled while pending");
    contains(&form, "if (refs.create.disabled || pendingDraftId === activeDraftId) return;", "pending submit guard");
    contains(&form, "if (pendingDraftId === draft.id) {", "only the pending draft re-enables the button");
    contains(&form, "if (activeDraftId === draft.id && formKind === draft.kind) {", "late success only resets its own draft");
    contains(&form, "if (activeDraftId !== draft.id || formKind !== draft.kind) return;", "late error is ignored for other drafts");
    contains(&form, "onCreated(draft.kind);", "confirmed creation names its kind");

    let catch_start = form.find(".catch(function (failed) {").unwrap_or(0);
    let catch_end = form.find("function build()").unwrap_or(form.len());
    let catch_block = &form[catch_start..catch_end];
    missing(catch_block, ".reset()", "failed save resets the form");
    missing(catch_block, ".hidden = true", "failed save hides the form");

    let quotes = read("botui/ui/suite/xrm/xrm-quotes.js");
    contains(&quotes, "onCreated: function (kind) {", "quotes receives created kind");
    contains(&quotes, "if (kind === 'orders') {\n                    loadOrders();", "order creation refreshes orders");
    contains(&quotes, "} else {\n                    loadQuotes();", "quote creation refreshes quotes");
    assert_eq!(
        quotes.matches("loadOne('/api/xrm/quotes'").count(),
        1,
        "quotes endpoint fetched once per refresh"
    );
    assert_eq!(
        quotes.matches("loadOne('/api/xrm/orders'").count(),
        1,
        "orders endpoint fetched once per refresh"
    );
}

#[test]
fn new_strings_exist_in_all_ten_locales() {
    let keys = ["xrm-document-conflict", "xrm-document-saving"];
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-xrm.ftl"));
        for key in keys {
            contains(&catalog, &format!("{key} ="), "locale key");
        }
        contains(&catalog, "xrm-currency =", "currency label");
    }
}
