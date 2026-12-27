//! Offline regression tests for the retail mutation validation.

use super::*;

#[test]
fn branch_validation_normalizes_status_and_parses_stock_value() {
    let values = validate_branch(" BR-01 ", " Downtown ", " 100 Sample St ", " Ana ", "ACTIVE", Some("R$ 1.250,50"))
        .expect("valid branch");
    assert_eq!(values.code, "BR-01");
    assert_eq!(values.name, "Downtown");
    assert_eq!(values.status, "active");
    assert_eq!(values.stock_value, Some(Decimal::new(125050, 2)));

    let defaulted = validate_branch("", "Mall", "", "", "", None).expect("defaults");
    assert_eq!(defaulted.status, "active");
    assert_eq!(defaulted.stock_value, None);

    assert!(validate_branch("", "  ", "", "", "", None).is_err());
    assert!(validate_branch("", "Mall", "", "", "paused", None).is_err());
    assert!(validate_branch("", "Mall", "", "", "", Some("-1")).is_err());
    assert!(validate_branch("", "Mall", "", "", "", Some("not money")).is_err());
}

#[test]
fn pricing_rules_are_validated_and_normalized() {
    let valid = serde_json::json!([
        {"name": " Margin ", "margin": 25, "min_margin": 10, "markup": 1.3, "extra": "drop"}
    ]);
    let normalized = validate_pricing_rules(&valid).expect("valid rules");
    assert_eq!(normalized[0]["name"], "Margin");
    assert_eq!(normalized[0]["margin"], 25.0);
    assert_eq!(normalized[0]["markup"], 1.3);
    assert!(normalized[0].get("extra").is_none());

    assert_eq!(validate_pricing_rules(&serde_json::json!([])).expect("empty"), serde_json::json!([]));
    for bad in [
        serde_json::json!({"name": "x"}),
        serde_json::json!([1]),
        serde_json::json!([{"name": "", "margin": 10, "min_margin": 5, "markup": 1.2}]),
        serde_json::json!([{"name": "x", "margin": 101, "min_margin": 5, "markup": 1.2}]),
        serde_json::json!([{"name": "x", "margin": 10, "min_margin": 20, "markup": 1.2}]),
        serde_json::json!([{"name": "x", "margin": 10, "min_margin": 5, "markup": 0}]),
        serde_json::json!([{"name": "x", "margin": 10, "min_margin": 5, "markup": "bad"}]),
    ] {
        assert!(validate_pricing_rules(&bad).is_err(), "should reject {bad}");
    }
    let many = serde_json::Value::Array(
        (0..(MAX_RULES + 1))
            .map(|_| serde_json::json!({"name": "r", "margin": 10, "min_margin": 5, "markup": 1.2}))
            .collect(),
    );
    assert!(validate_pricing_rules(&many).is_err());
}

fn date(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, month, day)
}

fn promo(kind: &str, discount: &str) -> PromotionValues {
    PromotionValues {
        name: "Promo".to_string(),
        kind: kind.to_string(),
        discount: discount.to_string(),
        status: String::new(),
        valid_from: date(2026, 1, 1),
        valid_to: date(2026, 1, 31),
    }
}

#[test]
fn promotion_validation_checks_type_discount_and_window() {
    let percent = validate_promotion(promo("percentage", "10%")).expect("percent");
    assert_eq!(percent.kind, "percent");
    assert_eq!(percent.status, "active");
    let fixed = validate_promotion(promo("fixed-amount", "R$ 20,00")).expect("fixed");
    assert_eq!(fixed.kind, "fixed");
    let bogo = validate_promotion(promo("bogo", "3x2")).expect("bogo");
    assert_eq!(bogo.kind, "bogo");

    assert!(validate_promotion(promo("percent", "101")).is_err());
    assert!(validate_promotion(promo("percent", "-1")).is_err());
    assert!(validate_promotion(promo("fixed", "-5")).is_err());
    assert!(validate_promotion(promo("bogo", "free")).is_err());
    assert!(validate_promotion(promo("unknown", "10")).is_err());
    let mut bad_window = promo("percent", "10");
    bad_window.valid_from = date(2026, 2, 1);
    bad_window.valid_to = date(2026, 1, 1);
    assert!(validate_promotion(bad_window).is_err());
    let mut bad_status = promo("percent", "10");
    bad_status.status = "deleted".to_string();
    assert!(validate_promotion(bad_status).is_err());
}

#[test]
fn supplier_validation_checks_email_range_and_lead_time() {
    let valid = validate_supplier(SupplierValues {
        cnpj: " 00000000000191 ".to_string(),
        name: " Sample Supplier ".to_string(),
        contact: " Contact ".to_string(),
        email: " supplier@sample.invalid ".to_string(),
        lead_time_days: 5,
        rating: 4.5,
    })
    .expect("valid supplier");
    assert_eq!(valid.name, "Sample Supplier");
    assert_eq!(valid.email, "supplier@sample.invalid");

    for email in ["not-an-email", "a@b", "a b@c.d", "@sample.invalid", "a@.invalid"] {
        let bad = SupplierValues {
            cnpj: String::new(),
            name: "Supplier".to_string(),
            contact: String::new(),
            email: email.to_string(),
            lead_time_days: 1,
            rating: 3.0,
        };
        assert!(validate_supplier(bad).is_err(), "email {email}");
    }
    let bad_rating = SupplierValues {
        cnpj: String::new(),
        name: "Supplier".to_string(),
        contact: String::new(),
        email: String::new(),
        lead_time_days: 1,
        rating: 5.1,
    };
    assert!(validate_supplier(bad_rating).is_err());
    let bad_lead = SupplierValues {
        cnpj: String::new(),
        name: "Supplier".to_string(),
        contact: String::new(),
        email: String::new(),
        lead_time_days: -1,
        rating: 1.0,
    };
    assert!(validate_supplier(bad_lead).is_err());
}

#[test]
fn movement_validation_enforces_kind_and_signed_delta() {
    assert_eq!(validate_movement("inbound", 5, " PO ", " REF ").expect("in").delta, 5);
    assert_eq!(validate_movement("OUTBOUND", -3, "", "").expect("out").kind, "Outbound");
    assert_eq!(validate_movement("adjustment", -2, "", "").expect("adj").kind, "Adjustment");
    assert_eq!(validate_movement("transfer", 4, "", "").expect("transfer").delta, 4);
    assert!(validate_movement("inbound", -5, "", "").is_err());
    assert!(validate_movement("outbound", 5, "", "").is_err());
    assert!(validate_movement("return", -1, "", "").is_err());
    assert!(validate_movement("adjustment", 0, "", "").is_err());
    assert!(validate_movement("scrap", 1, "", "").is_err());
    assert_eq!(apply_delta(10, -4).expect("delta"), 6);
    assert_eq!(apply_delta(10, 0).expect("zero"), 10);
    assert!(apply_delta(3, -4).is_err());
    assert!(apply_delta(i64::MAX, 1).is_err());
}

#[test]
fn reorder_and_price_validation_cover_ranges_and_tiers() {
    assert_eq!(validate_quantity(24, "quantity").expect("qty"), 24);
    assert!(validate_quantity(0, "quantity").is_err());
    assert!(validate_quantity(-2, "quantity").is_err());
    assert!(validate_quantity(1_000_001, "quantity").is_err());
    assert_eq!(validate_reorder_status("", "planned").expect("default"), "planned");
    assert_eq!(validate_reorder_status("ORDERED", "planned").expect("status"), "ordered");
    assert!(validate_reorder_status("shipped", "planned").is_err());
    assert_eq!(validate_tier("wholesale").expect("tier"), "Wholesale");
    assert_eq!(validate_tier("VIP").expect("tier"), "Vip");
    assert!(validate_tier("gold").is_err());
}
