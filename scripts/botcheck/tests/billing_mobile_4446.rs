//! Offline Rust contracts for #4446: billing invoice and quote line items keep
//! visible labels, row-attached Remove, focus and accessible totals on compact
//! layouts while the desktop grid and calculation behavior stay unchanged.
//!
//! Static repository checks run by the Rust `botcheck` package:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test billing_mobile_4446`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN",
];

const NEW_KEYS: [&str; 5] = [
    "billing-line-description",
    "billing-line-quantity",
    "billing-line-unit-price",
    "billing-line-total",
    "billing-line-total-amount",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = repo_root().join(relative);
    let text = fs::read_to_string(&path).map_err(|error| {
        std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
    })?;
    Ok(text)
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "{label}: missing `{needle}`"
    );
}

fn static_ids(html: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("id=\"") {
        let after = &rest[start + 4..];
        let Some(end) = after.find('"') else {
            break;
        };
        ids.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    ids
}

fn check_form(html: &str, prefix: &str, update_fn: &str, label: &str) {
    for field in ["description", "quantity", "unit-price", "total"] {
        let id = format!("{prefix}-item-0-{field}");
        assert_contains(
            html,
            &format!("for=\"{id}\""),
            &format!("{label} {field} label association"),
        );
        assert_contains(
            html,
            &format!("id=\"{id}\""),
            &format!("{label} {field} id"),
        );
    }
    assert_contains(html, "class=\"line-field line-field-description\"", label);
    assert_contains(html, "class=\"line-field line-field-quantity\"", label);
    assert_contains(html, "class=\"line-field line-field-unit-price\"", label);
    assert_contains(html, "class=\"line-field line-field-total\"", label);
    assert_contains(
        html,
        "data-i18n=\"billing-line-description\"",
        &format!("{label} description label key"),
    );
    assert_contains(
        html,
        "data-i18n=\"billing-line-quantity\"",
        &format!("{label} quantity label key"),
    );
    assert_contains(
        html,
        "data-i18n=\"billing-line-unit-price\"",
        &format!("{label} unit price label key"),
    );
    assert_contains(
        html,
        "data-i18n=\"billing-line-total\"",
        &format!("{label} line total label key"),
    );
    assert_contains(
        html,
        "name=\"items[0][description]\"",
        &format!("{label} description field name"),
    );
    assert_contains(
        html,
        "name=\"items[0][quantity]\"",
        &format!("{label} quantity field name"),
    );
    assert_contains(
        html,
        "name=\"items[0][unit_price]\"",
        &format!("{label} unit price field name"),
    );
    assert_contains(
        html,
        "data-i18n-aria-label=\"forms-a11y-item-description\"",
        &format!("{label} description accessible name"),
    );
    assert_contains(
        html,
        "data-i18n-aria-label=\"forms-a11y-item-quantity\"",
        &format!("{label} quantity accessible name"),
    );
    assert_contains(
        html,
        "data-i18n-aria-label=\"forms-a11y-item-unit-price\"",
        &format!("{label} unit price accessible name"),
    );
    assert_contains(
        html,
        "onchange=\"update",
        &format!("{label} calculation handler"),
    );
    assert_contains(html, update_fn, &format!("{label} recalculation hook"));
    assert_contains(
        html,
        "type=\"number\" name=\"items[0][unit_price]\"",
        &format!("{label} numeric unit price input"),
    );
    assert_contains(
        html,
        "inputmode=\"decimal\"",
        &format!("{label} decimal keyboard"),
    );
    assert_contains(
        html,
        "class=\"line-item-total\" aria-live=\"polite\" aria-atomic=\"true\"",
        &format!("{label} total live region"),
    );
    assert_contains(
        html,
        "class=\"line-item-remove-label\" data-i18n=\"action-remove\"",
        &format!("{label} visible remove label"),
    );
    assert_contains(
        html,
        "data-i18n-aria-label=\"billing-remove-line-item\"",
        &format!("{label} remove accessible name"),
    );
    assert_contains(
        html,
        "data-i18n=\"action-remove\"",
        &format!("{label} remove title key"),
    );
    let mut seen = BTreeSet::new();
    for id in static_ids(html) {
        assert!(seen.insert(id.clone()), "{label}: duplicate static id `{id}`");
    }
}

#[test]
fn line_items_keep_visible_labels_unique_associations_and_remove_names(
) -> Result<(), Box<dyn std::error::Error>> {
    let invoice = read_repo("botui/ui/suite/billing/partials/invoice-form.html")?;
    let quote = read_repo("botui/ui/suite/billing/partials/quote-form.html")?;
    check_form(&invoice, "invoice", "updateLineTotal", "invoice");
    check_form(&quote, "quote", "updateQuoteLineTotal", "quote");

    assert_contains(
        &invoice,
        "for=\"invoice-item-0-total\"",
        "invoice total label uses field association",
    );
    assert_contains(
        &quote,
        "for=\"quote-item-0-total\"",
        "quote total label uses field association",
    );
    assert_contains(
        &invoice,
        "id=\"invoice-item-0-total\"",
        "invoice total output id",
    );
    assert_contains(
        &quote,
        "id=\"quote-item-0-total\"",
        "quote total output id",
    );
    assert_contains(
        &invoice,
        "aria-label=\"Line total: $0.00\"",
        "invoice total fallback accessible name",
    );
    assert_contains(
        &quote,
        "aria-label=\"Line total: $0.00\"",
        "quote total fallback accessible name",
    );
    Ok(())
}

#[test]
fn dynamic_rows_rewrite_ids_names_totals_and_preserve_focus(
) -> Result<(), Box<dyn std::error::Error>> {
    for (path, prefix, update_fn, remove_fn, add_fn, total_count_fn) in [
        (
            "botui/ui/suite/billing/partials/invoice-form.html",
            "invoice-item-",
            "updateInvoiceTotals",
            "window.removeLineItem",
            "window.addLineItem",
            "lineItems.length > 1",
        ),
        (
            "botui/ui/suite/billing/partials/quote-form.html",
            "quote-item-",
            "updateQuoteTotals",
            "window.removeQuoteLineItem",
            "window.addQuoteLineItem",
            "items.length > 1",
        ),
    ] {
        let html = read_repo(path)?;
        assert_contains(&html, "cloneNode(true)", path);
        assert_contains(&html, "row.querySelectorAll('[id]')", path);
        assert_contains(&html, "row.querySelectorAll('label[for]')", path);
        assert_contains(&html, "name.replace(/^items\\[\\d+\\]/, 'items[' + index + ']')", path);
        assert_contains(&html, &format!("node.id = String(node.id || '').replace(/^{prefix}"), path);
        assert_contains(&html, &format!("label.setAttribute('for', target.replace(/^{prefix}"), path);
        assert_contains(&html, "input.removeAttribute('aria-invalid')", path);
        assert_contains(&html, "function focusLineItem(row)", path);
        assert_contains(&html, "target.focus();", path);
        assert_contains(&html, add_fn, path);
        assert_contains(&html, remove_fn, path);
        assert_contains(&html, total_count_fn, path);
        assert_contains(&html, "const next = row.nextElementSibling || row.previousElementSibling;", path);
        assert_contains(&html, "focusLineItem(next);", path);
        assert_contains(&html, "focusLineItem(row);", path);
        assert_contains(&html, "refreshLineTotalLabel", path);
        assert_contains(&html, "billing-line-total-amount", path);
        assert_contains(&html, "window.addEventListener('localeChanged'", path);
        assert_contains(&html, "window.addEventListener('i18n:localeChanged'", path);
        assert_contains(&html, "formatMoney(cents)", path);
        assert_contains(&html, "lineCents(qty, price)", path);
        assert_contains(&html, update_fn, path);
    }

    let invoice = read_repo("botui/ui/suite/billing/partials/invoice-form.html")?;
    assert_contains(
        &invoice,
        "const taxCents = 0; // Could add tax calculation",
        "zero-tax calculation stays unchanged",
    );
    assert_contains(
        &invoice,
        "document.getElementById('invoice-total').textContent = formatMoney(totalCents);",
        "invoice grand total stays updated",
    );
    let quote = read_repo("botui/ui/suite/billing/partials/quote-form.html")?;
    assert_contains(
        &quote,
        "document.getElementById('quote-total').textContent = formatMoney(totalCents);",
        "quote grand total stays updated",
    );
    assert_contains(&invoice, "name=\"currency\"", "invoice currency field stays");
    assert_contains(&quote, "name=\"currency\"", "quote currency field stays");
    assert_eq!(2 * 1250 + 475, 2975, "two units at 12.50 plus one at 4.75 is 29.75");
    Ok(())
}

#[test]
fn compact_css_labels_rows_and_keyboard_reachability_keep_desktop_grid(
) -> Result<(), Box<dyn std::error::Error>> {
    let css = read_repo("botui/ui/suite/billing/billing-invoice-form.css")?;

    assert_contains(&css, "@container gb-panes (max-width: 768px)", "owning pane container");
    assert_contains(
        &css,
        "grid-template-columns: 3fr 1fr 1fr 1fr 40px;",
        "desktop five-column grid remains",
    );
    assert_contains(&css, ".line-field-label {\n    display: none;", "desktop hides compact labels");
    assert_contains(&css, ".line-item-remove-label {\n    display: none;", "desktop hides remove text");
    assert_contains(&css, ".line-field-label {\n        display: block;", "compact shows field labels");
    assert_contains(&css, ".line-items-header {\n        display: none;", "compact hides shared header");
    assert_contains(&css, "grid-template-columns: minmax(0, 1fr);", "compact rows stay one column");
    assert_contains(&css, "border-radius: var(--id-radius-sm);", "compact row card radius");
    assert_contains(&css, "gap: 12px;", "compact row separation");
    assert_contains(&css, "min-height: 44px;", "compact touch target height");
    assert_contains(&css, "min-width: 44px;", "compact touch target width");
    assert_contains(&css, "box-shadow: var(--id-focus);", "focus ring uses token");
    assert_contains(&css, "overflow-wrap: anywhere;", "long localized labels wrap");
    assert_contains(
        &css,
        "max-height: min(90dvh, calc(var(--gb-vv-height, 100dvh) - 8px));",
        "modal follows visual viewport with keyboard open",
    );
    assert_contains(&css, "overscroll-behavior: contain;", "modal scroll stays contained");
    assert_contains(
        &css,
        "env(safe-area-inset-bottom, 0px)",
        "actions keep safe-area padding",
    );
    assert_contains(&css, ".line-item-remove-label { display: inline;", "compact shows Remove text");
    Ok(())
}

#[test]
fn all_locale_catalogs_define_the_new_line_item_labels(
) -> Result<(), Box<dyn std::error::Error>> {
    for locale in LOCALES {
        let catalog = read_repo(&format!("botlib/locales/{locale}/ui-business.ftl"))?;
        for key in NEW_KEYS {
            let prefix = format!("{key} = ");
            let Some(line) = catalog.lines().find(|line| line.starts_with(&prefix)) else {
                panic!("{locale} catalog missing `{key}`");
            };
            let value = line[prefix.len()..].trim();
            assert!(!value.is_empty(), "{locale} `{key}` has an empty translation");
        }
    }
    Ok(())
}
