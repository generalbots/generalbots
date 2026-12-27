//! POS register catalog: standalone register rows plus their stable mapping to
//! sellable Products items (#4439).

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::branch_scope::resolve_branch;
use crate::db;
use crate::handlers::{parse_decimal, NewProduct, Product};
use crate::storage::ensure_schema_sync;
use crate::validation::is_sample_sku;

pub async fn list_products(headers: HeaderMap) -> Result<Json<Vec<Product>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let rows: Vec<crate::product_map::PosRow> =
        crate::product_map::load_pos_products(&mut conn, branch)
            .map_err(db::map_diesel_err)?;
    let has_products = crate::product_map::relation_exists(&mut conn, "products")
        .map_err(db::map_diesel_err)?;
    let products = if has_products {
        Some(
            crate::product_map::load_products_for_branch(&mut conn, branch)
                .map_err(db::map_diesel_err)?,
        )
    } else {
        None
    };
    let sample_product_ids: std::collections::HashSet<Uuid> = products
        .as_ref()
        .map(|list| {
            list.iter()
                .filter(|product| is_sample_sku(product.sku.as_deref()))
                .map(|product| product.id)
                .collect()
        })
        .unwrap_or_default();
    let (effective, unmatched_products) = crate::product_map::effective_products(rows, products);
    let mut out: Vec<Product> = effective
        .into_iter()
        .map(|(row, view)| {
            let sample = is_sample_sku(Some(&row.sku))
                || row.product_id.is_some_and(|id| sample_product_ids.contains(&id));
            Product {
                id: row.id,
                sku: row.sku,
                name: view.name,
                price: view.price.to_string(),
                stock: view.stock,
                category: row.category,
                active: view.active,
                created_at: row.created_at,
                product_id: view.product_id,
                availability: Some(view.availability.to_string()),
                available: view.available,
                sample,
            }
        })
        .collect();
    for product in unmatched_products {
        if product.product_type != "physical"
            && product.product_type != "product"
            && product.product_type != "service"
        {
            continue;
        }
        let stock = i64::from(product.stock_quantity);
        let active = product.is_active;
        let sample = is_sample_sku(product.sku.as_deref());
        let availability = if !active {
            "unavailable"
        } else if stock < 0 {
            "unlimited"
        } else if stock == 0 {
            "out_of_stock"
        } else {
            "available"
        };
        out.push(Product {
            id: product.id,
            sku: product.sku.unwrap_or_default(),
            name: product.name,
            price: product.price.to_string(),
            stock,
            category: product.category.unwrap_or_else(|| "general".to_string()),
            active,
            created_at: product.created_at,
            product_id: Some(product.id),
            availability: Some(availability.to_string()),
            available: if active { Some(stock) } else { None },
            sample,
        });
    }
    out.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(Json(out))
}

fn duplicate_sku(sku: &str) -> (StatusCode, String) {
    (
        StatusCode::CONFLICT,
        format!("SKU {sku} already exists in this branch"),
    )
}

fn map_insert_error(error: diesel::result::Error, sku: &str) -> (StatusCode, String) {
    match error {
        diesel::result::Error::DatabaseError(
            diesel::result::DatabaseErrorKind::UniqueViolation,
            _,
        ) => duplicate_sku(sku),
        other => db::map_diesel_err(other),
    }
}

pub async fn create_product(headers: HeaderMap, Json(req): Json<NewProduct>) -> Result<Json<Product>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let price = parse_decimal(&req.price)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    if crate::product_map::find_pos_product_by_sku(&mut conn, branch, &req.sku)
        .map_err(db::map_diesel_err)?
        .is_some()
    {
        return Err(duplicate_sku(&req.sku));
    }
    let has_products = crate::product_map::relation_exists(&mut conn, "products")
        .map_err(db::map_diesel_err)?;
    let mapped = if let Some(product_id) = req.product_id {
        if !has_products {
            return Err((
                StatusCode::CONFLICT,
                "Product mapping unavailable in this branch".to_string(),
            ));
        }
        match crate::product_map::find_product_by_id(&mut conn, branch, product_id)
            .map_err(db::map_diesel_err)?
        {
            Some(product) => Some(product),
            None => {
                return Err((
                    StatusCode::CONFLICT,
                    "Product mapping unavailable in this branch".to_string(),
                ));
            }
        }
    } else if has_products && !req.sku.trim().is_empty() {
        let matches = crate::product_map::find_products_by_sku(&mut conn, branch, &req.sku)
            .map_err(db::map_diesel_err)?;
        if matches.len() > 1 {
            return Err((
                StatusCode::CONFLICT,
                format!("Ambiguous product mapping for SKU {}", req.sku),
            ));
        }
        matches.into_iter().next()
    } else {
        None
    };
    let id = Uuid::new_v4();
    let now = Utc::now();
    let mapped_id = mapped.as_ref().map(|product| product.id);
    diesel::sql_query(
        "INSERT INTO pos_products (id, sku, name, price, stock, category, active, created_at, branch_id, product_id)
         VALUES ($1, $2, $3, $4, $5, $6, true, $7, $8, $9)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&req.sku)
    .bind::<diesel::sql_types::Text, _>(&req.name)
    .bind::<diesel::sql_types::Numeric, _>(price)
    .bind::<diesel::sql_types::BigInt, _>(req.stock)
    .bind::<diesel::sql_types::Text, _>(&req.category)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(mapped_id)
    .execute(&mut conn)
    .map_err(|error| map_insert_error(error, &req.sku))?;
    let sample = is_sample_sku(Some(&req.sku))
        || mapped.as_ref().is_some_and(|product| is_sample_sku(product.sku.as_deref()));
    let (name, price_out, stock_out, active_out, product_id_out) = match mapped {
        Some(product) => (
            product.name,
            product.price,
            i64::from(product.stock_quantity),
            product.is_active,
            Some(product.id),
        ),
        None => (req.name, price, req.stock, true, None),
    };
    let availability = if !active_out {
        "unavailable"
    } else if stock_out < 0 {
        "unlimited"
    } else if stock_out == 0 {
        "out_of_stock"
    } else {
        "available"
    };
    Ok(Json(Product {
        id,
        sku: req.sku,
        name,
        price: price_out.to_string(),
        stock: stock_out,
        category: req.category,
        active: active_out,
        created_at: now,
        product_id: product_id_out,
        availability: Some(availability.to_string()),
        available: if active_out { Some(stock_out) } else { None },
        sample,
    }))
}
