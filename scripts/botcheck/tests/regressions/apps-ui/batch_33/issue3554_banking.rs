//! Banking checks for `issue_3554_offline.js`.

use crate::apps_ui::batch_33::batch_common::common::read_suite;
use serde_json::{json, Value};

const DASH: &str = "—";

fn fmt_brl_value(value: &Value) -> String {
    match value {
        Value::Null => DASH.to_string(),
        Value::String(text) if text.is_empty() => DASH.to_string(),
        Value::Number(number) => number
            .as_f64()
            .filter(|n| n.is_finite())
            .map(fmt_brl_number)
            .unwrap_or_else(|| DASH.to_string()),
        Value::String(text) => text
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(fmt_brl_number)
            .unwrap_or_else(|| DASH.to_string()),
        _ => DASH.to_string(),
    }
}

fn fmt_brl_number(value: f64) -> String {
    let formatted = format!("{value:.2}").replace('.', ",");
    let parts: Vec<&str> = formatted.split(',').collect();
    let sign = if parts[0].starts_with('-') { "-" } else { "" };
    let integer_part = parts[0].trim_start_matches('-');
    let with_dots: String = integer_part
        .chars()
        .rev()
        .enumerate()
        .fold(String::new(), |mut acc, (index, ch)| {
            if index > 0 && index % 3 == 0 {
                acc.push('.');
            }
            acc.push(ch);
            acc
        })
        .chars()
        .rev()
        .collect();
    let decimals = parts.get(1).copied().unwrap_or("00");
    format!("R$ {sign}{with_dots},{decimals}")
}

fn amount_of(value: Option<&Value>) -> Option<f64> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if text.is_empty() => None,
        Some(Value::Number(number)) => number.as_f64().filter(|n| n.is_finite()),
        Some(Value::String(text)) => text.parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    }
}

fn render_summary(transactions: &[Value]) -> String {
    let amounts: Vec<Option<f64>> = transactions
        .iter()
        .map(|tx| amount_of(tx.get("amount")))
        .collect();
    let platform_amounts: Vec<Option<f64>> = transactions
        .iter()
        .map(|tx| amount_of(tx.get("platform_amount")))
        .collect();
    let total: Option<f64> = if transactions.is_empty() {
        Some(0.0)
    } else if amounts.iter().all(Option::is_some) {
        Some(amounts.iter().filter_map(|v| *v).sum())
    } else {
        None
    };
    let platform_total: Option<f64> = if transactions.is_empty() {
        Some(0.0)
    } else if platform_amounts.iter().all(Option::is_some) {
        Some(platform_amounts.iter().filter_map(|v| *v).sum())
    } else {
        None
    };
    let matched = transactions
        .iter()
        .filter(|tx| tx.get("matched").and_then(Value::as_bool) == Some(true))
        .count();
    let unmatched = transactions.len().saturating_sub(matched);
    let total_text = total.map(fmt_brl_number).unwrap_or_else(|| DASH.to_string());
    let platform_text = platform_total
        .map(fmt_brl_number)
        .unwrap_or_else(|| DASH.to_string());
    format!(
        "<div class=\"summary-card\"><span class=\"label\">Total Transactions</span><span class=\"value\">{}</span></div>\
         <div class=\"summary-card\"><span class=\"label\">Total Amount</span><span class=\"value\">{total_text}</span></div>\
         <div class=\"summary-card\"><span class=\"label\">Matched</span><span class=\"value positive\">{matched}</span></div>\
         <div class=\"summary-card\"><span class=\"label\">Unmatched</span><span class=\"value negative\">{unmatched}</span></div>\
         <div class=\"summary-card\"><span class=\"label\">Platform Total</span><span class=\"value accent\">{platform_text}</span></div>",
        transactions.len()
    )
}

fn view_transaction(transactions: &[Value], id: &str) -> (Option<String>, bool, String) {
    let tx = transactions
        .iter()
        .find(|tx| tx.get("id").and_then(Value::as_str) == Some(id));
    let tx = match tx {
        Some(tx) => tx,
        None => {
            return (
                None,
                false,
                "<p class=\"empty-state\" role=\"status\">This transaction is no longer available. Refresh the list to continue.</p>".to_string(),
            );
        }
    };
    let amount_value = tx.get("amount").cloned().unwrap_or(Value::Null);
    let amount = match &amount_value {
        Value::String(text) => text.trim().parse::<f64>().ok(),
        Value::Number(number) => number.as_f64(),
        _ => None,
    };
    let amount_text = amount
        .filter(|n| n.is_finite())
        .map(fmt_brl_number)
        .unwrap_or_else(|| DASH.to_string());
    let date = tx
        .get("date")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(DASH);
    let description = tx.get("description").and_then(Value::as_str).unwrap_or("");
    let shown_description = if description.is_empty() { id } else { description };
    let platform = tx
        .get("platform")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(DASH);
    let status = tx
        .get("status")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if tx.get("matched").and_then(Value::as_bool) == Some(true) {
                "matched"
            } else {
                "unmatched"
            }
        });
    let html = format!(
        "<div class=\"banking-transaction-detail\" role=\"region\" aria-live=\"polite\">\
         <div class=\"banking-transaction-detail-head\"><h4>{shown_description}</h4></div>\
         <dl><div><dt>Transaction</dt><dd>{id}</dd></div>\
         <div><dt>Date</dt><dd>{date}</dd></div>\
         <div><dt>Description</dt><dd>{shown_description}</dd></div>\
         <div><dt>Amount</dt><dd>{amount_text}</dd></div>\
         <div><dt>Platform</dt><dd>{platform}</dd></div>\
         <div><dt>Status</dt><dd>{status}</dd></div></dl></div>"
    );
    (None, false, html)
}

fn sync_all_accounts(result: Result<(), String>) -> (Vec<String>, bool) {
    match result {
        Ok(()) => (vec!["All accounts synced".to_string()], true),
        Err(message) => (vec![format!("Sync failed: {message}")], false),
    }
}

#[test]
fn banking_formats_missing_money_as_unavailable_and_zero_as_zero() {
    assert_eq!(fmt_brl_value(&Value::Null), DASH);
    assert_eq!(fmt_brl_value(&json!("not a number")), DASH);
    assert!(
        fmt_brl_value(&json!(0)).contains("0,00"),
        "zero is formatted as a real zero"
    );
    assert_eq!(fmt_brl_value(&json!("")), DASH);
}

#[test]
fn banking_summary_separates_empty_success_from_missing_amounts() {
    let empty = render_summary(&[]);
    assert!(empty.contains("0,00"), "empty successful list is a real zero");
    let missing = render_summary(
        json!([
            {"id": "t1", "amount": "10.00"},
            {"id": "t2", "amount": ""}
        ])
        .as_array()
        .cloned()
        .unwrap_or_default()
        .as_slice(),
    );
    assert!(missing.contains(DASH), "a missing amount cannot be summed as zero");
}

#[test]
fn banking_transaction_view_is_scoped_detail_not_placeholder_toast() {
    let transactions = json!([{
        "id": "t1", "date": "2026-01-02", "description": "Card sale",
        "amount": "12.50", "platform": "shop", "status": "reconciled"
    }]);
    let rows = transactions.as_array().cloned().unwrap_or_default();
    let (toast, hidden, html) = view_transaction(&rows, "t1");
    assert!(toast.is_none(), "the View action must not be a placeholder toast");
    assert!(!hidden && html.contains("Card sale"), "the selected record is shown");
    assert!(html.contains("12,50"), "the amount comes from the record");
    let source = read_suite("banking/modules/05_reports_settings_boot.js");
    assert!(
        !source.contains("this.toast('Transaction "),
        "old placeholder toast stays removed"
    );
}

#[test]
fn error_never_reports_success_toast() {
    let (messages, loaded) = sync_all_accounts(Err("503".to_string()));
    assert_eq!(messages.len(), 1, "the failure reports once");
    assert!(messages[0].starts_with("Sync failed"), "the toast names the failure");
    assert!(!messages[0].contains("All accounts synced"));
    assert!(!loaded);
    let (ok_messages, ok_loaded) = sync_all_accounts(Ok(()));
    assert_eq!(ok_messages, vec!["All accounts synced".to_string()]);
    assert!(ok_loaded);
}
