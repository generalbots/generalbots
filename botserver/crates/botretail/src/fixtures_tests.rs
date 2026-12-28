//! Offline regression tests for the Retail sample fixture specification.

use super::*;
use std::collections::BTreeSet;

const FIXTURE_BRANCH_COUNT: usize = 2;
const FIXTURE_STOCK_COUNT: usize = 4;

#[test]
fn sample_fixture_has_two_branches_and_stock_at_both_with_one_low_row() {
    let branches = branches();
    assert_eq!(branches.len(), FIXTURE_BRANCH_COUNT);
    assert_eq!(branches.iter().map(|b| b.id).collect::<BTreeSet<_>>().len(), 2);
    assert!(branches.iter().all(|b| !b.name.is_empty() && !b.pricing_rules.as_array().map(|a| a.is_empty()).unwrap_or(true)));

    let stock = stock();
    assert_eq!(stock.len(), FIXTURE_STOCK_COUNT);
    let store_ids: BTreeSet<Uuid> = branches.iter().map(|b| b.id).collect();
    for row in &stock {
        assert!(store_ids.contains(&row.store_id), "stock store is one of the branches");
        assert!(row.min_stock > 0);
    }
    let downtown = branches[0].id;
    let mall = branches[1].id;
    assert!(stock.iter().any(|row| row.store_id == downtown));
    assert!(stock.iter().any(|row| row.store_id == mall));
    let low = low_stock_ids();
    assert_eq!(low.len(), 1, "exactly one fixture row is low");
    assert_eq!(low[0], STOCK_MUG_DOWNTOWN);
    assert!(stock.iter().any(|row| row.id == STOCK_TSHIRT_DOWNTOWN && row.on_hand - row.reserved > row.min_stock));
}

#[test]
fn sample_fixture_ids_are_distinct_and_deterministic() {
    let mut ids = BTreeSet::new();
    for branch in branches() {
        assert!(ids.insert(branch.id), "duplicate branch id");
    }
    for row in stock() {
        assert!(ids.insert(row.id), "duplicate stock id");
    }
    for price in prices() {
        assert!(ids.insert(price.id), "duplicate price id");
    }
    for movement in movements() {
        assert!(ids.insert(movement.id), "duplicate movement id");
    }
    assert!(ids.insert(PROMO_ACTIVE_ID));
    assert!(ids.insert(PROMO_EXPIRED_ID));
    assert!(ids.insert(SUPPLIER_ID));
    assert!(ids.insert(REORDER_LOW_ID));
    assert_eq!(branches()[0].id, branches()[0].id);
}

#[test]
fn sample_fixture_covers_prices_active_expired_promotion_supplier_and_movements() {
    let prices = prices();
    assert!(prices.len() >= 3);
    assert!(prices.iter().any(|price| price.tier == "Wholesale" && price.min_qty >= 10));
    assert_eq!(movements().len(), 2);
    assert!(movements().iter().any(|m| m.kind == "Inbound" && m.delta > 0 && m.reference.starts_with("PO-")));
    assert!(movements().iter().any(|m| m.kind == "Outbound" && m.delta < 0));

    let source = include_str!("fixtures.rs");
    assert!(source.contains("'Summer Sale'"));
    assert!(source.contains("'Winter Clearance'"));
    assert!(source.contains("'active'"));
    assert!(source.contains("'expired'"));
    assert!(source.contains("'Sample Supplier'"));
    assert!(source.contains("CURRENT_DATE + 30"));
    assert!(source.contains("CURRENT_DATE - 30"));
}

#[test]
fn sample_fixture_has_no_secrets_or_real_personal_data() {
    let source = include_str!("fixtures.rs");
    let lowered = source.to_lowercase();
    for forbidden in ["password", "api_key", "token", "secret", "bearer"] {
        assert!(!lowered.contains(forbidden), "fixture source mentions {forbidden}");
    }
    assert!(source.contains("@sample.invalid"));
    assert!(!source.contains("@gmail.com"));
    assert!(!source.contains("@hotmail.com"));
}

#[test]
fn sample_fixture_is_idempotent_and_scoped_to_the_sample_branch() {
    let source = include_str!("fixtures.rs");
    assert!(source.contains("if !sample_branch_exists(conn)?"));
    assert!(source.contains("Every row has a stable primary key"));
    assert!(!source.contains("fixture_present(conn)?"));
    assert!(source.contains("FROM branches WHERE id = $1"));
    assert!(source.contains("SAMPLE_BRANCH_ID"));
    assert!(!source.contains("Uuid::nil()"));
    assert!(
        source.matches("ON CONFLICT DO NOTHING").count() >= 8,
        "every fixture insert must be idempotent"
    );
}

#[test]
fn pricing_rules_in_fixture_use_the_ui_contract() {
    for branch in branches() {
        let rules = branch.pricing_rules.as_array().expect("rules array");
        assert!(!rules.is_empty());
        for rule in rules {
            assert!(rule.get("name").and_then(|v| v.as_str()).is_some());
            assert!(rule.get("margin").and_then(|v| v.as_f64()).is_some());
            assert!(rule.get("min_margin").and_then(|v| v.as_f64()).is_some());
            assert!(rule.get("markup").and_then(|v| v.as_f64()).is_some());
        }
    }
}
