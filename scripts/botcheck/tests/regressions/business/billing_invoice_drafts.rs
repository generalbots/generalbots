//! Offline Rust contract checks for #4372: billing invoice drafts, line totals,
//! rejected saves and reopening a saved draft.
//!
//! These read the shipped source files only; no server, browser, Node, Python
//! or database is started.
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4372_billing_invoice_drafts

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn repo(relative: &str) -> Result<String, Box<dyn Error>> {
    let path = repo_root().join(relative);
    let text = fs::read_to_string(&path)
        .map_err(|error| std::io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    Ok(text)
}

fn fail(message: String) -> Box<dyn Error> {
    Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, message))
}

fn contains(source: &str, needle: &str, label: &str) -> Result<(), Box<dyn Error>> {
    if source.contains(needle) {
        return Ok(());
    }
    Err(fail(format!("{label}: missing `{needle}`")))
}

#[test]
fn invoice_form_keeps_blank_account_live_totals_and_editable_failed_saves(
) -> Result<(), Box<dyn Error>> {
    let form = repo("botui/ui/suite/billing/partials/invoice-form.html")?;

    // The account picker keeps its empty placeholder selected instead of
    // auto-selecting the first account after the option fragment loads.
    contains(
        &form,
        "id=\"invoice-account-id\" name=\"account_id\" class=\"form-select\" required hx-get=\"/api/xrm/accounts/search\" hx-trigger=\"load\" hx-swap=\"beforeend\"",
        "account picker preserves placeholder",
    )?;
    contains(
        &form,
        "<option value=\"\" data-i18n=\"billing-select-account\">Select account...</option>",
        "account placeholder option",
    )?;

    // Quantity and price edits recalculate while typing, not only on blur, and
    // both adding and removing a row recalculate the subtotal/total.
    contains(&form, "invoiceForm.addEventListener('input', function (event) {", "live input hook")?;
    contains(
        &form,
        "if (target.matches('input[name*=\"quantity\"], input[name*=\"unit_price\"]')) {",
        "line inputs matched",
    )?;
    contains(&form, "updateLineTotal(target);", "live line recalculation")?;
    contains(&form, "updateInvoiceTotals();\n            focusLineItem(next);", "removal recalculates")?;
    contains(&form, "container.appendChild(row);\n        lineItemIndex++;\n        updateInvoiceTotals();", "addition recalculates")?;

    // One in-flight save only; on rejection the buttons are re-enabled and the
    // form keeps the clerk's entries for correction.
    contains(&form, "let submitting = false;", "submit guard state")?;
    contains(&form, "if (submitting) return;", "duplicate submit rejected")?;
    contains(&form, "setSubmitting(true);", "submit guard set")?;
    contains(&form, "setSubmitting(false);\n                    setFormStatus(t('billing-invoice-save-failed'", "failed save restores form")?;
    contains(&form, "button.disabled = value;", "submit buttons disabled while saving")?;
    contains(
        &form,
        "const action = event.submitter && event.submitter.value === 'send' ? 'send' : 'draft';",
        "draft action selected",
    )?;
    contains(
        &form,
        "if (action === 'send' && invoice && invoice.id) {",
        "send request only for explicit send",
    )?;
    if form.contains("invoiceForm.reset(") {
        return Err(fail("invoice form must not reset entries on a rejected save".to_string()));
    }
    Ok(())
}

#[test]
fn create_invoice_validates_before_writing_and_inserts_atomically() -> Result<(), Box<dyn Error>> {
    let backend = repo("botserver/crates/botbilling/src/api/create_invoice.rs")?;

    contains(
        &backend,
        "if req.customer_id.is_none() && customer_name.is_empty() {",
        "account requirement validated",
    )?;
    contains(
        &backend,
        "\"Add at least one described line item\"",
        "line item requirement validated",
    )?;
    contains(
        &backend,
        "\"Each line item needs a description\"",
        "blank line description rejected",
    )?;
    contains(
        &backend,
        "\"Line item descriptions must be at most 500 characters\"",
        "line description length validated",
    )?;
    contains(
        &backend,
        "\"currency must be a 3-letter code\"",
        "currency length validated",
    )?;
    contains(
        &backend,
        ".transaction::<BillingInvoice, diesel::result::Error, _>(|conn| {",
        "invoice and items share one transaction",
    )?;

    let transaction_at = backend
        .find(".transaction::<BillingInvoice, diesel::result::Error, _>")
        .ok_or_else(|| fail("create_invoice transaction missing".to_string()))?;
    let before_transaction = &backend[..transaction_at];
    if before_transaction.contains("insert_into(billing_invoices::table)") {
        return Err(fail(
            "invoice header must not be inserted outside the transaction".to_string(),
        ));
    }
    let after_transaction = &backend[transaction_at..];
    contains(
        after_transaction,
        "diesel::insert_into(billing_invoices::table)",
        "header insert inside transaction",
    )?;
    contains(
        after_transaction,
        "diesel::insert_into(billing_invoice_items::table)",
        "item inserts inside transaction",
    )?;
    Ok(())
}

#[test]
fn invoice_list_and_saved_draft_review_keep_dates_currency_and_lines(
) -> Result<(), Box<dyn Error>> {
    let templates = repo("botui/ui/suite/billing/billing-templates.js")?;
    let rows = repo("botserver/crates/botbilling/src/billing_ui/handle_subscription_cancel.rs")?;
    let balance = repo("botui/ui/suite/billing/billing-balance.js")?;
    let invoice_lines = repo("botui/ui/suite/billing/billing-invoice-lines.js")?;
    let billing_html = repo("botui/ui/suite/billing/billing.html")?;
    let css = repo("botui/ui/suite/billing/billing-balance.css")?;

    contains(
        &templates,
        "billing-balance\\\">Balance</th>",
        "invoice list balance header",
    )?;
    contains(&rows, "class=\"invoice-balance\"", "invoice list balance cell")?;
    contains(&rows, "class=\"invoice-status\"", "invoice list status cell")?;

    contains(
        &balance,
        "state.items = Array.isArray(body.items) ? body.items : [];",
        "saved invoice items retained when reopened",
    )?;
    contains(&balance, "function renderLines()", "invoice line render hook")?;
    contains(&balance, "lines.id = \"billing-balance-lines\";", "line section exists")?;
    contains(
        &billing_html,
        "<script src=\"/suite/billing/billing-invoice-lines.js?v=1\"></script>",
        "invoice lines module loaded",
    )?;
    contains(&invoice_lines, "function render(host, invoice, items)", "invoice line renderer")?;
    contains(
        &invoice_lines,
        "dates.append(fact(issueLabel, invoice.issue_date || \"—\"));",
        "issue date shown",
    )?;
    contains(
        &invoice_lines,
        "dates.append(fact(t(\"billing-due-date\", \"Due Date\"), invoice.due_date || \"—\"));",
        "due date shown",
    )?;
    contains(
        &invoice_lines,
        "money(item.amount, invoice.currency)",
        "line amount uses invoice currency",
    )?;
    contains(&css, ".billing-balance-line {", "line list styling")?;
    Ok(())
}

#[test]
fn every_locale_catalog_has_the_invoice_review_labels() -> Result<(), Box<dyn Error>> {
    let keys = [
        "billing-account",
        "billing-balance",
        "billing-currency",
        "billing-due-date",
        "billing-invoice-date",
        "billing-item-description",
        "billing-item-price",
        "billing-item-qty",
        "billing-item-total",
        "billing-line-items",
        "billing-save-draft",
        "billing-invoice-required",
        "billing-invoice-save-failed",
    ];
    for locale in LOCALES {
        let dir = repo_root().join("botlib/locales").join(locale);
        let mut catalog = String::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("ftl") {
                catalog.push_str(&fs::read_to_string(&path)?);
                catalog.push('\n');
            }
        }
        for key in keys {
            let prefix = format!("{key} = ");
            if !catalog.lines().any(|line| line.starts_with(prefix.as_str())) {
                return Err(fail(format!("{locale}: missing catalog key `{key}`")));
            }
        }
    }
    Ok(())
}
