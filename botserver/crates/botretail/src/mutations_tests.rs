//! Read-handler unit tests: scope checks and confirmed-sale filtering.

use super::*;

#[test]
fn unsigned_requests_never_inherit_global_stock_or_a_requested_store() {
    for branch_id in [None, Some("all".to_string()), Some(Uuid::new_v4().to_string())] {
        let query = RetailReadQuery { branch_id, period: None };
        assert!(matches!(
            read_branch(None, &query),
            Err((StatusCode::UNAUTHORIZED, _))
        ));
    }
}

#[test]
fn malformed_branch_ids_are_rejected_before_store_lookup() {
    let query = RetailReadQuery {
        branch_id: Some("not-a-uuid".to_string()),
        period: None,
    };
    assert!(matches!(
        read_branch(Some(Uuid::new_v4()), &query),
        Err((StatusCode::BAD_REQUEST, _))
    ));
}

#[test]
fn confirmed_sale_statuses_exclude_returns_unconfirmed_and_cancellations() {
    for status in ["completed", "Confirmed", " paid ", "APPROVED"] {
        assert!(is_confirmed_order_status(status), "{status} is confirmed");
    }
    for status in [
        "returned", "refunded", "cancelled", "canceled", "void", "voided", "created", "",
    ] {
        assert!(!is_confirmed_order_status(status), "{status} is not a sale");
    }
}

#[test]
fn retail_min_map_reads_finite_minimums_only() {
    let items = vec![
        serde_json::json!({"sku": "A", "min": 5}),
        serde_json::json!({"sku": "", "min": 3}),
        serde_json::json!({"sku": "B", "min": null}),
        serde_json::json!({"sku": "C"}),
    ];
    let mins = retail_min_by_sku(&items);
    assert_eq!(mins.len(), 1);
    assert_eq!(mins.get("A"), Some(&5));
}
