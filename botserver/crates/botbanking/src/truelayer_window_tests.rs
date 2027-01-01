//! Overlapping-window and DST boundary coverage for TrueLayer (#4392).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::Value;

use crate::feed_core::FeedLedger;
use crate::truelayer::{
    default_timezone, import_truelayer_transactions, local_booking_date, local_day_bounds,
    retrieval_window, TruelayerError, TruelayerImportContext,
};

fn gbp_fixture() -> Value {
    let raw = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scripts/botcheck/tests/fixtures/truelayer_fixtures/truelayer_gbp.json"
    ));
    serde_json::from_str(raw).expect("controlled GBP fixture is valid JSON")
}

fn context(account_id: &str, currency: &str, timezone: &str) -> TruelayerImportContext {
    TruelayerImportContext {
        branch_id: "branch-1".to_string(),
        environment: "production".to_string(),
        connection_id: "conn-1".to_string(),
        account_id: account_id.to_string(),
        currency: currency.to_string(),
        timezone: timezone.to_string(),
    }
}

#[test]
fn overlapping_windows_spanning_local_midnight_commit_each_settled_row_once() {
    let gbp = gbp_fixture();
    let rows = gbp
        .get("transactions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let london_start =
        NaiveDate::from_ymd_opt(2026, 3, 29).expect("valid spring DST date");
    let (spring_start, spring_end) =
        local_day_bounds(london_start, "Europe/London").expect("spring bounds");
    assert_eq!(spring_end - spring_start, Duration::hours(23));

    let autumn_start =
        NaiveDate::from_ymd_opt(2026, 10, 25).expect("valid autumn DST date");
    let (autumn_begin, autumn_end) =
        local_day_bounds(autumn_start, "Europe/London").expect("autumn bounds");
    assert_eq!(autumn_end - autumn_begin, Duration::hours(25));

    assert_eq!(
        local_booking_date("2026-03-29T23:30:00Z", "Europe/London")
            .expect("GBP boundary date"),
        NaiveDate::from_ymd_opt(2026, 3, 30).expect("local next day")
    );
    assert_eq!(
        local_booking_date("2026-03-29T22:30:00Z", "Europe/London")
            .expect("GBP previous local date"),
        NaiveDate::from_ymd_opt(2026, 3, 29).expect("local day")
    );
    assert_eq!(
        local_booking_date("2026-03-29T22:30:00Z", "Europe/Berlin")
            .expect("EUR boundary date"),
        NaiveDate::from_ymd_opt(2026, 3, 30).expect("Berlin next day")
    );
    assert_eq!(
        local_booking_date("2026-03-29T21:30:00Z", "Europe/Berlin")
            .expect("EUR previous local date"),
        NaiveDate::from_ymd_opt(2026, 3, 29).expect("Berlin day")
    );
    assert_eq!(default_timezone("GB"), Some("Europe/London"));
    assert_eq!(default_timezone("FR"), Some("Europe/Berlin"));

    // Two overlapping retrieval windows both include the local date boundary
    // rows and are expressed as UTC instants honoring the DST transition.
    let first = retrieval_window(
        NaiveDate::from_ymd_opt(2026, 3, 29).expect("start"),
        NaiveDate::from_ymd_opt(2026, 3, 31).expect("end"),
        "Europe/London",
        0,
    )
    .expect("first window");
    let second = retrieval_window(
        NaiveDate::from_ymd_opt(2026, 3, 30).expect("start"),
        NaiveDate::from_ymd_opt(2026, 3, 31).expect("end"),
        "Europe/London",
        1,
    )
    .expect("overlapping window");
    assert_eq!(first.from_utc, second.from_utc);
    assert_eq!(first.to_utc, second.to_utc);
    assert_eq!(first.from_query(), "2026-03-29T00:00:00Z");
    assert_eq!(first.to_query(), "2026-03-30T23:00:00Z");
    assert_eq!(second.from_local, NaiveDate::from_ymd_opt(2026, 3, 29).expect("padded"));

    let in_window = |row: &Value| -> bool {
        let timestamp = row
            .get("timestamp")
            .and_then(Value::as_str)
            .unwrap_or("");
        let parsed = DateTime::parse_from_rfc3339(timestamp)
            .map(|value| value.with_timezone(&Utc))
            .expect("fixture timestamp");
        parsed >= first.from_utc && parsed < first.to_utc
    };
    let first_page: Vec<Value> = rows.iter().filter(|row| in_window(row)).cloned().collect();
    let second_page: Vec<Value> = rows.iter().filter(|row| in_window(row)).cloned().collect();
    assert!(first_page.len() >= 2);
    assert_eq!(first_page.len(), second_page.len());
    assert!(first_page.iter().any(|row| {
        row.get("transaction_id").and_then(Value::as_str) == Some("gb-tx-boundary-1")
    }));

    let context = context("acc-gb-business-1", "GBP", "Europe/London");
    let mut ledger = FeedLedger::new("conn-1");
    let first_outcome = import_truelayer_transactions(
        &mut ledger,
        &context,
        "run-window-1",
        &first_page,
        true,
    )
    .expect("first overlapping window");
    assert!(first_outcome.summary.is_verified());
    assert_eq!(first_outcome.summary.added, first_page.len());
    let after_first = ledger.clone();

    let second_outcome = import_truelayer_transactions(
        &mut ledger,
        &context,
        "run-window-2",
        &second_page,
        true,
    )
    .expect("second overlapping window");
    assert!(second_outcome.summary.is_verified());
    assert_eq!(second_outcome.summary.added, 0);
    assert_eq!(second_outcome.summary.updated, 0);
    assert_eq!(second_outcome.summary.skipped, second_page.len());
    assert_eq!(ledger.transactions, after_first.transactions);
    assert_eq!(ledger.transactions.len(), first_page.len());
    assert_eq!(
        ledger
            .transactions
            .iter()
            .filter(|stored| stored.key.external_transaction_id == "gb-tx-boundary-1")
            .count(),
        1
    );
    let boundary = ledger
        .transactions
        .iter()
        .find(|stored| stored.key.external_transaction_id == "gb-tx-boundary-1")
        .expect("boundary row");
    assert_eq!(boundary.transaction.booking_date, "2026-03-30");
    let previous_day = ledger
        .transactions
        .iter()
        .find(|stored| stored.key.external_transaction_id == "gb-tx-boundary-2")
        .expect("previous day row");
    assert_eq!(previous_day.transaction.booking_date, "2026-03-29");

    // Expired consent stops the import and preserves the last verified data.
    let before_expired = ledger.clone();
    let blocked = import_truelayer_transactions(
        &mut ledger,
        &context,
        "run-window-3",
        &second_page,
        false,
    );
    assert!(matches!(blocked, Err(TruelayerError::ImportFailed(_))));
    assert_eq!(ledger, before_expired);
}
