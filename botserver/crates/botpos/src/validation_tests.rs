//! Offline unit tests for POS sale-line authority, aggregation and validation (#4439).

use chrono::Utc;
use rust_decimal::Decimal;
use uuid::Uuid;

use super::{merge_loaded_lines, validate_line, Authority, LoadedLine, ValidatedAuthority};
use crate::product_map::{tax_rate_fraction, PosRow, ProductRow};

fn decimal(value: &str) -> Decimal {
    value.parse::<Decimal>().expect("test decimal literal")
}

fn product(id: Uuid, price: &str, stock: i32) -> ProductRow {
    ProductRow {
        id,
        org_id: Some(Uuid::from_u128(10)),
        bot_id: Some(Uuid::from_u128(11)),
        sku: Some("SKU-4439".to_string()),
        name: "Finite item".to_string(),
        category: Some("general".to_string()),
        product_type: "physical".to_string(),
        price: decimal(price),
        tax_rate: Decimal::ZERO,
        stock_quantity: stock,
        is_active: true,
        created_at: Utc::now(),
    }
}

fn pos_row(id: Uuid, sku: &str, price: &str, stock: i64) -> PosRow {
    PosRow {
        id,
        sku: sku.to_string(),
        name: "Register item".to_string(),
        price: decimal(price),
        stock,
        category: "general".to_string(),
        active: true,
        created_at: Utc::now(),
        product_id: None,
    }
}

fn managed_line(
    product: &ProductRow,
    pos_id: Uuid,
    quantity: i64,
    price: &str,
) -> LoadedLine {
    LoadedLine {
        product_id: pos_id,
        quantity,
        unit_price: decimal(price),
        authority: Authority::Managed {
            product: product.clone(),
            pos_row_id: Some(pos_id),
            pos_active: true,
        },
    }
}

fn error_code(error: crate::checkout_error::CheckoutError) -> String {
    let debug = format!("{error:?}");
    debug
        .split("code: \"")
        .nth(1)
        .and_then(|tail| tail.split('"').next())
        .unwrap_or("")
        .to_string()
}

#[test]
fn stale_price_is_rejected_without_changing_quantity() {
    let product = product(Uuid::from_u128(1), "12.50", 5);
    let line = managed_line(&product, Uuid::from_u128(2), 2, "12.00");
    let error = match validate_line(line) {
        Err(error) => error,
        Ok(_) => panic!("stale price must be rejected"),
    };
    assert_eq!(error_code(error), "pos-stale-price");
}

#[test]
fn inactive_and_unavailable_lines_are_rejected() {
    let mut inactive = product(Uuid::from_u128(1), "12.50", 5);
    inactive.is_active = false;
    let error = match validate_line(managed_line(&inactive, Uuid::from_u128(2), 1, "12.50")) {
        Err(error) => error,
        Ok(_) => panic!("inactive product must be rejected"),
    };
    assert_eq!(error_code(error), "pos-item-inactive");

    let mut pos_inactive = managed_line(
        &product(Uuid::from_u128(1), "12.50", 5),
        Uuid::from_u128(2),
        1,
        "12.50",
    );
    if let Authority::Managed { pos_active, .. } = &mut pos_inactive.authority {
        *pos_active = false;
    }
    let error = match validate_line(pos_inactive) {
        Err(error) => error,
        Ok(_) => panic!("inactive register row must be rejected"),
    };
    assert_eq!(error_code(error), "pos-item-inactive");
}

#[test]
fn finite_stock_is_checked_after_alias_lines_are_merged() {
    let product = product(Uuid::from_u128(1), "12.50", 5);
    let lines = vec![
        managed_line(&product, Uuid::from_u128(2), 3, "12.50"),
        managed_line(&product, Uuid::from_u128(3), 3, "12.50"),
    ];
    let merged = merge_loaded_lines(lines).expect("merge succeeds");
    assert_eq!(merged.len(), 1, "two register aliases map to one stock item");
    assert_eq!(merged[0].quantity, 6);
    let error = match validate_line(merged.into_iter().next().expect("one merged line")) {
        Err(error) => error,
        Ok(_) => panic!("combined quantity exceeds stock"),
    };
    assert_eq!(error_code(error), "pos-insufficient-stock");

    let ok_lines = vec![
        managed_line(&product, Uuid::from_u128(2), 2, "12.50"),
        managed_line(&product, Uuid::from_u128(3), 1, "12.50"),
    ];
    let merged = merge_loaded_lines(ok_lines).expect("merge succeeds");
    let (validated, tax) = validate_line(merged.into_iter().next().expect("one merged line"))
        .expect("combined quantity fits stock");
    assert_eq!(validated.quantity, 3);
    assert_eq!(tax, Some(Decimal::ZERO));
    match validated.authority {
        ValidatedAuthority::Managed {
            new_stock, qty_i32, ..
        } => {
            assert_eq!(new_stock, 2);
            assert_eq!(qty_i32, 3);
        }
        ValidatedAuthority::Standalone { .. } => panic!("expected managed authority"),
    }
}

#[test]
fn out_of_stock_and_unlimited_are_distinguished() {
    let empty = product(Uuid::from_u128(1), "12.50", 0);
    let error = match validate_line(managed_line(&empty, Uuid::from_u128(2), 1, "12.50")) {
        Err(error) => error,
        Ok(_) => panic!("zero stock is out of stock"),
    };
    assert_eq!(error_code(error), "pos-out-of-stock");

    let unlimited = product(Uuid::from_u128(1), "5.00", -1);
    let (validated, _) = validate_line(managed_line(
        &unlimited,
        Uuid::from_u128(2),
        3,
        "5.00",
    ))
    .expect("unlimited stock stays sellable");
    match validated.authority {
        ValidatedAuthority::Managed {
            unlimited: flag,
            new_stock,
            qty_i32,
            ..
        } => {
            assert!(flag);
            assert_eq!(new_stock, -1);
            assert_eq!(qty_i32, 3);
        }
        ValidatedAuthority::Standalone { .. } => panic!("expected managed authority"),
    }
}

#[test]
fn standalone_register_lines_keep_their_branch_local_stock() {
    let pos = pos_row(Uuid::from_u128(20), "LOCAL-1", "4.00", 2);
    let line = LoadedLine {
        product_id: pos.id,
        quantity: 2,
        unit_price: decimal("4.00"),
        authority: Authority::Standalone { pos },
    };
    let (validated, tax) = validate_line(line).expect("standalone line within stock");
    assert!(tax.is_none());
    match validated.authority {
        ValidatedAuthority::Standalone { new_stock, .. } => assert_eq!(new_stock, 0),
        ValidatedAuthority::Managed { .. } => panic!("expected standalone authority"),
    }
}

#[test]
fn conflicting_alias_prices_are_not_merged_and_still_fail_validation() {
    let product = product(Uuid::from_u128(1), "12.50", 5);
    let lines = vec![
        managed_line(&product, Uuid::from_u128(2), 1, "12.50"),
        managed_line(&product, Uuid::from_u128(3), 1, "11.50"),
    ];
    let merged = merge_loaded_lines(lines).expect("merge keeps distinct prices separate");
    assert_eq!(merged.len(), 2);
    let stale = match validate_line(merged.into_iter().nth(1).expect("second line")) {
        Err(error) => error,
        Ok(_) => panic!("stale alias price must fail"),
    };
    assert_eq!(error_code(stale), "pos-stale-price");
}

#[test]
fn merged_quantity_overflow_is_a_bad_request() {
    let product = product(Uuid::from_u128(1), "12.50", 5);
    let lines = vec![
        managed_line(&product, Uuid::from_u128(2), i64::MAX, "12.50"),
        managed_line(&product, Uuid::from_u128(3), 1, "12.50"),
    ];
    let error = match merge_loaded_lines(lines) {
        Err(error) => error,
        Ok(_) => panic!("quantity overflow must be rejected"),
    };
    assert_eq!(error_code(error), "pos-invalid-quantity");
}

#[test]
fn tax_rate_fraction_handles_percent_and_fraction_storage() {
    assert_eq!(tax_rate_fraction(Decimal::ZERO), Decimal::ZERO);
    assert_eq!(tax_rate_fraction(decimal("0.075")), decimal("0.075"));
    assert_eq!(tax_rate_fraction(decimal("7.5")), decimal("0.075"));
}

#[test]
fn inactive_register_alias_cannot_merge_into_an_active_line() {
    let item = product(Uuid::from_u128(1), "12.50", 5);
    let active = managed_line(&item, Uuid::from_u128(2), 1, "12.50");
    let mut inactive = managed_line(&item, Uuid::from_u128(3), 1, "12.50");
    if let Authority::Managed { pos_active, .. } = &mut inactive.authority {
        *pos_active = false;
    }
    match merge_loaded_lines(vec![active, inactive]) {
        Err(error) => assert_eq!(error_code(error), "pos-item-inactive"),
        Ok(_) => panic!("inactive alias was silently accepted"),
    }
}
