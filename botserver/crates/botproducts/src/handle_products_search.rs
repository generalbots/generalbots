use super::*;

pub(super) async fn handle_products_search(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Query(query): Query<SearchQuery>,
) -> impl IntoResponse {
    let q = query.q.clone().unwrap_or_else(String::new).trim().to_string();
    if q.is_empty() {
        return Html(String::new());
    }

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
    let search_term = format!("%{q}%");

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

        let product_items = products::table
            .filter(products::branch_id.eq(branch_id))
            .filter(
                products::name
                    .ilike(&search_term)
                    .or(products::sku.ilike(&search_term))
                    .or(products::description.ilike(&search_term)),
            )
            .order(products::name.asc())
            .limit(20)
            .select((
                products::id,
                products::sku,
                products::name,
                products::category,
                products::price,
                products::currency,
            ))
            .load::<(Uuid, Option<String>, String, Option<String>, BigDecimal, String)>(&mut conn)
            .unwrap_or_else(|err| {
                log::warn!("failed to search products: {err}");
                Vec::new()
            });

        let service_items = services::table
            .filter(services::branch_id.eq(branch_id))
            .filter(
                services::name
                    .ilike(&search_term)
                    .or(services::description.ilike(&search_term))
                    .or(services::category.ilike(&search_term)),
            )
            .order(services::name.asc())
            .limit(20)
            .select((
                services::id,
                services::name,
                services::service_type,
                services::hourly_rate,
                services::fixed_price,
                services::currency,
                services::attributes,
            ))
            .load::<(
                Uuid,
                String,
                String,
                Option<BigDecimal>,
                Option<BigDecimal>,
                String,
                serde_json::Value,
            )>(&mut conn)
            .unwrap_or_else(|err| {
                log::warn!("failed to search services: {err}");
                Vec::new()
            });

        if product_items.is_empty() && service_items.is_empty() {
            return Some(String::new());
        }

        let uncategorized = botlib::i18n::get(&render_locale, "products-uncategorized");
        let mut html = String::new();
        if !product_items.is_empty() {
            let heading = botlib::i18n::get(&render_locale, "products-items");
            html.push_str(&format!(
                "<div class=\"search-results-group\"><div class=\"search-results-title\">{}</div>",
                html_escape(&heading)
            ));
            for (id, sku, name, category, price, currency) in product_items {
                let sku_str = sku
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("-")
                    .to_string();
                let cat_id = category.unwrap_or_else(String::new);
                let cat_str = cat_map.get(&cat_id).cloned().unwrap_or_else(|| {
                    if cat_id.is_empty() {
                        uncategorized.clone()
                    } else {
                        cat_id
                    }
                });
                let price_str = format_currency(bd_to_f64(&price), &currency);
                html.push_str(&format!(
                    "<button type=\"button\" class=\"search-result-item\" data-search-type=\"product\" hx-get=\"/api/ui/products/items/{id}/detail\" hx-target=\"#products-modal-content\" hx-on::after-request=\"if(event.detail.successful) openProductsModal(this)\">\
                    <span class=\"result-name\">{}</span>\
                    <span class=\"result-sku\">{}</span>\
                    <span class=\"result-category\">{}</span>\
                    <span class=\"result-price\">{}</span>\
                    </button>",
                    html_escape(&name),
                    html_escape(&sku_str),
                    html_escape(&cat_str),
                    price_str
                ));
            }
            html.push_str("</div>");
        }
        if !service_items.is_empty() {
            let heading = botlib::i18n::get(&render_locale, "products-services");
            html.push_str(&format!(
                "<div class=\"search-results-group\"><div class=\"search-results-title\">{}</div>",
                html_escape(&heading)
            ));
            for (id, name, svc_type, hourly, fixed, currency, attributes) in service_items {
                let type_str = match svc_type.as_str() {
                    "hourly" => botlib::i18n::get(&render_locale, "products-type-hourly"),
                    "fixed" => botlib::i18n::get(&render_locale, "products-type-fixed"),
                    "recurring" => botlib::i18n::get(&render_locale, "products-type-recurring"),
                    _ => svc_type.clone(),
                };
                let rate = match svc_type.as_str() {
                    "hourly" => hourly.as_ref(),
                    "fixed" | "recurring" => fixed.as_ref(),
                    _ => fixed.as_ref().or(hourly.as_ref()),
                };
                let price_str = rate
                    .map(|value| {
                        let formatted = format_currency(bd_to_f64(value), &currency);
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
                let unit = attributes
                    .get("unit")
                    .and_then(|value| value.as_str())
                    .unwrap_or("");
                html.push_str(&format!(
                    "<button type=\"button\" class=\"search-result-item\" data-search-type=\"service\" hx-get=\"/api/ui/products/services/{id}/edit\" hx-target=\"#products-modal-content\" hx-on::after-request=\"if(event.detail.successful) openProductsModal(this)\">\
                    <span class=\"result-name\">{}</span>\
                    <span class=\"result-sku\">{}</span>\
                    <span class=\"result-category\">{}</span>\
                    <span class=\"result-price\">{}</span>\
                    </button>",
                    html_escape(&name),
                    html_escape(unit),
                    html_escape(&type_str),
                    price_str
                ));
            }
            html.push_str("</div>");
        }
        Some(format!("<div class=\"search-results\">{html}</div>"))
    })
    .await
    .ok()
    .flatten();

    match result {
        Some(html) if !html.is_empty() => Html(html),
        _ => Html(format!(
            "<div class=\"search-results-empty\">\
            <p>{}</p>\
            </div>",
            html_escape(&botlib::i18n::translate(
                &locale,
                "products-search-no-results",
                &[("query", &q)]
            ))
        )),
    }
}
