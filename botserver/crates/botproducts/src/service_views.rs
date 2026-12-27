use super::*;
use diesel::OptionalExtension;

fn selected(condition: bool) -> &'static str {
    if condition {
        " selected"
    } else {
        ""
    }
}

fn attr_text(attributes: &serde_json::Value, key: &str) -> String {
    match attributes.get(key) {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Number(number)) => number.to_string(),
        Some(serde_json::Value::Bool(value)) => value.to_string(),
        _ => String::new(),
    }
}

pub(super) async fn handle_service_edit_form(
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

    let service = match services::table
        .filter(services::id.eq(id))
        .filter(services::branch_id.eq(branch_id))
        .first::<Service>(&mut conn)
        .optional()
    {
        Ok(Some(service)) => service,
        Ok(None) => {
            let message = botlib::i18n::get(&locale, "error-service-not-found");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
        Err(error) => {
            log::error!("botproducts DB error: {error}");
            let message = botlib::i18n::get(&locale, "error-db-unavailable");
            return Html(format!("<div class=\"error\">{message}</div>"));
        }
    };

    let service_type = service.service_type.as_str();
    let rate = match service_type {
        "hourly" => service.hourly_rate.as_ref(),
        _ => service.fixed_price.as_ref().or(service.hourly_rate.as_ref()),
    };
    let price_str = rate.map(|value| value.to_string()).unwrap_or_default();
    let unit_value = attr_text(&service.attributes, "unit");
    let unit = if unit_value.is_empty() {
        match service_type {
            "hourly" => "hour".to_string(),
            "recurring" => "month".to_string(),
            _ => "project".to_string(),
        }
    } else {
        unit_value
    };
    let billing_cycle = attr_text(&service.attributes, "billing_cycle");
    let trial_days = attr_text(&service.attributes, "trial_days");
    let min_hours = attr_text(&service.attributes, "min_hours");
    let max_hours = attr_text(&service.attributes, "max_hours");
    let taxable = attr_text(&service.attributes, "taxable");
    let is_taxable = taxable != "false";
    let recurring_display = if service_type == "recurring" {
        "grid"
    } else {
        "none"
    };
    let duration_display = if service_type == "recurring" {
        "none"
    } else {
        "grid"
    };
    let recurring_note_display = if service_type == "recurring" {
        "block"
    } else {
        "none"
    };

    let known_categories = [
        "consulting",
        "development",
        "training",
        "support",
        "maintenance",
        "implementation",
        "other",
    ];
    let extra_category = match service.category.as_deref().map(str::trim) {
        Some(category) if !category.is_empty() && !known_categories.contains(&category) => {
            format!(
                "<option value=\"{0}\" selected>{0}</option>",
                html_escape(category)
            )
        }
        _ => String::new(),
    };
    let cat_sel = |value: &str| selected(service.category.as_deref() == Some(value));
    let known_units = ["hour", "day", "project", "month", "year"];
    let extra_unit = if !unit.is_empty() && !known_units.contains(&unit.as_str()) {
        format!(
            "<option value=\"{0}\" selected>{0}</option>",
            html_escape(&unit)
        )
    } else {
        String::new()
    };
    let unit_sel = |value: &str| selected(unit == value);

    Html(format!(
        "<form id=\"service-form\" class=\"product-form\" data-service-form=\"true\" hx-put=\"/api/products/services/{id}\" hx-ext=\"json-enc\" hx-swap=\"none\" hx-disabled-elt=\"find button[type='submit']\" hx-on::config-request=\"window.productsPrepareServiceRequest(event)\" hx-on::after-request=\"window.productsHandleServiceResponse(event)\">\
        <div class=\"product-form-header\">\
        <h2 class=\"product-form-title\" data-i18n=\"products-edit-service\">Edit Service</h2>\
        <button type=\"button\" class=\"form-close\" onclick=\"closeProductsModal()\" data-i18n-title=\"action-close\" data-i18n-aria-label=\"action-close\">\
        <svg width=\"20\" height=\"20\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" aria-hidden=\"true\">\
        <line x1=\"18\" y1=\"6\" x2=\"6\" y2=\"18\"></line><line x1=\"6\" y1=\"6\" x2=\"18\" y2=\"18\"></line>\
        </svg></button></div>\
        <div class=\"form-error\" role=\"alert\" aria-live=\"assertive\" tabindex=\"-1\" hidden data-products-form-error></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-name\" data-i18n=\"products-service-name\">Service Name *</label>\
        <input id=\"service-name\" type=\"text\" name=\"name\" class=\"form-input\" required data-i18n-placeholder=\"products-placeholder-service-name\" autocomplete=\"off\" value=\"{name}\"></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-description\" data-i18n=\"products-description\">Description</label>\
        <textarea id=\"service-description\" name=\"description\" class=\"form-textarea\" rows=\"3\" data-i18n-placeholder=\"products-placeholder-service-description\">{description}</textarea></div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-billing-type\" data-i18n=\"products-billing-type\">Billing Type *</label>\
        <select id=\"service-billing-type\" name=\"billing_type\" class=\"form-select\" required onchange=\"window.updatePricingFields(this)\">\
        <option value=\"\" data-i18n=\"products-select-type\">Select type...</option>\
        <option value=\"hourly\"{sel_hourly} data-i18n=\"products-type-hourly\">Hourly Rate</option>\
        <option value=\"fixed\"{sel_fixed} data-i18n=\"products-type-fixed\">Fixed Price</option>\
        <option value=\"recurring\"{sel_recurring} data-i18n=\"products-type-recurring\">Recurring (Subscription)</option>\
        </select></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-category\" data-i18n=\"products-category\">Category</label>\
        <select id=\"service-category\" name=\"category\" class=\"form-select\">\
        <option value=\"consulting\"{cat_consulting} data-i18n=\"products-cat-consulting\">Consulting</option>\
        <option value=\"development\"{cat_development} data-i18n=\"products-cat-development\">Development</option>\
        <option value=\"training\"{cat_training} data-i18n=\"products-cat-training\">Training</option>\
        <option value=\"support\"{cat_support} data-i18n=\"products-cat-support\">Support</option>\
        <option value=\"maintenance\"{cat_maintenance} data-i18n=\"products-cat-maintenance\">Maintenance</option>\
        <option value=\"implementation\"{cat_implementation} data-i18n=\"products-cat-implementation\">Implementation</option>\
        <option value=\"other\"{cat_other} data-i18n=\"products-cat-other\">Other</option>\
        {extra_category}</select></div></div>\
        <div class=\"form-row\" id=\"pricing-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-price\" data-i18n=\"products-price\">Price *</label>\
        <input id=\"service-price\" type=\"number\" name=\"price\" class=\"form-input\" required data-i18n-placeholder=\"products-placeholder-price\" min=\"0\" step=\"0.01\" value=\"{price}\"></div>\
        <div class=\"form-group\" id=\"unit-group\"><label class=\"form-label\" for=\"service-unit\" data-i18n=\"products-unit\">Unit</label>\
        <select id=\"service-unit\" name=\"unit\" class=\"form-select\">\
        <option value=\"hour\"{unit_hour} data-i18n=\"products-unit-hour\">Per Hour</option>\
        <option value=\"day\"{unit_day} data-i18n=\"products-unit-day\">Per Day</option>\
        <option value=\"project\"{unit_project} data-i18n=\"products-unit-project\">Per Project</option>\
        <option value=\"month\"{unit_month} data-i18n=\"products-unit-month\">Per Month</option>\
        <option value=\"year\"{unit_year} data-i18n=\"products-unit-year\">Per Year</option>\
        {extra_unit}</select></div></div>\
        <div class=\"form-row\" id=\"recurring-options\" style=\"display: {recurring_display};\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-billing-cycle\" data-i18n=\"products-billing-cycle\">Billing Cycle</label>\
        <select id=\"service-billing-cycle\" name=\"billing_cycle\" class=\"form-select\">\
        <option value=\"monthly\"{cycle_monthly} data-i18n=\"products-cycle-monthly\">Monthly</option>\
        <option value=\"quarterly\"{cycle_quarterly} data-i18n=\"products-cycle-quarterly\">Quarterly</option>\
        <option value=\"annually\"{cycle_annually} data-i18n=\"products-cycle-annually\">Annually</option>\
        </select></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-trial-days\" data-i18n=\"products-trial-days\">Trial Period (days)</label>\
        <input id=\"service-trial-days\" type=\"number\" name=\"trial_days\" class=\"form-input\" data-i18n-placeholder=\"products-placeholder-trial-days\" min=\"0\" step=\"1\" value=\"{trial_days}\"></div></div>\
        <p class=\"form-hint\" id=\"recurring-note\" data-i18n=\"products-service-recurring-note\" style=\"display: {recurring_note_display};\">Recurring services are saved in the catalog only; no subscription billing is scheduled.</p>\
        <div class=\"form-row\" id=\"duration-row\" style=\"display: {duration_display};\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-min-hours\" data-i18n=\"products-min-hours\">Min. Hours</label>\
        <input id=\"service-min-hours\" type=\"number\" name=\"min_hours\" class=\"form-input\" data-i18n-placeholder=\"products-placeholder-min-hours\" min=\"0\" step=\"0.5\" value=\"{min_hours}\"></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-max-hours\" data-i18n=\"products-max-hours\">Max. Hours (estimate)</label>\
        <input id=\"service-max-hours\" type=\"number\" name=\"max_hours\" class=\"form-input\" data-i18n-placeholder=\"products-placeholder-max-hours\" min=\"0\" step=\"0.5\" value=\"{max_hours}\"></div></div>\
        <div class=\"form-row\">\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-status\" data-i18n=\"products-status\">Status</label>\
        <select id=\"service-status\" name=\"status\" class=\"form-select\">\
        <option value=\"active\"{status_active} data-i18n=\"products-status-active\">Active</option>\
        <option value=\"inactive\"{status_inactive} data-i18n=\"products-status-inactive\">Inactive</option>\
        </select></div>\
        <div class=\"form-group\"><label class=\"form-label\" for=\"service-taxable\" data-i18n=\"products-taxable\">Taxable</label>\
        <select id=\"service-taxable\" name=\"taxable\" class=\"form-select\">\
        <option value=\"yes\"{taxable_yes} data-i18n=\"common-yes\">Yes</option>\
        <option value=\"no\"{taxable_no} data-i18n=\"common-no\">No</option>\
        </select></div></div>\
        <div class=\"form-actions\">\
        <button type=\"button\" class=\"form-btn secondary\" onclick=\"closeProductsModal()\" data-i18n=\"common-cancel\">Cancel</button>\
        <button type=\"submit\" class=\"form-btn primary\" data-i18n=\"action-save\">Save</button>\
        </div></form>\
        <script>if (window.updatePricingFields) {{ var serviceEditForm = document.getElementById(\"service-form\"); if (serviceEditForm) window.updatePricingFields(serviceEditForm); }}</script>",
        id = html_escape(&id.to_string()),
        name = html_escape(&service.name),
        description = html_escape(service.description.as_deref().unwrap_or("")),
        price = html_escape(&price_str),
        sel_hourly = selected(service_type == "hourly"),
        sel_fixed = selected(service_type == "fixed"),
        sel_recurring = selected(service_type == "recurring"),
        cat_consulting = cat_sel("consulting"),
        cat_development = cat_sel("development"),
        cat_training = cat_sel("training"),
        cat_support = cat_sel("support"),
        cat_maintenance = cat_sel("maintenance"),
        cat_implementation = cat_sel("implementation"),
        cat_other = cat_sel("other"),
        extra_category = extra_category,
        unit_hour = unit_sel("hour"),
        unit_day = unit_sel("day"),
        unit_project = unit_sel("project"),
        unit_month = unit_sel("month"),
        unit_year = unit_sel("year"),
        extra_unit = extra_unit,
        recurring_display = recurring_display,
        duration_display = duration_display,
        recurring_note_display = recurring_note_display,
        cycle_monthly = selected(billing_cycle == "monthly" || billing_cycle.is_empty()),
        cycle_quarterly = selected(billing_cycle == "quarterly"),
        cycle_annually = selected(billing_cycle == "annually"),
        trial_days = html_escape(&trial_days),
        min_hours = html_escape(&min_hours),
        max_hours = html_escape(&max_hours),
        status_active = selected(service.is_active),
        status_inactive = selected(!service.is_active),
        taxable_yes = selected(is_taxable),
        taxable_no = selected(!is_taxable),
    ))
}
