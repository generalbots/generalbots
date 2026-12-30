//! Shared fixture helpers for #4388 offline billing-review regressions.

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

use crate::feed_core::{FeedLedger, ImportSummary, StagedImport};
use crate::feed_model::{FeedStatus, FeedTransaction};
use crate::receipt_core::{Credit, CreditStatus, ReviewState, AllocationKind};

pub const FIXTURE_REL: &str =
    "scripts/botcheck/tests/fixtures/pluggy_partial_payment_fixtures/pluggy_partial_payment_journey.json";

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

pub fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

pub fn fixture() -> Value {
    let text = read(FIXTURE_REL);
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {FIXTURE_REL}: {error}"))
}

pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("fixture field `{key}` must be a string"))
}

pub fn integer(value: &Value, key: &str) -> i64 {
    value
        .get(key)
        .and_then(Value::as_i64)
        .unwrap_or_else(|| panic!("fixture field `{key}` must be an integer"))
}

pub fn decimal_minor(raw: &Value) -> i64 {
    let rendered = match raw {
        Value::String(raw) => raw.trim().to_string(),
        Value::Number(raw) => raw.to_string(),
        _ => panic!("amount must be a string or number"),
    };
    let (negative, unsigned) = match rendered.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, rendered.as_str()),
    };
    let mut parts = unsigned.split('.');
    let whole = parts.next().unwrap_or("0");
    let fraction = parts.next().unwrap_or("");
    assert!(parts.next().is_none(), "amount has more than one decimal point");
    assert!(fraction.len() <= 2, "amount must have at most two decimals");
    let whole_minor: i64 = whole
        .parse()
        .unwrap_or_else(|error| panic!("invalid amount major units `{whole}`: {error}"));
    let fraction_minor: i64 = match fraction.len() {
        0 => 0,
        1 => {
            let padded = format!("{fraction}0");
            padded
                .parse()
                .unwrap_or_else(|error| panic!("invalid amount decimals `{padded}`: {error}"))
        }
        _ => fraction
            .parse()
            .unwrap_or_else(|error| panic!("invalid amount decimals `{fraction}`: {error}")),
    };
    let minor = whole_minor * 100 + fraction_minor;
    if negative {
        -minor
    } else {
        minor
    }
}

pub struct MappingContext {
    pub branch_id: String,
    pub connection_id: String,
    pub environment: String,
    pub account_id: String,
}

fn map_fixture_transaction(raw: &Value, context: &MappingContext) -> FeedTransaction {
    let currency = text(raw, "currency").to_ascii_uppercase();
    assert_eq!(currency, "BRL", "fixture only carries BRL movements");
    let amount = match raw.get("amount") {
        Some(value) => decimal_minor(value),
        None => panic!("fixture transaction amount is missing"),
    };
    let direction = raw
        .get("creditDebitType")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let signed = if direction.contains("debit") {
        -amount.abs()
    } else {
        amount.abs()
    };
    let status_text = text(raw, "status").to_ascii_lowercase();
    let status = FeedStatus::parse(&status_text)
        .unwrap_or_else(|| panic!("unsupported fixture status `{status_text}`"));
    let booking_date = text(raw, "bookingDate")
        .trim()
        .chars()
        .take(10)
        .collect::<String>();
    let value_date = raw
        .get("valueDate")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|value| value.as_str() != booking_date.as_str());
    let bank_reference = raw
        .get("providerId")
        .and_then(Value::as_str)
        .map(str::to_string);
    let pix_receipt_id = raw
        .get("pixReceiptId")
        .and_then(Value::as_str)
        .map(str::to_string);
    let description = raw
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_string);
    FeedTransaction {
        branch_id: context.branch_id.clone(),
        provider_slug: "pluggy".to_string(),
        environment: context.environment.clone(),
        connection_id: context.connection_id.clone(),
        source_account_id: context.account_id.clone(),
        external_id: Some(text(raw, "id").to_string()),
        revision: 1,
        status,
        amount_minor: signed,
        currency,
        booking_date,
        value_date,
        source_reference: bank_reference.or(pix_receipt_id),
        reversal_of: None,
        description_masked: description,
    }
}

pub fn import_pages(
    ledger: &mut FeedLedger,
    pages: &[Value],
    context: &MappingContext,
) -> (String, ImportSummary) {
    let first = pages
        .first()
        .unwrap_or_else(|| panic!("fixture run must contain at least one page"));
    let run_id = text(first, "run_id").to_string();
    let mut staged = StagedImport::begin(&run_id, &context.connection_id, None);
    let last_index = pages.len().saturating_sub(1);
    for (index, entry) in pages.iter().enumerate() {
        let page = entry
            .get("page")
            .unwrap_or_else(|| panic!("fixture page entry is missing `page`"));
        let rows = page
            .get("results")
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("fixture page is missing `results`"))
            .iter()
            .map(|row| map_fixture_transaction(row, context))
            .collect::<Vec<_>>();
        let next_cursor = page
            .get("nextPage")
            .and_then(Value::as_str)
            .map(str::to_string);
        if index == last_index {
            staged.stage_final_page(next_cursor, rows);
        } else {
            assert!(
                next_cursor.is_some(),
                "intermediate fixture page must carry a cursor"
            );
            staged.stage_page(next_cursor, rows);
        }
    }
    let summary = staged
        .commit(&mut *ledger, true)
        .unwrap_or_else(|error| panic!("fixture import failed: {error}"));
    (run_id, summary)
}

pub fn credits_from_ledger(ledger: &FeedLedger, branch_id: &str) -> Vec<Credit> {
    ledger
        .eligible_receipt_credits(branch_id, "BRL")
        .into_iter()
        .map(|stored| {
            let transaction = &stored.transaction;
            let external_id = transaction
                .external_id
                .clone()
                .unwrap_or_else(|| panic!("posted fixture credit has no external id"));
            Credit {
                id: format!("credit-{external_id}"),
                branch_id: transaction.branch_id.clone(),
                account_masked: "Banco do Brasil ••••8901".to_string(),
                booking_date: transaction.booking_date.clone(),
                amount_minor: transaction.amount_minor,
                currency: transaction.currency.clone(),
                status: CreditStatus::Posted,
                allocated_minor: 0,
                linked_payment_id: None,
                safe_payer_reference: transaction.source_reference.clone(),
                source_reference: transaction.source_reference.clone(),
                revision: 1,
            }
        })
        .collect()
}

pub fn new_payment_count(state: &ReviewState) -> usize {
    state
        .allocations
        .iter()
        .filter(|allocation| matches!(&allocation.kind, AllocationKind::NewPayment { .. }))
        .count()
}
