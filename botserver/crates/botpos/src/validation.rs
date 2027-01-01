//! Authoritative sale-line validation for POS checkout (#4439).

use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use crate::checkout_error::{AggregatedLine, CheckoutError, TxError};
use crate::product_map::{
    link_pos_product, lock_pos_product, lock_product_by_id, lock_products_by_sku, tax_rate_fraction,
    PosRow, ProductRow,
};

const SAMPLE_SKU_PREFIX: &str = "gb-sample-";

pub(crate) fn is_sample_sku(sku: Option<&str>) -> bool {
    sku.is_some_and(|value| {
        value
            .trim()
            .to_ascii_lowercase()
            .starts_with(SAMPLE_SKU_PREFIX)
    })
}

pub(crate) enum Authority {
    Managed {
        product: ProductRow,
        pos_row_id: Option<Uuid>,
        pos_active: bool,
    },
    Standalone {
        pos: PosRow,
    },
}

pub(crate) struct LoadedLine {
    pub(crate) product_id: Uuid,
    pub(crate) quantity: i64,
    pub(crate) unit_price: Decimal,
    authority: Authority,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthorityKey {
    Managed(Uuid),
    Standalone(Uuid),
}

impl LoadedLine {
    fn authority_key(&self) -> AuthorityKey {
        match &self.authority {
            Authority::Managed { product, .. } => AuthorityKey::Managed(product.id),
            Authority::Standalone { pos } => AuthorityKey::Standalone(pos.id),
        }
    }
}

/// Several register rows may point at the same sellable Products item. Merge
/// them before validation so stock is checked and decremented once for the
/// combined quantity instead of once per alias row.
pub(crate) fn merge_loaded_lines(
    lines: Vec<LoadedLine>,
) -> Result<Vec<LoadedLine>, CheckoutError> {
    let mut merged: Vec<LoadedLine> = Vec::with_capacity(lines.len());
    for line in lines {
        // A disabled register alias must not disappear into an active alias
        // for the same product. Validate it before losing its register ID.
        if let Authority::Managed { pos_active: false, product, .. } = &line.authority {
            return Err(CheckoutError::conflict(
                "pos-item-inactive",
                format!("{} is not active.", product.name),
            )
            .detail("product_id", json!(line.product_id.to_string()))
            .detail("item_name", json!(product.name)));
        }
        let key = line.authority_key();
        let existing = merged.iter_mut().find(|candidate| {
            candidate.authority_key() == key && candidate.unit_price == line.unit_price
        });
        match existing {
            Some(candidate) => {
                candidate.quantity = candidate.quantity.checked_add(line.quantity).ok_or_else(|| {
                    CheckoutError::bad_request(
                        "pos-invalid-quantity",
                        "Item quantity is too large.",
                    )
                })?;
            }
            None => merged.push(line),
        }
    }
    Ok(merged)
}

pub(crate) fn resolve_line(
    tx: &mut PgConnection,
    branch: Uuid,
    has_products: bool,
    item: &AggregatedLine,
) -> Result<LoadedLine, TxError> {
    let pos = lock_pos_product(tx, branch, item.product_id)?;
    if let Some(pos) = pos {
        if is_sample_sku(Some(&pos.sku)) {
            return Err(TxError::Api(
                CheckoutError::conflict(
                    "pos-sample-item",
                    format!("{} is sample data and cannot be sold.", pos.name),
                )
                .detail("product_id", json!(pos.id.to_string()))
                .detail("item_name", json!(pos.name)),
            ));
        }
        let mut mapped: Option<ProductRow> = None;
        if let Some(product_id) = pos.product_id {
            if !has_products {
                return Err(TxError::Api(
                    CheckoutError::conflict(
                        "pos-item-unavailable",
                        format!("{} is unavailable: its catalog mapping cannot be read.", pos.name),
                    )
                    .detail("product_id", json!(pos.id.to_string()))
                    .detail("item_name", json!(pos.name)),
                ));
            }
            match lock_product_by_id(tx, branch, product_id)? {
                Some(product) => mapped = Some(product),
                None => {
                    return Err(TxError::Api(
                        CheckoutError::conflict(
                            "pos-item-unavailable",
                            format!("{} is unavailable: its catalog mapping is missing.", pos.name),
                        )
                        .detail("product_id", json!(pos.id.to_string()))
                        .detail("item_name", json!(pos.name)),
                    ));
                }
            }
        } else if has_products && !pos.sku.trim().is_empty() {
            let mut matches = lock_products_by_sku(tx, branch, &pos.sku)?;
            if matches.len() > 1 {
                return Err(TxError::Api(
                    CheckoutError::conflict(
                        "pos-item-ambiguous",
                        format!("{} has more than one catalog item with SKU {}.", pos.name, pos.sku),
                    )
                    .detail("product_id", json!(pos.id.to_string()))
                    .detail("item_name", json!(pos.name)),
                ));
            }
            if let Some(product) = matches.pop() {
                link_pos_product(tx, branch, pos.id, product.id)?;
                mapped = Some(product);
            }
        }
        if let Some(product) = mapped {
            let pos_id = pos.id;
            let pos_active = pos.active;
            return Ok(LoadedLine {
                product_id: item.product_id,
                quantity: item.quantity,
                unit_price: item.unit_price,
                authority: Authority::Managed {
                    product,
                    pos_row_id: Some(pos_id),
                    pos_active,
                },
            });
        }
        return Ok(LoadedLine {
            product_id: item.product_id,
            quantity: item.quantity,
            unit_price: item.unit_price,
            authority: Authority::Standalone { pos },
        });
    }
    if has_products {
        if let Some(product) = lock_product_by_id(tx, branch, item.product_id)? {
            return Ok(LoadedLine {
                product_id: item.product_id,
                quantity: item.quantity,
                unit_price: item.unit_price,
                authority: Authority::Managed {
                    product,
                    pos_row_id: None,
                    pos_active: true,
                },
            });
        }
    }
    Err(TxError::Api(
        CheckoutError::conflict("pos-item-unavailable", "An item in the cart is unavailable.")
            .detail("product_id", json!(item.product_id.to_string())),
    ))
}

pub(crate) struct ValidatedLine {
    pub(crate) quantity: i64,
    pub(crate) unit_price: Decimal,
    pub(crate) name: String,
    pub(crate) authority: ValidatedAuthority,
}

pub(crate) enum ValidatedAuthority {
    Managed {
        product_id: Uuid,
        org_id: Option<Uuid>,
        bot_id: Option<Uuid>,
        unlimited: bool,
        new_stock: i32,
        qty_i32: i32,
        pos_row_id: Option<Uuid>,
    },
    Standalone {
        pos_id: Uuid,
        unlimited: bool,
        new_stock: i64,
    },
}

pub(crate) fn validate_line(line: LoadedLine) -> Result<(ValidatedLine, Option<Decimal>), CheckoutError> {
    match line.authority {
        Authority::Managed {
            product,
            pos_row_id,
            pos_active,
        } => {
            let name = product.name.clone();
            if is_sample_sku(product.sku.as_deref()) {
                return Err(
                    CheckoutError::conflict(
                        "pos-sample-item",
                        format!("{name} is sample data and cannot be sold."),
                    )
                        .detail("product_id", json!(line.product_id.to_string()))
                        .detail("item_name", json!(name)),
                );
            }
            if !pos_active || !product.is_active {
                return Err(
                    CheckoutError::conflict("pos-item-inactive", format!("{name} is not active."))
                        .detail("product_id", json!(line.product_id.to_string()))
                        .detail("item_name", json!(name)),
                );
            }
            if line.unit_price != product.price {
                return Err(CheckoutError::conflict(
                    "pos-stale-price",
                    format!(
                        "The price of {name} changed to {}.",
                        product.price
                    ),
                )
                .detail("product_id", json!(line.product_id.to_string()))
                .detail("item_name", json!(name))
                .detail("current_price", json!(product.price.to_string()))
                .detail("submitted_price", json!(line.unit_price.to_string())));
            }
            let qty_i32 = i32::try_from(line.quantity).map_err(|_| {
                CheckoutError::bad_request("pos-invalid-quantity", "Item quantity is too large.")
            })?;
            let unlimited = product.stock_quantity < 0;
            if !unlimited && line.quantity > i64::from(product.stock_quantity) {
                let code = if product.stock_quantity <= 0 {
                    "pos-out-of-stock"
                } else {
                    "pos-insufficient-stock"
                };
                let message = if product.stock_quantity <= 0 {
                    format!("{name} is out of stock.")
                } else {
                    format!(
                        "Only {} units of {name} are available.",
                        product.stock_quantity
                    )
                };
                return Err(CheckoutError::conflict(code, message)
                    .detail("product_id", json!(line.product_id.to_string()))
                    .detail("item_name", json!(name))
                    .detail("available", json!(product.stock_quantity))
                    .detail("requested", json!(line.quantity)));
            }
            let new_stock = if unlimited {
                product.stock_quantity
            } else {
                product.stock_quantity - qty_i32
            };
            let expected_tax = line.unit_price
                * Decimal::from(line.quantity)
                * tax_rate_fraction(product.tax_rate);
            Ok((
                ValidatedLine {
                    quantity: line.quantity,
                    unit_price: product.price,
                    name,
                    authority: ValidatedAuthority::Managed {
                        product_id: product.id,
                        org_id: product.org_id,
                        bot_id: product.bot_id,
                        unlimited,
                        new_stock,
                        qty_i32,
                        pos_row_id,
                    },
                },
                Some(expected_tax),
            ))
        }
        Authority::Standalone { pos } => {
            let name = pos.name.clone();
            if !pos.active {
                return Err(
                    CheckoutError::conflict("pos-item-inactive", format!("{name} is not active."))
                        .detail("product_id", json!(line.product_id.to_string()))
                        .detail("item_name", json!(name)),
                );
            }
            if line.unit_price != pos.price {
                return Err(CheckoutError::conflict(
                    "pos-stale-price",
                    format!("The price of {name} changed to {}.", pos.price),
                )
                .detail("product_id", json!(line.product_id.to_string()))
                .detail("item_name", json!(name))
                .detail("current_price", json!(pos.price.to_string()))
                .detail("submitted_price", json!(line.unit_price.to_string())));
            }
            let unlimited = pos.stock < 0;
            if !unlimited && line.quantity > pos.stock {
                let code = if pos.stock <= 0 {
                    "pos-out-of-stock"
                } else {
                    "pos-insufficient-stock"
                };
                let message = if pos.stock <= 0 {
                    format!("{name} is out of stock.")
                } else {
                    format!("Only {} units of {name} are available.", pos.stock)
                };
                return Err(CheckoutError::conflict(code, message)
                    .detail("product_id", json!(line.product_id.to_string()))
                    .detail("item_name", json!(name))
                    .detail("available", json!(pos.stock))
                    .detail("requested", json!(line.quantity)));
            }
            let new_stock = if unlimited {
                pos.stock
            } else {
                pos.stock - line.quantity
            };
            Ok((
                ValidatedLine {
                    quantity: line.quantity,
                    unit_price: pos.price,
                    name,
                    authority: ValidatedAuthority::Standalone {
                        pos_id: pos.id,
                        unlimited,
                        new_stock,
                    },
                },
                None,
            ))
        }
    }
}

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

pub(crate) fn branch_org(tx: &mut PgConnection, branch: Uuid) -> Uuid {
    diesel::sql_query("SELECT org_id AS id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(branch)
        .get_result::<IdRow>(tx)
        .map(|row| row.id)
        .unwrap_or_else(|_| Uuid::nil())
}

pub(crate) fn branch_bot(tx: &mut PgConnection, branch: Uuid) -> Uuid {
    diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch)
    .get_result::<IdRow>(tx)
    .map(|row| row.id)
    .unwrap_or_else(|_| Uuid::nil())
}

pub(crate) fn parse_optional_total(raw: Option<f64>) -> Result<Option<Decimal>, CheckoutError> {
    match raw {
        None => Ok(None),
        Some(value) if !value.is_finite() || value < 0.0 => Err(CheckoutError::bad_request(
            "pos-invalid-total",
            "The submitted total is invalid.",
        )),
        Some(value) => value
            .to_string()
            .parse::<Decimal>()
            .map(Some)
            .map_err(|_| CheckoutError::bad_request("pos-invalid-total", "The submitted total is invalid.")),
    }
}

#[cfg(test)]
#[path = "validation_tests.rs"]
mod validation_tests;
