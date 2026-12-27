use super::*;

pub(super) async fn handle_products_items(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Query(query): Query<ProductQuery>,
) -> impl IntoResponse {
    let pool = state.pool.clone();
    let locale = locale_from_headers(&headers);
    let render_locale = locale.clone();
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

        let cat_map: std::collections::HashMap<String, String> = product_categories::table
            .filter(product_categories::branch_id.eq(branch_id))
            .select((product_categories::id, product_categories::name))
            .load::<(Uuid, String)>(&mut conn)
            .unwrap_or_else(|err| {
                log::warn!("failed to load product categories: {err}");
                Vec::new()
            })
            .into_iter()
            .map(|(id, name)| (id.to_string(), name))
            .collect();

        let mut db_query = products::table
            .filter(products::branch_id.eq(branch_id))
            .into_boxed();

        if let Some(ref category) = query.category {
            if !category.is_empty() && category != "all" {
                db_query = db_query.filter(products::category.eq(category));
            }
        }

        if let Some(ref status) = query.status {
            if let Some(is_active) = parse_active_status(status) {
                db_query = db_query.filter(products::is_active.eq(is_active));
            }
        }

        db_query = db_query.order(products::created_at.desc());

        let limit = query.limit.unwrap_or(50);
        db_query = db_query.limit(limit);

        let items = db_query
            .select((
                products::id,
                products::sku,
                products::name,
                products::description,
                products::category,
                products::price,
                products::currency,
                products::unit,
                products::stock_quantity,
                products::is_active,
            ))
            .load::<(Uuid, Option<String>, String, Option<String>, Option<String>, BigDecimal, String, String, i32, bool)>(&mut conn)
            .ok()?;

        if items.is_empty() {
            return Some(String::new());
        }

        let mut html = String::new();
        for (id, sku, name, desc, category, price, currency, unit, stock, is_active) in items {
            let sku_str = sku.as_deref().filter(|s| !s.is_empty()).unwrap_or("-").to_string();
            let desc_str = desc.unwrap_or_else(String::new);
            let cat_id = category.unwrap_or_else(String::new);
            let cat_str = cat_map.get(&cat_id).cloned().unwrap_or_else(|| {
                if cat_id.is_empty() {
                    botlib::i18n::get(&render_locale, "products-uncategorized")
                } else {
                    cat_id
                }
            });
            let price_str = format_currency(bd_to_f64(&price), &currency);
            let price_raw = price.to_string();
            let stock_str = if stock == -1 { "Unlimited".to_string() } else { stock.to_string() };
            let stock_text = if stock == -1 {
                botlib::i18n::get(&render_locale, "products-stock-unlimited")
            } else {
                stock_str.clone()
            };
            let status_class = if is_active { "status-active" } else { "status-inactive" };
            let status_text = if is_active {
                botlib::i18n::get(&render_locale, "products-status-active")
            } else {
                botlib::i18n::get(&render_locale, "products-status-inactive")
            };
            let compare_label = botlib::i18n::get(&render_locale, "products-compare-action");
            let view_label = botlib::i18n::get(&render_locale, "action-view");
            let edit_label = botlib::i18n::get(&render_locale, "action-edit");
            let stock_label = botlib::i18n::get(&render_locale, "products-stock-adjust");
            let stock_prefix = botlib::i18n::get(&render_locale, "products-stock");

            html.push_str(&format!(
                "<div class=\"product-card\" data-id=\"{id}\" data-name=\"{name_attr}\" data-sku=\"{sku_attr}\" data-price=\"{price_raw}\" data-currency=\"{currency_attr}\" data-unit=\"{unit_attr}\" data-category=\"{cat_attr}\">\
                <div class=\"product-header\">\
                <span class=\"product-name\">{}</span>\
                <span class=\"product-sku\">{}</span>\
                </div>\
                <div class=\"product-body\">\
                <p class=\"product-desc\">{}</p>\
                <div class=\"product-meta\">\
                <span class=\"product-category\">{}</span>\
                <span class=\"product-price\">{}</span>\
                <span class=\"product-stock\">{}: {}</span>\
                <span class=\"{}\">{}</span>\
                </div>\
                </div>\
                <div class=\"product-actions\">\
                <button class=\"btn-sm btn-compare\" type=\"button\" data-compare-product=\"{id}\" data-i18n=\"products-compare-action\">{compare_label}</button>\
                <button class=\"btn-sm\" type=\"button\" data-stock-product=\"{id}\" data-i18n=\"products-stock-adjust\" hx-get=\"/api/ui/products/items/{id}/stock-form\" hx-target=\"#products-modal-content\" hx-on::after-request=\"if(event.detail.successful) openProductsModal(this)\">{stock_label}</button>\
                <button class=\"btn-sm\" hx-get=\"/api/ui/products/items/{id}/detail\" hx-target=\"#products-modal-content\" hx-on::after-request=\"openProductsModal()\">{view_label}</button>\
                <button class=\"btn-sm btn-secondary\" hx-get=\"/api/ui/products/items/{id}/edit\" hx-target=\"#products-modal-content\" hx-on::after-request=\"openProductsModal()\">{edit_label}</button>\
                </div>\
                </div>",
                html_escape(&name),
                html_escape(&sku_str),
                html_escape(&desc_str),
                html_escape(&cat_str),
                price_str,
                html_escape(&stock_prefix),
                html_escape(&stock_text),
                status_class,
                html_escape(&status_text),
                name_attr = html_escape(&name),
                sku_attr = html_escape(&sku_str),
                currency_attr = html_escape(&currency),
                unit_attr = html_escape(&unit),
                cat_attr = html_escape(&cat_str)
            ));
        }
        Some(html)
    })
    .await
    .ok()
    .flatten();

    match result {
        Some(html) if !html.is_empty() => Html(html),
        _ => Html(format!(
            "<div class=\"products-empty\">\
            <div class=\"empty-icon\">\u{1f4e6}</div>\
            <p>{}</p>\
            <p class=\"empty-hint\">{}</p>\
            </div>",
            html_escape(&botlib::i18n::get(&locale, "products-state-empty-title")),
            html_escape(&botlib::i18n::get(&locale, "products-state-empty-desc"))
        )),
    }
}
pub(super) async fn handle_products_services(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Query(query): Query<ProductQuery>,
) -> impl IntoResponse {
    let pool = state.pool.clone();
    let locale = locale_from_headers(&headers);
    let render_locale = locale.clone();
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

        let mut db_query = services::table
            .filter(services::branch_id.eq(branch_id))
            .into_boxed();

        if let Some(ref category) = query.category {
            db_query = db_query.filter(services::category.eq(category));
        }

        if let Some(ref status) = query.status {
            if let Some(is_active) = parse_active_status(status) {
                db_query = db_query.filter(services::is_active.eq(is_active));
            }
        }

        if let Some(ref raw_type) = query.service_type {
            let service_type = raw_type.trim().to_ascii_lowercase();
            if !service_type.is_empty() && service_type != "all" {
                db_query = db_query.filter(services::service_type.eq(service_type));
            }
        }

        db_query = db_query.order(services::created_at.desc());

        let limit = query.limit.unwrap_or(50);
        db_query = db_query.limit(limit);

        let items = db_query
            .select((
                services::id,
                services::name,
                services::description,
                services::service_type,
                services::hourly_rate,
                services::fixed_price,
                services::currency,
                services::is_active,
                services::attributes,
            ))
            .load::<(Uuid, String, Option<String>, String, Option<BigDecimal>, Option<BigDecimal>, String, bool, serde_json::Value)>(&mut conn)
            .ok()?;

        if items.is_empty() {
            return Some(String::new());
        }

        let mut html = String::new();
        for (id, name, desc, svc_type, hourly, fixed, currency, is_active, attributes) in items {
            let desc_str = desc.unwrap_or_default();
            let type_str = match svc_type.as_str() {
                "hourly" => botlib::i18n::get(&render_locale, "products-type-hourly"),
                "fixed" => botlib::i18n::get(&render_locale, "products-type-fixed"),
                "recurring" => botlib::i18n::get(&render_locale, "products-type-recurring"),
                _ => svc_type.clone(),
            };
            let cur = currency.as_str();
            let rate = match svc_type.as_str() {
                "hourly" => hourly.as_ref(),
                "fixed" | "recurring" => fixed.as_ref(),
                _ => fixed.as_ref().or(hourly.as_ref()),
            };
            let price_str = rate
                .map(|value| {
                    let formatted = format_currency(bd_to_f64(value), cur);
                    if svc_type == "hourly" {
                        format!(
                            "{formatted}{}",
                            botlib::i18n::get(&render_locale, "products-rate-hourly-suffix")
                        )
                    } else {
                        formatted
                    }
                })
                .unwrap_or_else(|| "-".to_string());
            let raw_unit = attributes
                .get("unit")
                .and_then(|value| value.as_str())
                .filter(|value| !value.trim().is_empty())
                .map(|value| value.trim().to_ascii_lowercase())
                .unwrap_or_else(|| {
                    match svc_type.as_str() {
                        "hourly" => "hour",
                        "fixed" => "project",
                        "recurring" => "month",
                        _ => "-",
                    }
                    .to_string()
                });
            let unit_str = match raw_unit.as_str() {
                "hour" => botlib::i18n::get(&render_locale, "products-unit-hour"),
                "day" => botlib::i18n::get(&render_locale, "products-unit-day"),
                "project" => botlib::i18n::get(&render_locale, "products-unit-project"),
                "month" => botlib::i18n::get(&render_locale, "products-unit-month"),
                "year" => botlib::i18n::get(&render_locale, "products-unit-year"),
                "license" => botlib::i18n::get(&render_locale, "products-unit-license"),
                "seat" => botlib::i18n::get(&render_locale, "products-unit-seat"),
                "unit" => botlib::i18n::get(&render_locale, "products-unit-unit"),
                _ => raw_unit,
            };
            let active = is_active;
            let status_class = if active { "status-active" } else { "status-inactive" };
            let status_text = if active {
                botlib::i18n::get(&render_locale, "products-status-active")
            } else {
                botlib::i18n::get(&render_locale, "products-status-inactive")
            };

            html.push_str(&format!(
                "<tr class=\"service-row\" data-id=\"{id}\" data-type=\"{type_attr}\">\
                <td class=\"service-name\">{}</td>\
                <td class=\"service-description\">{}</td>\
                <td class=\"service-type\">{}</td>\
                <td class=\"service-price\">{}</td>\
                <td class=\"service-unit\">{}</td>\
                <td class=\"service-status\"><span class=\"{}\">{}</span></td>\
                <td class=\"service-actions\">\
                <button class=\"btn-sm\" type=\"button\" data-i18n=\"products-edit-service\" hx-get=\"/api/ui/products/services/{id}/edit\" hx-target=\"#products-modal-content\" hx-on::after-request=\"if(event.detail.successful) openProductsModal(this)\">{}</button>\
                </td>\
                </tr>",
                html_escape(&name),
                html_escape(&desc_str),
                html_escape(&type_str),
                price_str,
                html_escape(&unit_str),
                status_class,
                html_escape(&status_text),
                html_escape(&botlib::i18n::get(&render_locale, "products-edit-service")),
                type_attr = html_escape(&svc_type)
            ));
        }
        Some(html)
    })
    .await
    .ok()
    .flatten();

    match result {
        Some(html) if !html.is_empty() => Html(html),
        _ => Html(format!(
            "<tr class=\"empty-row\">\
            <td colspan=\"7\" class=\"empty-state\">\
            <div class=\"empty-icon\">\u{1f527}</div>\
            <p>{}</p>\
            <p class=\"empty-hint\">{}</p>\
            </td>\
            </tr>",
            html_escape(&botlib::i18n::get(&locale, "products-state-empty-services-title")),
            html_escape(&botlib::i18n::get(&locale, "products-state-empty-services-desc"))
        )),
    }
}
