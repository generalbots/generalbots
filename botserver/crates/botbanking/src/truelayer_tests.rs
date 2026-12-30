//! Offline unit coverage for the controlled TrueLayer fixtures (#4392).
//!
//! These tests compile with the botbanking crate's existing dependencies and
//! exercise the same pure policy/normalization code used by the server adapter
//! and shared importer. No network, Vault, database, cargo or live provider is
//! required to reason about them.

use serde_json::Value;

use crate::feed_core::FeedLedger;
use crate::truelayer::{
    evaluate_truelayer_selection, import_truelayer_transactions, validate_truelayer_read_scopes,
    TruelayerError, TruelayerImportContext, TruelayerSelectionRequest, READ_ONLY_SCOPES,
};
use crate::truelayer_eligibility::{
    LIMIT_ACCOUNT_NOT_GRANTED, LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT, LIMIT_UNSUPPORTED_COUNTRY,
};

fn fixture(kind: &str) -> Value {
    let raw = match kind {
        "gbp" => include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scripts/botcheck/tests/fixtures/truelayer_fixtures/truelayer_gbp.json"
        )),
        "eur" => include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scripts/botcheck/tests/fixtures/truelayer_fixtures/truelayer_eur.json"
        )),
        other => panic!("unknown fixture: {other}"),
    };
    serde_json::from_str(raw).expect("controlled fixture is valid JSON")
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn selection(value: &Value) -> TruelayerSelectionRequest {
    TruelayerSelectionRequest {
        country: value
            .get("deployment_country")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        institution: value
            .get("institution")
            .cloned()
            .unwrap_or(Value::Null),
        accounts: value
            .get("accounts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        granted_accounts: strings(value, "granted_accounts"),
        scopes: strings(value, "scopes"),
        provider_enabled: value
            .get("provider_enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        business_requested: value
            .get("business_requested")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    }
}

fn transactions(value: &Value) -> Vec<Value> {
    value
        .get("transactions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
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
fn controlled_gbp_and_eur_fixtures_verify_regional_eligibility_independently() {
    let gbp = fixture("gbp");
    let eur = fixture("eur");
    for (fixture_value, country, currency, timezone, account_id, expected_mask) in [
        (&gbp, "GB", "GBP", "Europe/London", "acc-gb-business-1", "••••5678"),
        (&eur, "FR", "EUR", "Europe/Berlin", "acc-fr-business-1", "••••0189"),
    ] {
        let request = selection(fixture_value);
        let report = evaluate_truelayer_selection(&request);
        assert!(report.ready, "fixture {country} selection must be ready");
        assert!(report.institution.eligible);
        assert!(report.institution.business_supported);
        assert_eq!(report.institution.country, country);
        assert_eq!(report.institution.currency, currency);
        assert!(report.actionable_reason.is_none());
        let eligible = report.ensure_ready().expect("eligible selection");
        assert_eq!(eligible.len(), 1);
        assert_eq!(eligible[0].provider_account_id, account_id);
        assert_eq!(eligible[0].currency, currency);
        assert_eq!(eligible[0].country, country);
        assert_eq!(eligible[0].timezone, timezone);
        assert_eq!(eligible[0].account_type, "business_checking");
        assert_eq!(eligible[0].masked_account, expected_mask);
        assert!(eligible[0].display_name_masked.contains("••••"));
        let rejected = report
            .accounts
            .iter()
            .filter(|decision| decision.account_id != account_id)
            .collect::<Vec<_>>();
        assert!(!rejected.is_empty(), "fixture includes unsupported accounts");
        assert!(rejected.iter().all(|decision| !decision.eligible));
        let raw_number = if country == "GB" {
            "12345678"
        } else {
            "FR7630006000011234567890189"
        };
        assert!(!format!("{:?}", eligible[0]).contains(raw_number));
    }

    // Unsupported countries stay unavailable instead of blanket EU coverage.
    let mut swiss_institution = gbp["institution"].clone();
    swiss_institution["country"] = Value::String("CH".to_string());
    swiss_institution["countries"] = Value::Array(vec![Value::String("CH".to_string())]);
    let eligibility =
        crate::truelayer::evaluate_truelayer_institution(&swiss_institution, "CH", true);
    assert!(!eligibility.eligible);
    assert_eq!(eligibility.reason_code, Some(LIMIT_UNSUPPORTED_COUNTRY));
    assert!(eligibility.limitation.is_some());

    // Business support is checked per institution and fails closed.
    let mut personal_only = eur["institution"].clone();
    personal_only["business_accounts"] = Value::Bool(false);
    let eligibility =
        crate::truelayer::evaluate_truelayer_institution(&personal_only, "FR", true);
    assert!(!eligibility.eligible);
    assert_eq!(
        eligibility.reason_code,
        Some(LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT)
    );

    // Deployment switch disables an otherwise supported market.
    let mut disabled = selection(&gbp);
    disabled.provider_enabled = false;
    let report = evaluate_truelayer_selection(&disabled);
    assert!(!report.ready);
    assert!(report.eligible_accounts.is_empty());
    assert!(report.ensure_ready().is_err());

    // Only explicitly selected accounts become eligible.
    let mut unselected = selection(&gbp);
    unselected.granted_accounts = vec!["some-other-account".to_string()];
    let report = evaluate_truelayer_selection(&unselected);
    assert!(!report.ready);
    let decision = report
        .accounts
        .iter()
        .find(|account| account.account_id == "acc-gb-business-1")
        .expect("selected account decision");
    assert!(!decision.eligible);
    assert_eq!(decision.reason_code, Some(LIMIT_ACCOUNT_NOT_GRANTED));
    assert!(report.eligible_accounts.is_empty());
    let error = report.ensure_ready().expect_err("not granted");
    assert!(matches!(error, TruelayerError::UnsupportedMarket { .. }));

    // Money-movement scopes are never accepted.
    for forbidden in ["payments", "mandates", "transfers", "payment_initiation"] {
        let scopes = vec!["accounts".to_string(), forbidden.to_string()];
        assert!(matches!(
            validate_truelayer_read_scopes(&scopes),
            Err(TruelayerError::ScopeNotReadOnly(_))
        ));
    }
    let read_only = READ_ONLY_SCOPES
        .iter()
        .map(|scope| (*scope).to_string())
        .collect::<Vec<_>>();
    assert!(validate_truelayer_read_scopes(&read_only).is_ok());
}

#[test]
fn gbp_and_eur_entries_with_equal_values_stay_independent() {
    let gbp = fixture("gbp");
    let eur = fixture("eur");
    let gb_rows = transactions(&gbp);
    let fr_rows = transactions(&eur);
    let mut ledger = FeedLedger::new("conn-1");

    let gb_outcome = import_truelayer_transactions(
        &mut ledger,
        &context("acc-gb-business-1", "GBP", "Europe/London"),
        "run-gb",
        &gb_rows,
        true,
    )
    .expect("GBP import");
    assert!(gb_outcome.rejected.is_empty());
    assert!(gb_outcome.summary.is_verified());
    assert_eq!(gb_outcome.summary.added, gb_rows.len());

    let fr_outcome = import_truelayer_transactions(
        &mut ledger,
        &context("acc-fr-business-1", "EUR", "Europe/Berlin"),
        "run-fr",
        &fr_rows,
        true,
    )
    .expect("EUR import");
    assert!(fr_outcome.rejected.is_empty());
    assert_eq!(fr_outcome.summary.added, fr_rows.len());
    assert_eq!(
        ledger.transactions.len(),
        gb_rows.len() + fr_rows.len()
    );

    // The same provider transaction id and value in different accounts and
    // currencies must remain two independent stored rows.
    let shared: Vec<_> = ledger
        .transactions
        .iter()
        .filter(|stored| stored.key.external_transaction_id == "shared-id")
        .collect();
    assert_eq!(shared.len(), 2);
    assert_ne!(shared[0].key.currency, shared[1].key.currency);
    assert_ne!(
        shared[0].key.source_account_id,
        shared[1].key.source_account_id
    );
    assert!(shared.iter().all(|stored| stored.transaction.amount_minor == 5_000));

    // Same account and currency but different account identity also stays
    // separate (renewal selecting another account cannot merge by value).
    let mut second_gb = context("acc-gb-business-2", "GBP", "Europe/London");
    second_gb.connection_id = "conn-1".to_string();
    let extra = gb_rows
        .iter()
        .find(|row| row.get("transaction_id").and_then(Value::as_str) == Some("shared-id"))
        .cloned()
        .expect("shared fixture row");
    let outcome = import_truelayer_transactions(
        &mut ledger,
        &second_gb,
        "run-gb-2",
        &[extra],
        true,
    )
    .expect("second GBP account import");
    assert_eq!(outcome.summary.added, 1);
    let shared: Vec<_> = ledger
        .transactions
        .iter()
        .filter(|stored| stored.key.external_transaction_id == "shared-id")
        .collect();
    assert_eq!(shared.len(), 3);

    // Equal values inside one account but with distinct provider ids stay
    // distinct settled receipts too.
    let gbp_credits = ledger.eligible_receipt_credits("branch-1", "GBP");
    assert_eq!(gbp_credits.len(), 4);
    assert_eq!(
        gbp_credits
            .iter()
            .filter(|stored| stored.transaction.amount_minor == 2_500)
            .count(),
        2
    );
    let eur_credits = ledger.eligible_receipt_credits("branch-1", "EUR");
    assert_eq!(eur_credits.len(), 3);
    assert_eq!(
        eur_credits
            .iter()
            .filter(|stored| stored.transaction.amount_minor == 2_500)
            .count(),
        2
    );

    // Pending and settled entries remain separate statuses, and direction is
    // normalized as signed minor units without double negation.
    let pending = ledger
        .transactions
        .iter()
        .find(|stored| stored.key.external_transaction_id == "gb-tx-pending-1")
        .expect("GBP pending row");
    assert_eq!(
        pending.transaction.status,
        crate::feed_core::FeedStatus::Pending
    );
    assert_eq!(pending.transaction.amount_minor, -1_250);
    let posted = ledger
        .transactions
        .iter()
        .find(|stored| stored.key.external_transaction_id == "gb-tx-posted-1")
        .expect("GBP posted row");
    assert_eq!(
        posted.transaction.status,
        crate::feed_core::FeedStatus::Posted
    );
    assert_eq!(posted.transaction.amount_minor, -1_250);
    let credit = ledger
        .transactions
        .iter()
        .find(|stored| stored.key.external_transaction_id == "gb-tx-boundary-1")
        .expect("GBP credit row");
    assert_eq!(credit.transaction.amount_minor, 2_500);

    // Masked descriptions, references and account labels never retain raw
    // synthetic account numbers.
    let rendered = format!("{:?}", ledger.transactions);
    for raw in [
        "12345678",
        "87654321",
        "55551234",
        "100012345678",
        "9988776655",
        "FR7630006000011234567890189",
        "200098765432",
    ] {
        assert!(!rendered.contains(raw), "raw fixture detail leaked: {raw}");
    }
}
