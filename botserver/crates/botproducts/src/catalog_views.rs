use super::*;
use diesel::OptionalExtension;

fn read_branch(headers: &HeaderMap, state: &ProductsState) -> Uuid {
    crate::scope::branch_from_jwt_pool(headers, &state.pool).unwrap_or_else(|| {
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
    })
}

pub(super) async fn handle_products_categories(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let locale = locale_from_headers(&headers);
    let branch_id = read_branch(&headers, &state);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("botproducts DB error: {error}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };
    let categories = product_categories::table
        .filter(product_categories::branch_id.eq(branch_id))
        .order(product_categories::sort_order.asc())
        .order(product_categories::name.asc())
        .load::<ProductCategory>(&mut conn)
        .unwrap_or_else(|error| {
            log::warn!("failed to load product categories: {error}");
            Vec::new()
        });

    if categories.is_empty() {
        return Html(format!(
            "<tr class=\"empty-row\"><td colspan=\"4\" class=\"empty-state\">\
            <div class=\"empty-icon\">\u{1f3f7}</div>\
            <p>{}</p><p class=\"empty-hint\">{}</p></td></tr>",
            html_escape(&botlib::i18n::get(&locale, "products-category-empty-title")),
            html_escape(&botlib::i18n::get(&locale, "products-category-empty-desc"))
        ));
    }

    let active = botlib::i18n::get(&locale, "products-status-active");
    let inactive = botlib::i18n::get(&locale, "products-status-inactive");
    let edit_label = botlib::i18n::get(&locale, "action-edit");
    let delete_label = botlib::i18n::get(&locale, "action-delete");
    let mut html = String::new();
    for category in categories {
        let id = category.id;
        let status_class = if category.is_active {
            "status-active"
        } else {
            "status-inactive"
        };
        let status_text = if category.is_active { &active } else { &inactive };
        let description = category.description.unwrap_or_default();
        html.push_str(&format!(
            "<tr class=\"category-row\" data-id=\"{id}\">\
            <td class=\"category-name\">{}</td>\
            <td class=\"category-description\">{}</td>\
            <td class=\"category-status\"><span class=\"{}\">{}</span></td>\
            <td class=\"category-actions\">\
            <button class=\"btn-sm\" type=\"button\" hx-get=\"/api/ui/products/categories/{id}/edit\" hx-target=\"#products-modal-content\" hx-on::after-request=\"if(event.detail.successful) openProductsModal(this)\">{}</button>\
            <button class=\"btn-sm btn-danger\" type=\"button\" data-delete-category=\"{id}\">{}</button>\
            </td></tr>",
            html_escape(&category.name),
            html_escape(&description),
            status_class,
            html_escape(status_text),
            html_escape(&edit_label),
            html_escape(&delete_label),
        ));
    }
    Html(html)
}

pub(super) async fn handle_category_edit_form(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let locale = locale_from_headers(&headers);
    let branch_id = read_branch(&headers, &state);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("botproducts DB error: {error}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };
    let category = match product_categories::table
        .filter(product_categories::id.eq(id))
        .filter(product_categories::branch_id.eq(branch_id))
        .first::<ProductCategory>(&mut conn)
        .optional()
    {
        Ok(Some(category)) => category,
        Ok(None) => {
            let message = botlib::i18n::get(&locale, "error-category-not-found");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
        Err(error) => {
            log::error!("botproducts DB error: {error}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };
    let active_sel = if category.is_active { " selected" } else { "" };
    let inactive_sel = if category.is_active { "" } else { " selected" };
    Html(format!(
        "<form class=\"product-form\" data-products-category-form=\"true\" hx-put=\"/api/products/categories/{id}\" hx-ext=\"json-enc\" hx-swap=\"none\" hx-disabled-elt=\"find button[type='submit']\">\
        <div class=\"product-form-header\">\
        <h2 class=\"product-form-title\" data-i18n=\"products-edit-category\">Edit Category</h2>\
        <button type=\"button\" class=\"form-close\" onclick=\"closeProductsModal()\" data-i18n-title=\"action-close\" data-i18n-aria-label=\"action-close\">\
        <svg width=\"20\" height=\"20\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" aria-hidden=\"true\">\
        <line x1=\"18\" y1=\"6\" x2=\"6\" y2=\"18\"></line><line x1=\"6\" y1=\"6\" x2=\"18\" y2=\"18\"></line>\
        </svg></button></div>\
        <div class=\"form-error\" role=\"alert\" aria-live=\"assertive\" tabindex=\"-1\" hidden data-products-category-form-error></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"category-name\" data-i18n=\"products-category-name\">Category Name *</label>\
        <input id=\"category-name\" type=\"text\" name=\"name\" class=\"form-input\" required pattern=\".*\\S.*\" autocomplete=\"off\" value=\"{name}\"></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"category-description\" data-i18n=\"products-description\">Description</label>\
        <textarea id=\"category-description\" name=\"description\" class=\"form-textarea\" rows=\"3\">{description}</textarea></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"category-status\" data-i18n=\"products-status\">Status</label>\
        <select id=\"category-status\" name=\"status\" class=\"form-select\">\
        <option value=\"active\"{active_sel} data-i18n=\"products-status-active\">Active</option>\
        <option value=\"inactive\"{inactive_sel} data-i18n=\"products-status-inactive\">Inactive</option>\
        </select></div>\
        <div class=\"form-actions\">\
        <button type=\"button\" class=\"form-btn secondary\" onclick=\"closeProductsModal()\" data-i18n=\"common-cancel\">Cancel</button>\
        <button type=\"submit\" class=\"form-btn primary\" data-i18n=\"action-save\">Save</button>\
        </div></form>",
        id = html_escape(&id.to_string()),
        name = html_escape(&category.name),
        description = html_escape(category.description.as_deref().unwrap_or("")),
        active_sel = active_sel,
        inactive_sel = inactive_sel,
    ))
}

pub(super) async fn handle_pricelist_edit_form(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let locale = locale_from_headers(&headers);
    let branch_id = read_branch(&headers, &state);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("botproducts DB error: {error}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };
    let list = match price_lists::table
        .filter(price_lists::id.eq(id))
        .filter(price_lists::branch_id.eq(branch_id))
        .first::<PriceList>(&mut conn)
        .optional()
    {
        Ok(Some(list)) => list,
        Ok(None) => {
            let message = botlib::i18n::get(&locale, "error-price-list-not-found");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
        Err(error) => {
            log::error!("botproducts DB error: {error}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };
    let currencies = ["USD", "EUR", "BRL", "GBP"];
    let mut currency_options = String::new();
    for currency in currencies {
        let sel = if list.currency == currency { " selected" } else { "" };
        currency_options.push_str(&format!(
            "<option value=\"{currency}\"{sel}>{currency}</option>"
        ));
    }
    if !currencies.contains(&list.currency.as_str()) {
        currency_options.push_str(&format!(
            "<option value=\"{}\" selected>{}</option>",
            html_escape(&list.currency),
            html_escape(&list.currency)
        ));
    }
    let valid_from = list
        .valid_from
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let valid_until = list
        .valid_until
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let discount = bd_to_f64(&list.discount_percent);
    let discount_value = if discount > 0.0 {
        discount.to_string()
    } else {
        String::new()
    };
    let default_checked = if list.is_default { " checked" } else { "" };
    let active_checked = if list.is_active { " checked" } else { "" };
    Html(format!(
        "<form class=\"product-form\" data-products-pricelist-form=\"true\" hx-put=\"/api/products/price-lists/{id}\" hx-ext=\"json-enc\" hx-swap=\"none\" hx-disabled-elt=\"find button[type='submit']\">\
        <div class=\"product-form-header\">\
        <h2 class=\"product-form-title\" data-i18n=\"products-pricelist-edit\">Edit Price List</h2>\
        <button type=\"button\" class=\"form-close\" onclick=\"closeProductsModal()\" data-i18n-title=\"action-close\" data-i18n-aria-label=\"action-close\">\
        <svg width=\"20\" height=\"20\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" aria-hidden=\"true\">\
        <line x1=\"18\" y1=\"6\" x2=\"6\" y2=\"18\"></line><line x1=\"6\" y1=\"6\" x2=\"18\" y2=\"18\"></line>\
        </svg></button></div>\
        <div class=\"form-error\" role=\"alert\" aria-live=\"assertive\" tabindex=\"-1\" hidden data-products-pricelist-error></div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"pricelist-name\" data-i18n=\"products-pricelist-name\">Price List Name *</label>\
        <input id=\"pricelist-name\" type=\"text\" name=\"name\" class=\"form-input\" required autocomplete=\"off\" value=\"{name}\"></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"pricelist-currency\" data-i18n=\"products-pricelist-currency\">Currency</label>\
        <select id=\"pricelist-currency\" name=\"currency\" class=\"form-select\">{currency_options}</select></div></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"pricelist-description\" data-i18n=\"products-pricelist-description\">Description</label>\
        <textarea id=\"pricelist-description\" name=\"description\" class=\"form-textarea\" rows=\"3\">{description}</textarea></div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"pricelist-valid-from\" data-i18n=\"products-pricelist-valid-from\">Valid From</label>\
        <input id=\"pricelist-valid-from\" type=\"date\" name=\"valid_from\" class=\"form-input\" value=\"{valid_from}\"></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"pricelist-valid-until\" data-i18n=\"products-pricelist-valid-until\">Valid Until</label>\
        <input id=\"pricelist-valid-until\" type=\"date\" name=\"valid_until\" class=\"form-input\" value=\"{valid_until}\"></div></div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"pricelist-discount-percent\" data-i18n=\"products-pricelist-discount\">Discount %</label>\
        <input id=\"pricelist-discount-percent\" type=\"number\" name=\"discount_percent\" class=\"form-input\" inputmode=\"decimal\" min=\"0\" max=\"100\" step=\"0.01\" value=\"{discount}\"></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"pricelist-customer-group\" data-i18n=\"products-pricelist-customer-group\">Customer group</label>\
        <input id=\"pricelist-customer-group\" type=\"text\" name=\"customer_group\" class=\"form-input\" value=\"{customer_group}\"></div></div>\
        <label class=\"offer-cloud-check\"><input id=\"pricelist-default\" name=\"is_default\" type=\"checkbox\"{default_checked}> <span data-i18n=\"products-pricelist-default\">Default price list</span></label>\
        <label class=\"offer-cloud-check\"><input id=\"pricelist-active\" name=\"is_active\" type=\"checkbox\"{active_checked}> <span data-i18n=\"products-status-active\">Active</span></label>\
        <div class=\"form-actions\">\
        <button type=\"button\" class=\"form-btn secondary\" onclick=\"closeProductsModal()\" data-i18n=\"common-cancel\">Cancel</button>\
        <button type=\"submit\" class=\"form-btn primary\" data-i18n=\"action-save\">Save</button>\
        </div></form>",
        id = html_escape(&id.to_string()),
        name = html_escape(&list.name),
        description = html_escape(list.description.as_deref().unwrap_or("")),
        currency_options = currency_options,
        valid_from = html_escape(&valid_from),
        valid_until = html_escape(&valid_until),
        discount = html_escape(&discount_value),
        customer_group = html_escape(list.customer_group.as_deref().unwrap_or("")),
        default_checked = default_checked,
        active_checked = active_checked,
    ))
}
