//! Offline rollout regression for #4388 — sanitized Pluggy support matrix,
//! selected-account scope and pending production permissions.
//!
//! The fixture is sanitized sandbox data only; the test asserts it never
//! claims live bank coverage and that every production entry stays disabled
//! with `production_permissions_pending`.

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

const INSTITUTIONS: [&str; 5] = [
    "banco-do-brasil",
    "itau",
    "bradesco",
    "santander",
    "nubank",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn fixture() -> Value {
    let rel = "scripts/botcheck/tests/fixtures/issue_4388/pluggy_partial_payment_journey.json";
    let text = read(rel);
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {rel}: {error}"))
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("fixture field `{key}` must be a string"))
}

#[test]
fn pluggy_fixture_scope_matrix_and_production_pending_documentation_are_sanitized() {
    let fixture = fixture();
    assert_eq!(text(&fixture, "provider"), "pluggy");
    assert_eq!(text(&fixture, "environment"), "sandbox");
    assert_eq!(
        fixture.get("bank_coverage_established").and_then(Value::as_bool),
        Some(false),
        "a sandbox fixture alone never establishes bank coverage"
    );
    assert_eq!(text(&fixture, "production_permissions"), "pending");
    contains(
        text(&fixture, "coverage_note"),
        "does not establish live bank coverage",
        "sandbox coverage disclaimer",
    );

    let consent = fixture
        .get("consent")
        .unwrap_or_else(|| panic!("fixture is missing `consent`"));
    let item_id = text(consent, "item_id");
    let connector_id = text(consent, "connector_id");
    let consent_id = text(consent, "consent_id");
    assert_ne!(item_id, connector_id);
    assert_ne!(item_id, consent_id);
    assert_ne!(connector_id, consent_id);
    assert_eq!(consent.get("pending_approval").and_then(Value::as_bool), Some(false));

    let accounts = fixture
        .get("accounts")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("fixture is missing `accounts`"));
    let connected = accounts
        .iter()
        .filter(|account| {
            account.get("eligible").and_then(Value::as_bool) == Some(true)
                && account.get("selected").and_then(Value::as_bool) == Some(true)
                && account.get("limitation").map(Value::is_null).unwrap_or(false)
        })
        .collect::<Vec<_>>();
    assert_eq!(connected.len(), 1, "only the selected eligible account is returned");
    let selected = connected[0];
    assert_eq!(text(selected, "id"), "acc-business-checking-brl-001");
    assert_eq!(text(selected, "currencyCode"), "BRL");
    assert!(!text(selected, "masked_label").contains(text(selected, "number")));
    for account in accounts {
        if text(account, "id") == text(selected, "id") {
            continue;
        }
        assert!(
            account.get("eligible").and_then(Value::as_bool) == Some(false),
            "unsupported fixture accounts must not be eligible"
        );
        assert!(
            !account.get("limitation").map(Value::is_null).unwrap_or(true),
            "unsupported fixture accounts must carry a limitation"
        );
    }

    let matrix = fixture
        .get("support_matrix")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("fixture is missing `support_matrix`"));
    for institution in INSTITUTIONS {
        let sandbox_checking = matrix.iter().find(|entry| {
            text(*entry, "institution") == institution
                && text(*entry, "environment") == "sandbox"
                && text(*entry, "account_type") == "business_checking"
        });
        let sandbox_checking = sandbox_checking
            .unwrap_or_else(|| panic!("matrix is missing {institution} sandbox checking"));
        assert_eq!(sandbox_checking.get("enabled").and_then(Value::as_bool), Some(true));
        assert!(sandbox_checking.get("limitation").map(Value::is_null).unwrap_or(false));

        let sandbox_savings = matrix.iter().find(|entry| {
            text(*entry, "institution") == institution
                && text(*entry, "environment") == "sandbox"
                && text(*entry, "account_type") == "business_savings"
        });
        let sandbox_savings = sandbox_savings
            .unwrap_or_else(|| panic!("matrix is missing {institution} sandbox savings"));
        assert_eq!(sandbox_savings.get("enabled").and_then(Value::as_bool), Some(false));
        assert_eq!(text(sandbox_savings, "limitation"), "unsupported_account_type");
    }
    for entry in matrix {
        if text(entry, "environment") == "production" {
            assert_eq!(entry.get("enabled").and_then(Value::as_bool), Some(false));
            assert_eq!(text(entry, "limitation"), "production_permissions_pending");
        }
    }

    let policy = read("botserver/crates/botintegrations/src/banking_pluggy.rs");
    for needle in [
        "production_permissions_pending",
        "env_static == \"production\"",
        "\"business_checking\"",
        "\"business_savings\"",
    ] {
        contains(&policy, needle, "Pluggy support matrix policy");
    }
    let consent_flow = read("botserver/crates/botintegrations/src/banking_pluggy_consent.rs");
    contains(
        &consent_flow,
        "production permissions are pending provider confirmation",
        "Pluggy activation rejects production while pending",
    );
    let sync = read("botserver/crates/botintegrations/src/banking_pluggy_sync.rs");
    contains(
        &sync,
        "production permissions are pending provider confirmation",
        "Pluggy sync rejects production while pending",
    );
    contains(&sync, "\"billing_posting\"", "Pluggy sync reports Billing posting mode");
    contains(&sync, "\"none\"", "Pluggy sync never posts Billing payments");

    let banking_doc = read("botbook/src/07-user-interface/apps/banking.md");
    contains(
        &banking_doc,
        "Production permissions are pending provider confirmation",
        "BotBook documents pending production permissions",
    );
    contains(
        &banking_doc,
        "A sandbox fixture does not establish bank coverage",
        "BotBook documents sandbox coverage limitation",
    );
    let english = read("botlib/locales/en/integrations.ftl");
    for key in [
        "integrations-banking-pluggy-production-pending =",
        "integrations-banking-pluggy-limitation-production-permissions-pending =",
    ] {
        contains(&english, key, "Pluggy production-pending UI copy");
    }
}
