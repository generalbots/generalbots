use super::*;

pub(super) async fn handle_products_pricelists(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Query(query): Query<ProductQuery>,
) -> impl IntoResponse {
    let pool = state.pool.clone();
    let locale = locale_from_headers(&headers);
    let branch_id =
        crate::scope::branch_from_jwt_pool(&headers, &state.pool).unwrap_or_else(|| {
            let has_token = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .map(|v| v.starts_with("Bearer ") && v.len() > 7)
                .unwrap_or(false);
            if has_token {
                Uuid::nil()
            } else {
                get_bot_context(&state.pool, &state.get_default_bot)
            }
        });

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        let mut db_query = price_lists::table
            .filter(price_lists::branch_id.eq(branch_id))
            .into_boxed();

        if let Some(ref status) = query.status {
            if let Some(is_active) = parse_active_status(status) {
                db_query = db_query.filter(price_lists::is_active.eq(is_active));
            }
        }

        // Filter by currency before ordering/pagination so the page and its
        // currency selector count the same rows.
        if let Some(ref currency) = query.currency {
            let normalized = currency.trim().to_ascii_uppercase();
            if !normalized.is_empty() && normalized != "ALL" {
                db_query = db_query.filter(price_lists::currency.eq(normalized));
            }
        }

        db_query = db_query.order(price_lists::created_at.desc());

        let limit = query.limit.unwrap_or(50);
        db_query = db_query.limit(limit);

        let rows = db_query
            .select((
                price_lists::id,
                price_lists::name,
                price_lists::description,
                price_lists::currency,
                price_lists::is_default,
                price_lists::valid_from,
                price_lists::valid_until,
                price_lists::discount_percent,
                price_lists::customer_group,
                price_lists::is_active,
            ))
            .load::<(
                Uuid,
                String,
                Option<String>,
                String,
                bool,
                Option<NaiveDate>,
                Option<NaiveDate>,
                BigDecimal,
                Option<String>,
                bool,
            )>(&mut conn)
            .ok()?;

        let ids: Vec<Uuid> = rows.iter().map(|row| row.0).collect();
        let mut item_counts: std::collections::HashMap<Uuid, i64> =
            std::collections::HashMap::new();
        if !ids.is_empty() {
            let item_ids = price_list_items::table
                .filter(price_list_items::price_list_id.eq_any(&ids))
                .select(price_list_items::price_list_id)
                .load::<Uuid>(&mut conn)
                .unwrap_or_else(|err| {
                    log::warn!("failed to load price list item counts: {err}");
                    Vec::new()
                });
            for list_id in item_ids {
                *item_counts.entry(list_id).or_insert(0) += 1;
            }
        }
        Some((rows, item_counts))
    })
    .await
    .ok()
    .flatten();

    match result {
        Some((items, item_counts)) if !items.is_empty() => {
            let empty = "-".to_string();
            let default_label = botlib::i18n::get(&locale, "products-col-default");
            let edit_label = botlib::i18n::get(&locale, "action-edit");
            let delete_label = botlib::i18n::get(&locale, "action-delete");
            let active_label = botlib::i18n::get(&locale, "products-status-active");
            let inactive_label = botlib::i18n::get(&locale, "products-status-inactive");
            let mut html = String::new();
            for (
                id,
                name,
                desc,
                currency,
                is_default,
                valid_from,
                valid_until,
                discount,
                customer_group,
                is_active,
            ) in items
            {
                let discount_pct = bd_to_f64(&discount);
                let discount_str = if discount_pct > 0.0 {
                    format!("{:.1}%", discount_pct)
                } else {
                    empty.clone()
                };
                let desc_parts = [
                    desc.unwrap_or_default(),
                    customer_group.unwrap_or_default(),
                ]
                .into_iter()
                .filter(|value| !value.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
                let desc_str = if desc_parts.is_empty() {
                    empty.clone()
                } else {
                    desc_parts
                };
                let valid_from_str = valid_from
                    .map(|date| date.format("%Y-%m-%d").to_string())
                    .unwrap_or_else(|| empty.clone());
                let valid_until_str = valid_until
                    .map(|date| date.format("%Y-%m-%d").to_string())
                    .unwrap_or_else(|| empty.clone());
                let items_count = item_counts.get(&id).copied().unwrap_or(0);
                let default_badge = if is_default {
                    format!(
                        "<span class=\"badge badge-primary\">{}</span>",
                        html_escape(&default_label)
                    )
                } else {
                    empty.clone()
                };
                let (status_class, status_text) = if is_active {
                    ("status-active", active_label.as_str())
                } else {
                    ("status-inactive", inactive_label.as_str())
                };

                html.push_str(&format!(
                    "<tr class=\"pricelist-row\" data-id=\"{id}\">\
                    <td class=\"pricelist-name\">{}</td>\
                    <td class=\"pricelist-description\">{}</td>\
                    <td class=\"pricelist-currency\">{}</td>\
                    <td class=\"pricelist-items\">{}</td>\
                    <td class=\"pricelist-discount\">{}</td>\
                    <td class=\"pricelist-valid-from\">{}</td>\
                    <td class=\"pricelist-valid-to\">{}</td>\
                    <td class=\"pricelist-default\">{}</td>\
                    <td class=\"pricelist-status\"><span class=\"{}\">{}</span></td>\
                    <td class=\"pricelist-actions\">\
                    <button class=\"btn-sm\" type=\"button\" hx-get=\"/api/ui/products/pricelists/{id}/edit\" hx-target=\"#products-modal-content\" hx-on::after-request=\"if(event.detail.successful) openProductsModal(this)\">{}</button>\
                    <button class=\"btn-sm btn-danger\" type=\"button\" data-delete-pricelist=\"{id}\">{}</button>\
                    </td>\
                    </tr>",
                    html_escape(&name),
                    html_escape(&desc_str),
                    html_escape(&currency),
                    items_count,
                    html_escape(&discount_str),
                    html_escape(&valid_from_str),
                    html_escape(&valid_until_str),
                    default_badge,
                    status_class,
                    html_escape(status_text),
                    html_escape(&edit_label),
                    html_escape(&delete_label),
                ));
            }
            Html(html)
        }
        _ => Html(format!(
            "<tr class=\"empty-row\">\
            <td colspan=\"10\" class=\"empty-state\">\
            <div class=\"empty-icon\">\u{1f4b0}</div>\
            <p>{}</p>\
            <p class=\"empty-hint\">{}</p>\
            </td>\
            </tr>",
            html_escape(&botlib::i18n::get(&locale, "products-state-empty-pricelists-title")),
            html_escape(&botlib::i18n::get(&locale, "products-state-empty-pricelists-desc"))
        )),
    }
}
pub(super) async fn handle_total_products(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let pool = state.pool.clone();
    let branch_id =
        crate::scope::branch_from_jwt_pool(&headers, &state.pool).unwrap_or_else(|| {
            let has_token = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .map(|v| v.starts_with("Bearer ") && v.len() > 7)
                .unwrap_or(false);
            if has_token {
                Uuid::nil()
            } else {
                get_bot_context(&state.pool, &state.get_default_bot)
            }
        });

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        products::table
            .filter(products::branch_id.eq(branch_id))
            .count()
            .get_result::<i64>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    Html(format!("{}", result.unwrap_or(0)))
}
pub(super) async fn handle_total_services(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let pool = state.pool.clone();
    let branch_id =
        crate::scope::branch_from_jwt_pool(&headers, &state.pool).unwrap_or_else(|| {
            let has_token = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .map(|v| v.starts_with("Bearer ") && v.len() > 7)
                .unwrap_or(false);
            if has_token {
                Uuid::nil()
            } else {
                get_bot_context(&state.pool, &state.get_default_bot)
            }
        });

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        services::table
            .filter(services::branch_id.eq(branch_id))
            .count()
            .get_result::<i64>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    Html(format!("{}", result.unwrap_or(0)))
}
pub(super) async fn handle_total_pricelists(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let pool = state.pool.clone();
    let branch_id =
        crate::scope::branch_from_jwt_pool(&headers, &state.pool).unwrap_or_else(|| {
            let has_token = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .map(|v| v.starts_with("Bearer ") && v.len() > 7)
                .unwrap_or(false);
            if has_token {
                Uuid::nil()
            } else {
                get_bot_context(&state.pool, &state.get_default_bot)
            }
        });

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        price_lists::table
            .filter(price_lists::branch_id.eq(branch_id))
            .count()
            .get_result::<i64>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    Html(format!("{}", result.unwrap_or(0)))
}
pub(super) async fn handle_active_products(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let pool = state.pool.clone();
    let branch_id =
        crate::scope::branch_from_jwt_pool(&headers, &state.pool).unwrap_or_else(|| {
            let has_token = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .map(|v| v.starts_with("Bearer ") && v.len() > 7)
                .unwrap_or(false);
            if has_token {
                Uuid::nil()
            } else {
                get_bot_context(&state.pool, &state.get_default_bot)
            }
        });

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        products::table
            .filter(products::branch_id.eq(branch_id))
            .filter(products::is_active.eq(true))
            .count()
            .get_result::<i64>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    Html(format!("{}", result.unwrap_or(0)))
}
