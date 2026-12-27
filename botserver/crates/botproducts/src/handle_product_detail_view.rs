use super::*;

pub(super) async fn handle_product_detail_view(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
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
    let mut conn = match state.pool.get() {
        Ok(c) => c,
        Err(e) => {
            log::error!("botproducts DB error: {e}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };

    let product: Product = match products::table
        .filter(products::id.eq(id))
        .filter(products::branch_id.eq(branch_id))
        .first(&mut conn)
    {
        Ok(p) => p,
        Err(_) => {
            let message = botlib::i18n::get(&locale, "error-product-not-found");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };

    let price_str = format_currency(bd_to_f64(&product.price), &product.currency);
    let cost_str = product
        .cost
        .as_ref()
        .map(|c| format_currency(bd_to_f64(c), &product.currency))
        .unwrap_or_else(|| "-".to_string());
    let stock_str = if product.stock_quantity == -1 {
        "Unlimited".to_string()
    } else {
        product.stock_quantity.to_string()
    };
    let stock_display = if product.stock_quantity == -1 {
        botlib::i18n::get(&locale, "products-stock-unlimited")
    } else {
        stock_str
    };
    let active_label = botlib::i18n::get(&locale, "products-status-active");
    let inactive_label = botlib::i18n::get(&locale, "products-status-inactive");
    let status_badge = if product.is_active {
        format!("<span class=\"status-active\">{}</span>", html_escape(&active_label))
    } else {
        format!("<span class=\"status-inactive\">{}</span>", html_escape(&inactive_label))
    };
    let uncategorized = botlib::i18n::get(&locale, "products-uncategorized");
    let cat_str = product.category.as_deref().unwrap_or(&uncategorized);
    let no_description = botlib::i18n::get(&locale, "products-no-description");
    let desc_str = product.description.as_deref().unwrap_or(&no_description);
    let sku_str = product.sku.as_deref().unwrap_or("");
    let tax_rate = bd_to_f64(&product.tax_rate);
    let created = product.created_at.format("%Y-%m-%d %H:%M UTC");
    let updated = product.updated_at.format("%Y-%m-%d %H:%M UTC");
    let label = |key: &str, fallback: &str| -> String {
        let translated = botlib::i18n::get(&locale, key);
        if translated.starts_with('[') {
            fallback.to_string()
        } else {
            translated
        }
    };
    let sku_label = label("products-sku", "SKU");
    let category_label = label("products-category", "Category");
    let price_label = label("products-price", "Price");
    let cost_label = label("products-cost", "Cost");
    let tax_label = label("products-tax-rate", "Tax Rate (%)");
    let stock_label = label("products-stock", "Stock");
    let unit_label = label("products-unit", "Unit");
    let status_label = label("products-status", "Status");
    let barcode_label = label("products-barcode", "Barcode");
    let weight_label = label("products-weight", "Weight");
    let description_label = label("products-description", "Description");
    let created_label = label("products-created", "Created");
    let updated_label = label("products-updated", "Updated");

    Html(format!(
        "<div class=\"product-detail\">\
        <div class=\"product-form-header\">\
        <h2 class=\"product-form-title\">{name}</h2>\
        <button type=\"button\" class=\"form-close\" onclick=\"closeProductsModal()\" data-i18n-aria-label=\"action-close\" data-i18n-title=\"action-close\">\
        <svg width=\"20\" height=\"20\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\">\
        <line x1=\"18\" y1=\"6\" x2=\"6\" y2=\"18\"></line>\
        <line x1=\"6\" y1=\"6\" x2=\"18\" y2=\"18\"></line>\
        </svg></button></div>\
        <div class=\"detail-grid\">\
        <div class=\"detail-field\"><label>{sku_label}</label><span>{sku}</span></div>\
        <div class=\"detail-field\"><label>{category_label}</label><span>{cat}</span></div>\
        <div class=\"detail-field\"><label>{price_label}</label><span class=\"product-price\">{price}</span></div>\
        <div class=\"detail-field\"><label>{cost_label}</label><span>{cost}</span></div>\
        <div class=\"detail-field\"><label>{tax_label}</label><span>{tax_rate}%</span></div>\
        <div class=\"detail-field\"><label>{stock_label}</label><span>{stock}</span></div>\
        <div class=\"detail-field\"><label>{unit_label}</label><span>{unit}</span></div>\
        <div class=\"detail-field\"><label>{status_label}</label><span>{status}</span></div>\
        <div class=\"detail-field\"><label>{barcode_label}</label><span>{barcode}</span></div>\
        <div class=\"detail-field\"><label>{weight_label}</label><span>{weight}</span></div>\
        </div>\
        <div class=\"detail-section\"><label>{description_label}</label><p>{desc}</p></div>\
        <div class=\"detail-section detail-meta\"><small>{created_label}: {created} &mdash; {updated_label}: {updated}</small></div>\
        </div>",
        name = html_escape(&product.name),
        sku_label = html_escape(&sku_label),
        sku = html_escape(sku_str),
        category_label = html_escape(&category_label),
        cat = html_escape(cat_str),
        price_label = html_escape(&price_label),
        price = price_str,
        cost_label = html_escape(&cost_label),
        cost = cost_str,
        tax_label = html_escape(&tax_label),
        tax_rate = tax_rate,
        stock_label = html_escape(&stock_label),
        stock = html_escape(&stock_display),
        unit_label = html_escape(&unit_label),
        unit = html_escape(&product.unit),
        status_label = html_escape(&status_label),
        status = status_badge,
        barcode_label = html_escape(&barcode_label),
        barcode = product
            .attributes
            .get("barcode")
            .and_then(|v| v.as_str())
            .unwrap_or("-"),
        weight_label = html_escape(&weight_label),
        weight = product
            .attributes
            .get("weight")
            .map(|w| format!("{} kg", w))
            .unwrap_or_else(|| "-".to_string()),
        description_label = html_escape(&description_label),
        desc = html_escape(desc_str),
        created_label = html_escape(&created_label),
        created = created,
        updated_label = html_escape(&updated_label),
        updated = updated,
    ))
}
pub(super) async fn handle_product_edit_form(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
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
    let mut conn = match state.pool.get() {
        Ok(c) => c,
        Err(e) => {
            log::error!("botproducts DB error: {e}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };

    let product: Product = match products::table
        .filter(products::id.eq(id))
        .filter(products::branch_id.eq(branch_id))
        .first(&mut conn)
    {
        Ok(p) => p,
        Err(_) => {
            let message = botlib::i18n::get(&locale, "error-product-not-found");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };

    let price_str = product.price.to_string();
    let cost_str = product
        .cost
        .as_ref()
        .map_or_else(String::new, |c| c.to_string());
    let tax_rate_str = product.tax_rate.to_string();
    let active_sel = |v: bool, expected: bool| {
        if v == expected { "selected" } else { "" }
    };
    let cat_sel = |c: &str| {
        if product.category.as_deref() == Some(c) {
            "selected"
        } else {
            ""
        }
    };
    let unit_sel = |u: &str| {
        if product.unit == u { "selected" } else { "" }
    };
    let known_categories = [
        "software",
        "hardware",
        "subscription",
        "consulting",
        "training",
        "support",
        "other",
    ];
    let extra_category = match product.category.as_deref().map(str::trim) {
        Some(category)
            if !category.is_empty() && !known_categories.contains(&category) =>
        {
            format!(
                "<option value=\"{0}\" selected>{0}</option>",
                html_escape(category)
            )
        }
        _ => String::new(),
    };
    let known_units = ["unit", "license", "seat", "hour", "month", "year"];
    let unit_value = product.unit.trim();
    let extra_unit = if !unit_value.is_empty() && !known_units.contains(&unit_value) {
        format!(
            "<option value=\"{0}\" selected>{0}</option>",
            html_escape(unit_value)
        )
    } else {
        String::new()
    };

    Html(format!(
        "<form class=\"product-form\" data-products-edit-form=\"true\" hx-put=\"/api/products/items/{id}\" hx-ext=\"json-enc\" hx-swap=\"none\" hx-disabled-elt=\"find button[type='submit']\">\
        <div class=\"product-form-header\">\
        <h2 class=\"product-form-title\" data-i18n=\"products-edit-product\">Edit Product</h2>\
        <button type=\"button\" class=\"form-close\" onclick=\"closeProductsModal()\" data-i18n-title=\"action-close\" data-i18n-aria-label=\"action-close\">\
        <svg width=\"20\" height=\"20\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" aria-hidden=\"true\">\
        <line x1=\"18\" y1=\"6\" x2=\"6\" y2=\"18\"></line>\
        <line x1=\"6\" y1=\"6\" x2=\"18\" y2=\"18\"></line>\
        </svg></button></div>\
        <div class=\"form-error\" role=\"alert\" aria-live=\"assertive\" tabindex=\"-1\" hidden data-products-form-error></div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-name\" data-i18n=\"products-name\">Product Name *</label>\
        <input type=\"text\" id=\"product-edit-name\" name=\"name\" class=\"form-input\" value=\"{name}\" required></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-sku\" data-i18n=\"products-sku\">SKU</label>\
        <input type=\"text\" id=\"product-edit-sku\" name=\"sku\" class=\"form-input\" value=\"{sku}\"></div>\
        </div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-description\" data-i18n=\"products-description\">Description</label>\
        <textarea id=\"product-edit-description\" name=\"description\" class=\"form-textarea\" rows=\"3\">{desc}</textarea></div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-price\" data-i18n=\"products-price\">Price</label>\
        <input type=\"number\" id=\"product-edit-price\" name=\"price\" class=\"form-input\" value=\"{price}\" required min=\"0\" step=\"0.01\"></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-cost\" data-i18n=\"products-cost\">Cost</label>\
        <input type=\"number\" id=\"product-edit-cost\" name=\"cost\" class=\"form-input\" value=\"{cost}\" min=\"0\" step=\"0.01\"></div>\
        </div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-category\" data-i18n=\"products-category\">Category</label>\
        <select id=\"product-edit-category\" name=\"category\" class=\"form-select\">\
        <option value=\"\" data-i18n=\"products-select-category\">Select category...</option>\
        <option value=\"software\" {cat_sel_sw} data-i18n=\"products-cat-software\">Software</option>\
        <option value=\"hardware\" {cat_sel_hw} data-i18n=\"products-cat-hardware\">Hardware</option>\
        <option value=\"subscription\" {cat_sel_sub} data-i18n=\"products-cat-subscription\">Subscription</option>\
        <option value=\"consulting\" {cat_sel_con} data-i18n=\"products-cat-consulting\">Consulting</option>\
        <option value=\"training\" {cat_sel_tr} data-i18n=\"products-cat-training\">Training</option>\
        <option value=\"support\" {cat_sel_sup} data-i18n=\"products-cat-support\">Support</option>\
        <option value=\"other\" {cat_sel_oth} data-i18n=\"products-cat-other\">Other</option>\
        {extra_category}\
        </select></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-unit\" data-i18n=\"products-unit\">Unit</label>\
        <select id=\"product-edit-unit\" name=\"unit\" class=\"form-select\">\
        <option value=\"unit\" {unit_u} data-i18n=\"products-unit-unit\">Unit</option>\
        <option value=\"license\" {unit_l} data-i18n=\"products-unit-license\">License</option>\
        <option value=\"seat\" {unit_s} data-i18n=\"products-unit-seat\">Seat</option>\
        <option value=\"hour\" {unit_h} data-i18n=\"products-unit-hour\">Hour</option>\
        <option value=\"month\" {unit_m} data-i18n=\"products-unit-month\">Month</option>\
        <option value=\"year\" {unit_y} data-i18n=\"products-unit-year\">Year</option>\
        {extra_unit}\
        </select></div>\
        </div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-status\" data-i18n=\"products-status\">Status</label>\
        <select id=\"product-edit-status\" name=\"status\" class=\"form-select\">\
        <option value=\"active\" {status_a} data-i18n=\"products-status-active\">Active</option>\
        <option value=\"inactive\" {status_i} data-i18n=\"products-status-inactive\">Inactive</option>\
        </select></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-tax\" data-i18n=\"products-tax-rate\">Tax Rate (%)</label>\
        <input type=\"number\" id=\"product-edit-tax\" name=\"tax_rate\" class=\"form-input\" value=\"{tax_rate}\" required min=\"0\" step=\"0.01\"></div>\
        </div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-stock\" data-i18n=\"products-stock-quantity\">Stock Quantity</label>\
        <input type=\"number\" id=\"product-edit-stock\" name=\"stock_quantity\" class=\"form-input\" value=\"{stock}\" required min=\"-1\" step=\"1\"></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-threshold\" data-i18n=\"products-low-stock-threshold\">Low Stock Threshold</label>\
        <input type=\"number\" id=\"product-edit-threshold\" name=\"low_stock_threshold\" class=\"form-input\" value=\"{low_stock}\" required min=\"0\" step=\"1\"></div>\
        </div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"product-edit-barcode\" data-i18n=\"products-barcode\">Barcode</label>\
        <input type=\"text\" id=\"product-edit-barcode\" name=\"barcode\" class=\"form-input\" value=\"{barcode}\"></div>\
        <div class=\"form-actions\">\
        <button type=\"button\" class=\"form-btn secondary\" onclick=\"closeProductsModal()\" data-i18n=\"common-cancel\">Cancel</button>\
        <button type=\"submit\" class=\"form-btn primary\" data-i18n=\"products-update\">Update Product</button>\
        </div>\
        </form>",
        id = html_escape(&id.to_string()),
        name = html_escape(&product.name),
        sku = html_escape(product.sku.as_deref().unwrap_or("")),
        desc = html_escape(product.description.as_deref().unwrap_or("")),
        price = price_str,
        cost = cost_str,
        cat_sel_sw = cat_sel("software"),
        cat_sel_hw = cat_sel("hardware"),
        cat_sel_sub = cat_sel("subscription"),
        cat_sel_con = cat_sel("consulting"),
        cat_sel_tr = cat_sel("training"),
        cat_sel_sup = cat_sel("support"),
        cat_sel_oth = cat_sel("other"),
        extra_category = extra_category,
        unit_u = unit_sel("unit"),
        unit_l = unit_sel("license"),
        unit_s = unit_sel("seat"),
        unit_h = unit_sel("hour"),
        unit_m = unit_sel("month"),
        unit_y = unit_sel("year"),
        extra_unit = extra_unit,
        status_a = active_sel(product.is_active, true),
        status_i = active_sel(product.is_active, false),
        tax_rate = tax_rate_str,
        stock = product.stock_quantity.to_string(),
        low_stock = product.low_stock_threshold.to_string(),
        barcode = html_escape(
            product
                .attributes
                .get("barcode")
                .and_then(|v| v.as_str())
                .unwrap_or("")
        ),
    ))
}
pub(super) async fn handle_products_debug() -> &'static str {
    "products debug ok"
}
pub fn configure_products_routes() -> Router<Arc<ProductsState>> {
    Router::new()
        .route("/api/ui/products/items", get(handle_products_items))
        .route(
            "/api/ui/products/items/:id/detail",
            get(handle_product_detail_view),
        )
        .route(
            "/api/ui/products/items/:id/edit",
            get(handle_product_edit_form),
        )
        .route(
            "/api/ui/products/items/:id/debug",
            get(handle_products_debug),
        )
        .route("/api/ui/products/services", get(handle_products_services))
        .route(
            "/api/ui/products/services/:id/edit",
            get(handle_service_edit_form),
        )
        .route(
            "/api/ui/products/pricelists",
            get(handle_products_pricelists),
        )
        .route(
            "/api/ui/products/pricelists/:id/edit",
            get(handle_pricelist_edit_form),
        )
        .route(
            "/api/ui/products/categories",
            get(handle_products_categories),
        )
        .route(
            "/api/ui/products/categories/:id/edit",
            get(handle_category_edit_form),
        )
        .route(
            "/api/ui/products/items/:id/stock-form",
            get(handle_product_stock_form),
        )
        .route(
            "/api/ui/products/stats/total-products",
            get(handle_total_products),
        )
        .route(
            "/api/ui/products/stats/total-services",
            get(handle_total_services),
        )
        .route(
            "/api/ui/products/stats/pricelists",
            get(handle_total_pricelists),
        )
        .route("/api/ui/products/stats/active", get(handle_active_products))
        .route("/api/ui/products/search", get(handle_products_search))
}
