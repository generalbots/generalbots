use super::*;
use diesel::OptionalExtension;

fn movement_label(locale: &botlib::i18n::Locale, movement_type: &str) -> String {
    match movement_type {
        "in" | "purchase" | "return" | "adjustment_add" => {
            botlib::i18n::get(locale, "products-stock-type-in")
        }
        "out" | "sale" | "adjustment_remove" | "damage" => {
            botlib::i18n::get(locale, "products-stock-type-out")
        }
        "set" => botlib::i18n::get(locale, "products-stock-type-set"),
        _ => botlib::i18n::get(locale, "products-stock-type-other"),
    }
}

pub(super) async fn handle_product_stock_form(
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
        Ok(conn) => conn,
        Err(error) => {
            log::error!("botproducts DB error: {error}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };

    let product = match products::table
        .filter(products::id.eq(id))
        .filter(products::branch_id.eq(branch_id))
        .first::<Product>(&mut conn)
        .optional()
    {
        Ok(Some(product)) => product,
        Ok(None) => {
            let message = botlib::i18n::get(&locale, "error-product-not-found");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
        Err(error) => {
            log::error!("botproducts DB error: {error}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };

    let movements = inventory_movements::table
        .filter(inventory_movements::product_id.eq(id))
        .filter(inventory_movements::branch_id.eq(branch_id))
        .order(inventory_movements::created_at.desc())
        .limit(5)
        .select((
            inventory_movements::movement_type,
            inventory_movements::quantity,
            inventory_movements::notes,
            inventory_movements::created_at,
        ))
        .load::<(String, i32, Option<String>, DateTime<Utc>)>(&mut conn)
        .unwrap_or_else(|error| {
            log::warn!("failed to load stock movements: {error}");
            Vec::new()
        });

    let unlimited_label = botlib::i18n::get(&locale, "products-stock-unlimited");
    let current_stock = if product.stock_quantity == -1 {
        unlimited_label
    } else {
        product.stock_quantity.to_string()
    };
    let history_html = if movements.is_empty() {
        format!(
            "<p class=\"stock-history-empty\">{}</p>",
            html_escape(&botlib::i18n::get(&locale, "products-stock-no-history"))
        )
    } else {
        let mut rows = String::new();
        for (movement_type, quantity, notes, created_at) in movements {
            let label = movement_label(&locale, &movement_type);
            let note = notes.unwrap_or_default();
            rows.push_str(&format!(
                "<li class=\"stock-history-item\"><span class=\"stock-history-type\">{}</span><span class=\"stock-history-qty\">{:+}</span><span class=\"stock-history-time\">{}</span>{}</li>",
                html_escape(&label),
                quantity,
                created_at.format("%Y-%m-%d %H:%M"),
                if note.trim().is_empty() {
                    String::new()
                } else {
                    format!(
                        "<span class=\"stock-history-note\">{}</span>",
                        html_escape(note.trim())
                    )
                }
            ));
        }
        format!("<ul class=\"stock-history-list\">{rows}</ul>")
    };

    Html(format!(
        "<form class=\"product-form\" data-stock-form=\"true\" data-stock-product-id=\"{id}\" hx-put=\"/api/products/items/{id}/stock\" hx-ext=\"json-enc\" hx-swap=\"none\" hx-disabled-elt=\"find button[type='submit']\" hx-on::config-request=\"window.productsPrepareStockRequest(event)\" hx-on::after-request=\"window.productsHandleStockResponse(event)\">\
        <div class=\"product-form-header\">\
        <h2 class=\"product-form-title\" data-i18n=\"products-stock-form-title\">Adjust stock</h2>\
        <button type=\"button\" class=\"form-close\" onclick=\"closeProductsModal()\" data-i18n-title=\"action-close\" data-i18n-aria-label=\"action-close\">\
        <svg width=\"20\" height=\"20\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" aria-hidden=\"true\">\
        <line x1=\"18\" y1=\"6\" x2=\"6\" y2=\"18\"></line><line x1=\"6\" y1=\"6\" x2=\"18\" y2=\"18\"></line>\
        </svg></button></div>\
        <div class=\"form-error\" role=\"alert\" aria-live=\"assertive\" tabindex=\"-1\" hidden data-products-stock-error></div>\
        <p class=\"stock-current\"><span data-i18n=\"products-stock-current\">Current stock</span>: <strong>{current_stock}</strong></p>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"stock-movement-type\" data-i18n=\"products-stock-movement\">Movement</label>\
        <select id=\"stock-movement-type\" name=\"movement_type\" class=\"form-select\" required>\
        <option value=\"in\" data-i18n=\"products-stock-movement-in\">Add stock</option>\
        <option value=\"out\" data-i18n=\"products-stock-movement-out\">Remove stock</option>\
        <option value=\"set\" data-i18n=\"products-stock-movement-set\">Set quantity</option>\
        </select></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"stock-quantity\" data-i18n=\"products-stock-amount\">Quantity</label>\
        <input id=\"stock-quantity\" type=\"number\" name=\"quantity\" class=\"form-input\" required min=\"-1\" step=\"1\"></div>\
        </div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"stock-notes\" data-i18n=\"products-stock-notes\">Notes</label>\
        <textarea id=\"stock-notes\" name=\"notes\" class=\"form-textarea\" rows=\"2\"></textarea></div>\
        <div class=\"stock-history\"><h3 class=\"stock-history-title\" data-i18n=\"products-stock-history\">Recent movements</h3>{history_html}</div>\
        <div class=\"form-actions\">\
        <button type=\"button\" class=\"form-btn secondary\" onclick=\"closeProductsModal()\" data-i18n=\"common-cancel\">Cancel</button>\
        <button type=\"submit\" class=\"form-btn primary\" data-i18n=\"action-save\">Save</button>\
        </div></form>",
        id = html_escape(&id.to_string()),
        current_stock = html_escape(&current_stock),
        history_html = history_html,
    ))
}
