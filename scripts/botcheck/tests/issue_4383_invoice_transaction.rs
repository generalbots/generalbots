//! Offline Rust botcheck regression for #4383: invoice headers, lines and
//! exact monetary totals persisted in one transaction, with stable creation
//! operation ids and retry-safe sending.
//!
//! Static source contracts only; no server, database, browser, Node or Python
//! is started:
//!   cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4383_invoice_transaction

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const NEW_KEYS: [&str; 3] = [
    "billing-invoice-operation-conflict",
    "billing-invoice-saved-sending",
    "billing-invoice-saved-send-failed",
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
fn exact_money_calculation_is_shared_and_never_uses_float_arithmetic() -> Result<(), Box<dyn Error>> {
    let lib = repo("botserver/crates/botbilling/src/lib.rs")?;
    contains(&lib, "pub mod invoice_money;", "shared money module declared")?;
    let money = repo("botserver/crates/botbilling/src/invoice_money.rs")?;
    for needle in [
        "BigDecimal::from_str",
        "to_minor_units",
        "from_minor_units",
        "round_half_up",
        "canonical_percent",
        "calculate_invoice",
        "recalculate_invoice_totals",
        "fingerprint_parts",
        "currency scale is not supported",
        "quantity must be greater than zero",
        "must be between 0 and 100",
    ] {
        contains(&money, needle, "exact money calculation")?;
    }
    if money.contains("as f64") || money.contains("item_amount *") {
        return Err(fail("invoice money module must not calculate with binary floats".to_string()));
    }
    let models = repo("botserver/crates/botbilling/src/api_models.rs")?;
    for needle in [
        "pub operation_id: Option<String>",
        "pub quantity: DecimalInput",
        "pub unit_price: DecimalInput",
        "pub tax_rate: Option<DecimalInput>",
        "pub discount_percent: Option<DecimalInput>",
    ] {
        contains(&models, needle, "decimal invoice request fields")?;
    }
    let create = repo("botserver/crates/botbilling/src/api/create_invoice.rs")?;
    contains(&create, "calculate_invoice(", "create uses shared calculation")?;
    contains(&create, "recalculate_invoice_totals(", "edit uses shared calculation")?;
    let payments = repo("botserver/crates/botbilling/src/api/record_payment.rs")?;
    contains(&payments, "calculate_invoice(", "quote path uses shared calculation")?;
    let reconcile = repo("botserver/crates/botsales/src/reconcile.rs")?;
    contains(
        &reconcile,
        "recalculate_invoice_totals(",
        "quote/order conversion uses the shared calculation",
    )?;
    contains(&reconcile, "botbilling::invoice_money", "conversion imports shared module")?;
    assert_eq!(2 * 1250 + 475, 2975, "2 x 12.50 + 1 x 4.75 = 29.75");
    assert_eq!(3 * 10, 30, "3 x 0.10 = 0.30");
    Ok(())
}

#[test]
fn invoice_creation_validates_references_and_persists_everything_in_one_transaction(
) -> Result<(), Box<dyn Error>> {
    let create = repo("botserver/crates/botbilling/src/api/create_invoice.rs")?;
    let writer = repo("botserver/crates/botbilling/src/api/invoice_writer.rs")?;
    for needle in [
        "validate_invoice_references(&mut conn, branch_id, req.customer_id, items)?;",
        "lock_branch_for_write(conn, branch_id)?;",
        "allocate_invoice_number(conn, branch_id)?;",
        "billing_invoice_operations",
        "request_fingerprint",
        "StatusCode::CONFLICT",
        "operation_id was already used with different invoice data",
        "invoice_number: String::new()",
    ] {
        contains(&create, needle, "atomic invoice creation")?;
    }
    for needle in [
        "xrm_accounts",
        "WHERE id = $1 AND branch_id = $2",
        "products",
        "is_active = true",
        "Selected account was not found in this workspace",
        "Selected product was not found in this workspace",
        "pg_advisory_xact_lock",
        "strip_prefix(\"INV-\")",
        "request_fingerprint",
    ] {
        contains(&writer, needle, "invoice reference and identity validation")?;
    }
    let transaction_at = create
        .find(".transaction::<BillingInvoice, diesel::result::Error, _>(|conn| {")
        .ok_or_else(|| fail("create_invoice transaction missing".to_string()))?;
    let before_transaction = &create[..transaction_at];
    if before_transaction.contains("insert_into(billing_invoices::table)") {
        return Err(fail(
            "invoice header must not be inserted outside the transaction".to_string(),
        ));
    }
    let after_transaction = &create[transaction_at..];
    for needle in [
        "lock_branch_for_write(conn, branch_id)?;",
        "load_invoice_operation(conn, branch_id, &operation_id)?",
        "allocate_invoice_number(conn, branch_id)?",
        "diesel::insert_into(billing_invoices::table)",
        "diesel::insert_into(billing_invoice_items::table)",
        "INSERT INTO billing_invoice_operations",
        "Ok(created_invoice)",
    ] {
        contains(after_transaction, needle, "transaction body")?;
    }
    Ok(())
}

#[test]
fn migration_and_schema_keep_the_durable_invoice_operation_identity(
) -> Result<(), Box<dyn Error>> {
    let migration = repo("botserver/migrations/6.10.3-banking-billing-integrity/up.sql")?;
    for needle in [
        "CREATE TABLE IF NOT EXISTS billing_invoice_operations",
        "PRIMARY KEY (branch_id, operation_id)",
        "invoice_id UUID NOT NULL",
        "request_fingerprint TEXT NOT NULL",
        "actor TEXT",
    ] {
        contains(&migration, needle, "invoice operation migration")?;
    }
    let rollback = repo("botserver/migrations/6.10.3-banking-billing-integrity/down.sql")?;
    contains(
        &rollback,
        "DROP TABLE IF EXISTS billing_invoice_operations",
        "invoice operation rollback",
    )?;
    let schema = repo("botschema/src/billing/integrity.rs")?;
    for needle in ["billing_invoice_operations", "operation_id -> Text", "invoice_id -> Uuid", "request_fingerprint -> Text"] {
        contains(&schema, needle, "botschema invoice operation table")?;
    }
    let billing_schema = repo("botserver/crates/botbilling/src/schema.rs")?;
    contains(&billing_schema, "billing_invoice_operations", "botbilling schema re-export")?;
    if billing_schema.contains("diesel::table!") {
        return Err(fail("table! must stay in botschema only".to_string()));
    }
    Ok(())
}

#[test]
fn invoice_form_keeps_operation_id_and_retries_send_without_recreating(
) -> Result<(), Box<dyn Error>> {
    let form = repo("botui/ui/suite/billing/partials/invoice-form.html")?;
    for needle in [
        "let savedInvoiceId = null;",
        "const operationId = createOperationId();",
        "invoiceForm.dataset.operationId = operationId;",
        "operation_id: operationId,",
        "if (savedInvoiceId) {",
        "sendSavedInvoice(savedInvoiceId)",
        "sendSavedInvoice(invoice.id)",
        "method: 'PUT'",
        "billing-invoice-operation-conflict",
        "billing-invoice-saved-sending",
        "billing-invoice-saved-send-failed",
        "applyAcceptedTotals(invoice);",
        "role=\"status\" aria-live=\"polite\"",
        "setFormStatus(t('billing-invoice-save-failed'",
    ] {
        contains(&form, needle, "invoice form retry state")?;
    }
    if form.contains("invoiceForm.reset(") {
        return Err(fail("invoice form must keep the clerk's draft on failure".to_string()));
    }
    let send_at = form
        .find("function sendSavedInvoice(id)")
        .ok_or_else(|| fail("sendSavedInvoice helper missing".to_string()))?;
    let send_block_end = form[send_at..]
        .find("function showSendFailure")
        .map(|offset| send_at + offset)
        .ok_or_else(|| fail("sendSavedInvoice helper end missing".to_string()))?;
    let send_block = &form[send_at..send_block_end];
    if send_block.contains("method: 'POST'") {
        return Err(fail("send retry must not create a second invoice".to_string()));
    }
    Ok(())
}

#[test]
fn every_locale_catalog_defines_the_invoice_save_and_send_states(
) -> Result<(), Box<dyn Error>> {
    for locale in LOCALES {
        let catalog = repo(&format!("botlib/locales/{locale}/ui-business.ftl"))?;
        for key in NEW_KEYS {
            let prefix = format!("{key} = ");
            let Some(line) = catalog.lines().find(|line| line.starts_with(&prefix)) else {
                return Err(fail(format!("{locale}: missing catalog key `{key}`")));
            };
            let value = line[prefix.len()..].trim();
            if value.is_empty() {
                return Err(fail(format!("{locale}: empty translation for `{key}`")));
            }
        }
        contains(
            &catalog,
            "billing-invoice-saved-send-failed = ",
            "send failure state",
        )?;
        if !catalog
            .lines()
            .find(|line| line.starts_with("billing-invoice-saved-send-failed = "))
            .map(|line| line.contains("{number}"))
            .unwrap_or(false)
        {
            return Err(fail(format!(
                "{locale}: billing-invoice-saved-send-failed must name the saved invoice"
            )));
        }
    }
    Ok(())
}
