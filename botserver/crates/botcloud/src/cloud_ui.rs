use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use chrono::Utc;
use serde::Deserialize;
use std::sync::Arc;

use crate::bot_create::render::escape_html;
use crate::domains::storefront_context::{
    load_storefront_catalog, normalize_public_handle, StorefrontOfferRecord, StorefrontProviderRecord,
};
use crate::SaasService;

#[path = "home_first_bot.rs"]
pub mod home_first_bot;

pub fn configure_cloud_ui_routes() -> Router<Arc<SaasService>> {
    Router::new()
        .route("/cloud/partials/sidebar.html", get(sidebar_partial))
        // Preserve the extensionless route used by older shell builds.
        .route("/cloud/partials/sidebar", get(sidebar_partial))
        // #4241 — the dashboard's Your Bots region loads this shell; it has no
        // personalized data, so the fragment proxy can serve it before the
        // authenticated bot list is fetched by the browser module.
        .route("/cloud/partials/home/bots", get(home_bots_partial))
        // #4235 — accessible Compare Standard / Stay on Free fragment.
        .route(
            "/cloud/partials/plans/standard/compare",
            get(standard_compare_partial),
        )
        // #4241 — public offer/template queries are anonymous read-only fragments.
        .route("/cloud/partials/offers", get(public_offers_partial))
        .route("/cloud/partials/public/offers", get(public_offers_partial))
        .route("/cloud/partials/templates", get(public_templates_partial))
        .route(
            "/cloud/partials/public/templates",
            get(public_templates_partial),
        )
        // #4241 — browser-bound signup status; the HttpOnly resume cookie is
        // verified before any status is returned.
        .route("/cloud/partials/signup/status", get(signup_status_partial))
        // #4225 — redacted ownership summary / reconciliation report fragment.
        .route(
            "/cloud/partials/admin/ownership-summary",
            get(crate::ownership_summary::ownership_summary_partial),
        )
        // #4224 — platform-superadmin organization search and provider list
        // fragments. Both re-check superadmin in the handler, including search.
        .route(
            "/cloud/partials/admin/eligible-organizations",
            get(crate::api::eligible_organizations_fragment),
        )
        .route(
            "/cloud/partials/admin/saas-providers",
            get(crate::api::saas_providers_fragment),
        )
}

// Mount only these fragments inside the Cloud JWT middleware. The other
// shell and storefront routes above have independent public access policies.
pub(crate) fn bot_creation_fragments() -> Router<Arc<SaasService>> {
    Router::new()
        // #4232 — Create bot sheet, HTMX adapter and status tile fragments.
        .route(
            "/cloud/partials/bots/new",
            get(crate::bot_create::fragment::bots_new_partial),
        )
        .route(
            "/cloud/partials/bots/create",
            post(crate::bot_create::fragment::bots_create_partial),
        )
        .route(
            "/cloud/partials/bots/status/:creation_id",
            get(crate::bot_create::fragment::bot_status_partial),
        )
        // #4237 — workspace migration status, job list and action fragments.
        .route(
            "/cloud/partials/migrations/status/:org_id/:workspace_id/:job_id",
            get(crate::workspace_migration::fragment::migration_status_fragment),
        )
        .route(
            "/cloud/partials/migrations/list/:org_id/:workspace_id",
            get(crate::workspace_migration::fragment::migration_list_fragment),
        )
        .route(
            "/cloud/partials/migrations/action",
            post(crate::workspace_migration::fragment::migration_action_fragment),
        )
}

fn html_response(status: StatusCode, html: String) -> Response {
    let mut response = (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        html,
    )
        .into_response();
    *response.status_mut() = status;
    response
}

async fn sidebar_partial() -> Response {
    let html = include_str!("../../../../botui/ui/cloud/partials/sidebar.html");
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
}

async fn home_bots_partial() -> Response {
    home_first_bot::partial_response()
}

/// `GET /cloud/partials/plans/standard/compare` — anonymous comparison shell
/// for Standard (the public label of the persisted `shared` tier). It only
/// reads the product catalog; it never starts a trial, subscription or charge.
async fn standard_compare_partial() -> Response {
    let config = botbilling::default_product_config();
    let free = config.plans.get("free");
    let shared = config.plans.get("shared");
    fn limit_text(value: Option<u64>, suffix: &str) -> String {
        match value {
            Some(v) => format!("{v}{suffix}"),
            None => "Unlimited".to_string(),
        }
    }
    let mut rows = String::new();
    let metrics: [(&str, Option<Option<u64>>, Option<Option<u64>>); 5] = [
        (
            "Bots",
            free.map(|p| p.limits.bots.value()),
            shared.map(|p| p.limits.bots.value()),
        ),
        (
            "Storage",
            free.map(|p| p.limits.storage_mb.value()),
            shared.map(|p| p.limits.storage_mb.value()),
        ),
        (
            "Users",
            free.map(|p| p.limits.users.value()),
            shared.map(|p| p.limits.users.value()),
        ),
        (
            "Messages / day",
            free.map(|p| p.limits.messages_per_day.value()),
            shared.map(|p| p.limits.messages_per_day.value()),
        ),
        (
            "LLM tokens / day",
            free.map(|p| p.limits.llm_tokens_per_day.value()),
            shared.map(|p| p.limits.llm_tokens_per_day.value()),
        ),
    ];
    for (label, current, target) in metrics {
        let current_text = current
            .map(|v| limit_text(v, if label == "Storage" { " MB" } else { "" }))
            .unwrap_or_else(|| "Unknown".to_string());
        let target_text = target
            .map(|v| limit_text(v, if label == "Storage" { " MB" } else { "" }))
            .unwrap_or_else(|| "Unknown".to_string());
        rows.push_str(&format!(
            "<tr><th scope=\"row\">{label}</th><td>{current_text}</td><td>{target_text}</td></tr>"
        ));
    }
    let html = format!(
        "<aside class=\"plan-review-panel\" data-plan-compare-fragment=\"true\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"plan-review-title\">\
         <h2 id=\"plan-review-title\" data-i18n=\"cloud-compare-standard\">Compare Standard</h2>\
         <p role=\"status\" aria-live=\"polite\" data-plan-review-status data-i18n=\"cloud-plan-review-guest\">Sign in to check eligibility and upgrade in place.</p>\
         <table class=\"plan-compare-table\"><thead><tr><th scope=\"col\">Feature</th><th scope=\"col\">Free</th><th scope=\"col\">Standard</th></tr></thead><tbody>{rows}</tbody></table>\
         <div class=\"plan-review-actions\">\
           <a href=\"/dashboard\" class=\"btn-secondary\" data-i18n=\"cloud-stay-free\">Stay on Free</a>\
         </div>\
         <p class=\"plan-review-note\" data-i18n=\"cloud-plan-review-no-subscription\">No matching subscription was found; no plan change was made.</p>\
         </aside>"
    );
    html_response(StatusCode::OK, html)
}

#[derive(Debug, Deserialize, Default)]
pub struct PublicOffersQuery {
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub locale: Option<String>,
}

fn render_offer_option(
    provider: &StorefrontProviderRecord,
    offer: &StorefrontOfferRecord,
    selected: bool,
) -> String {
    let handle = escape_html(&offer.handle);
    let provider_handle = escape_html(&provider.handle);
    let display_name = escape_html(&offer.display_name);
    let currency = escape_html(&offer.currency.trim().to_ascii_uppercase());
    let period = escape_html(
        &offer
            .normalized_period()
            .unwrap_or_else(|_| "monthly".to_string()),
    );
    let formatted = botbilling::commerce::format_minor(offer.price_cents, &offer.currency)
        .unwrap_or_else(|_| "—".to_string());
    let (amount, currency_label) = match formatted.rsplit_once(' ') {
        Some((amount, code)) => (escape_html(amount), escape_html(code)),
        None => (escape_html(&formatted), currency.clone()),
    };
    format!(
        "<label class=\"signup-offer-option\" data-offer=\"{handle}\">\
         <input type=\"radio\" name=\"offer\" value=\"{handle}\"{checked} \
           data-provider=\"{provider_handle}\" data-offer-handle=\"{handle}\" \
           data-offer-revision=\"{revision}\" data-price-cents=\"{price_cents}\" \
           data-currency=\"{currency}\" data-billing-period=\"{period}\">\
         <span class=\"plan-option-name\">{display_name}</span>\
         <span class=\"plan-option-price\">{currency_label} {amount}/{period}</span>\
         </label>",
        checked = if selected { " checked" } else { "" },
        revision = offer.revision,
        price_cents = offer.price_cents,
    )
}

fn render_provider_offers(
    provider: &StorefrontProviderRecord,
    offers: &[&StorefrontOfferRecord],
    requested_offer: Option<&str>,
) -> String {
    let handle = escape_html(&provider.handle);
    let trading_name = escape_html(&provider.trading_name);
    let mut options = String::new();
    let matched = requested_offer.and_then(|requested| {
        offers
            .iter()
            .find(|offer| offer.handle.eq_ignore_ascii_case(requested))
            .map(|offer| offer.handle.as_str())
    });
    let unavailable = requested_offer.is_some() && matched.is_none();
    for (index, offer) in offers.iter().enumerate() {
        let selected = match matched {
            Some(handle) => offer.handle.eq_ignore_ascii_case(handle),
            None => requested_offer.is_none() && index == 0,
        };
        options.push_str(&render_offer_option(provider, offer, selected));
    }
    let notice = if unavailable {
        format!(
            "<p role=\"status\" aria-live=\"polite\" data-offer-unavailable=\"true\" \
             data-i18n=\"signup-review-offer-unavailable\">\
             This offer is no longer available in {trading_name}. Choose another offer.</p>"
        )
    } else if offers.is_empty() {
        format!(
            "<p role=\"status\" aria-live=\"polite\" data-offer-unavailable=\"true\" \
             data-i18n=\"signup-review-offer-unavailable\">\
             No offers are available in {trading_name} right now. Choose another seller.</p>"
        )
    } else {
        String::new()
    };
    format!(
        "<section class=\"host-offers\" data-provider=\"{handle}\" aria-label=\"{trading_name}\">\
         <h3>{trading_name}</h3>{notice}<div class=\"host-offer-options\">{options}</div></section>"
    )
}

/// `GET /cloud/partials/public/offers?provider=<handle>&offer=<handle>` and
/// `/cloud/partials/offers` — anonymous public offer projection. Unknown or
/// retired offers return a validation fragment inside the same seller and
/// never fall back to another provider.
pub async fn public_offers_partial(
    State(service): State<Arc<SaasService>>,
    Query(query): Query<PublicOffersQuery>,
) -> Response {
    let mut conn = match service.pool().get() {
        Ok(conn) => conn,
        Err(error) => {
            tracing::error!("public offers fragment pool: {error}");
            return html_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "<p role=\"alert\" data-i18n=\"cloud-fragment-failed\">\
                 This section could not be loaded. Try again.</p>\
                 <button type=\"button\" hx-get=\"/cloud/partials/public/offers\" \
                 hx-target=\"closest section\" data-i18n=\"cloud-retry-load\">Retry</button>"
                    .to_string(),
            );
        }
    };
    let catalog = match load_storefront_catalog(
        &mut conn,
        botbilling::commercial::local_installation_id(),
    ) {
        Ok(catalog) => catalog,
        Err(error) => {
            tracing::error!("public offers fragment catalog: {}", error.message);
            return html_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "<p role=\"alert\" data-i18n=\"cloud-fragment-failed\">\
                 This section could not be loaded. Try again.</p>"
                    .to_string(),
            );
        }
    };
    let requested_offer = query
        .offer
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());

    if let Some(raw_provider) = query
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let normalized = match normalize_public_handle(raw_provider) {
            Ok(handle) => handle,
            Err(_) => {
                return html_response(
                    StatusCode::OK,
                    "<section class=\"host-offers\" role=\"status\" aria-live=\"polite\" \
                     data-provider-unavailable=\"true\">\
                     <p role=\"alert\" data-i18n=\"signup-review-offer-unavailable\">\
                     That seller is not available. Choose another seller.</p></section>"
                        .to_string(),
                );
            }
        };
        let Some(provider) = catalog.provider_by_handle(&normalized) else {
            return html_response(
                StatusCode::OK,
                "<section class=\"host-offers\" role=\"status\" aria-live=\"polite\" \
                 data-provider-unavailable=\"true\">\
                 <p role=\"alert\" data-i18n=\"signup-review-offer-unavailable\">\
                 That seller is not available. Choose another seller.</p></section>"
                    .to_string(),
            );
        };
        if !provider.is_public() {
            return html_response(
                StatusCode::OK,
                "<section class=\"host-offers\" role=\"status\" aria-live=\"polite\" \
                 data-provider-unavailable=\"true\">\
                 <p role=\"alert\" data-i18n=\"signup-review-offer-unavailable\">\
                 That seller is not available. Choose another seller.</p></section>"
                    .to_string(),
            );
        }
        let offers = catalog.offers_for(provider.id);
        let html = format!(
            "<div class=\"host-offers-region\" data-public-offers>\
             <input type=\"hidden\" name=\"provider\" value=\"{}\">{}</div>",
            escape_html(&provider.handle),
            render_provider_offers(provider, &offers, requested_offer),
        );
        return html_response(StatusCode::OK, html);
    }

    let mut public_providers: Vec<&StorefrontProviderRecord> =
        catalog.providers.iter().filter(|p| p.is_public()).collect();
    public_providers.sort_by(|a, b| {
        a.trading_name
            .to_ascii_lowercase()
            .cmp(&b.trading_name.to_ascii_lowercase())
            .then_with(|| a.handle.cmp(&b.handle))
    });
    if public_providers.is_empty() {
        return html_response(
            StatusCode::OK,
            "<section class=\"host-offers\" role=\"status\" aria-live=\"polite\" \
             data-public-offers data-empty=\"true\">\
             <p data-i18n=\"signup-review-change-offer\">Choose a host and offer to continue.</p>\
             </section>"
                .to_string(),
        );
    }
    let mut sections = String::new();
    for provider in public_providers {
        let offers = catalog.offers_for(provider.id);
        sections.push_str(&render_provider_offers(provider, &offers, requested_offer));
    }
    html_response(
        StatusCode::OK,
        format!("<div class=\"host-offers-region\" data-public-offers>{sections}</div>"),
    )
}

#[derive(Debug, Deserialize, Default)]
pub struct PublicTemplatesQuery {
    pub q: Option<String>,
    pub locale: Option<String>,
}

/// `GET /cloud/partials/public/templates?q=` and `/cloud/partials/templates` —
/// anonymous searchable starter-template list from the configured local
/// templates directory.
pub async fn public_templates_partial(
    State(service): State<Arc<SaasService>>,
    Query(query): Query<PublicTemplatesQuery>,
) -> Response {
    let needle = query
        .q
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let templates: Vec<_> = crate::bot_create::placement::discover_templates(
        &service.config.templates_dir,
    )
    .into_iter()
    .filter(|template| {
        needle.is_empty()
            || template.id.to_lowercase().contains(&needle)
            || template.label.to_lowercase().contains(&needle)
    })
    .collect();
    if templates.is_empty() {
        return html_response(
            StatusCode::OK,
            "<section class=\"signup-options\" data-public-templates=\"true\" \
             data-template-count=\"0\">\
             <p role=\"status\" aria-live=\"polite\" data-i18n=\"signup-review-template-none\">\
             No templates match your search.</p></section>"
                .to_string(),
        );
    }
    let mut options = String::new();
    for (index, template) in templates.iter().enumerate() {
        let id = escape_html(&template.id);
        let label = escape_html(&template.label);
        let input_id = format!("signup-template-{index}");
        let selected = if template.recommended { " checked" } else { "" };
        options.push_str(&format!(
            "<label for=\"{input_id}\" data-template-id=\"{id}\">\
             <input id=\"{input_id}\" type=\"radio\" name=\"template\" value=\"{id}\"{selected}>\
             <span class=\"plan-option-name\">{label}</span>\
             {recommended}</label>",
            recommended = if template.recommended {
                "<span class=\"plan-option-desc\" data-i18n=\"signup-review-recommended\">Recommended</span>"
            } else {
                ""
            },
        ));
    }
    let html = format!(
        "<section class=\"signup-options\" data-public-templates=\"true\" \
         data-template-count=\"{count}\">\
         <div id=\"template-results\" class=\"signup-template-results\" role=\"group\">\
         {options}</div>\
         <p role=\"status\" aria-live=\"polite\" data-i18n=\"signup-review-template-count\">\
         {count} templates</p></section>",
        count = templates.len(),
    );
    html_response(StatusCode::OK, html)
}

fn resume_cookie(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        if let Ok(raw) = value.to_str() {
            if let Some(token) =
                crate::resume::cookie_value(raw, crate::resume::SIGNUP_RESUME_COOKIE)
            {
                return Some(token);
            }
        }
    }
    None
}

/// `GET /cloud/partials/signup/status` — browser-bound signup progress. Only
/// the HttpOnly `gb-signup-resume` cookie authorizes the response; no email,
/// token or internal identifier is rendered back into the fragment.
pub async fn signup_status_partial(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Response {
    let Some(token) = resume_cookie(&headers) else {
        return html_response(
            StatusCode::UNAUTHORIZED,
            "<p role=\"alert\" data-signup-session=\"required\" \
             data-i18n=\"cloud-session-expired\">Sign in or start a signup to continue.</p>"
                .to_string(),
        );
    };
    let mut conn = match service.pool().get() {
        Ok(conn) => conn,
        Err(error) => {
            tracing::error!("signup status fragment pool: {error}");
            return html_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "<p role=\"alert\" data-i18n=\"cloud-fragment-failed\">\
                 This section could not be loaded. Try again.</p>"
                    .to_string(),
            );
        }
    };
    let hash = crate::resume::hash_resume_token(&token);
    let attempt = match crate::resume::load_attempt_by_resume_hash(&mut conn, &hash) {
        Ok(Some(attempt)) => attempt,
        Ok(None) => {
            return html_response(
                StatusCode::UNAUTHORIZED,
                "<p role=\"alert\" data-signup-session=\"invalid\" \
                 data-i18n=\"cloud-session-expired\">Sign in or start a signup to continue.</p>"
                    .to_string(),
            );
        }
        Err(error) => {
            tracing::error!("signup status fragment lookup: {error}");
            return html_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "<p role=\"alert\" data-i18n=\"cloud-fragment-failed\">\
                 This section could not be loaded. Try again.</p>"
                    .to_string(),
            );
        }
    };
    let body = crate::resume::public_response_body(&attempt, Utc::now());
    let state = escape_html(body.get("state").and_then(|v| v.as_str()).unwrap_or(""));
    let next_action = escape_html(body.get("next_action").and_then(|v| v.as_str()).unwrap_or(""));
    let setup_stage = escape_html(body.get("setup_stage").and_then(|v| v.as_str()).unwrap_or(""));
    let support_reference =
        escape_html(body.get("support_reference").and_then(|v| v.as_str()).unwrap_or(""));
    let last_error =
        escape_html(body.get("last_safe_error").and_then(|v| v.as_str()).unwrap_or(""));
    let verify = body.get("verification_required").and_then(|v| v.as_bool()).unwrap_or(false);
    let ready = body.get("ready").and_then(|v| v.as_bool()).unwrap_or(false);
    let retry = body.get("can_retry").and_then(|v| v.as_bool()).unwrap_or(false);
    let resend = body.get("can_resend").and_then(|v| v.as_bool()).unwrap_or(false);
    let start_over = body.get("can_start_over").and_then(|v| v.as_bool()).unwrap_or(false);
    let reference = if support_reference.is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"signup-status-reference\">Support reference: {support_reference}</p>"
        )
    };
    let error = if last_error.is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"signup-status-error\" role=\"alert\">Code: {last_error}</p>"
        )
    };
    let html = format!(
        "<section class=\"signup-status\" role=\"status\" aria-live=\"polite\" \
         data-signup-status data-signup-state=\"{state}\" data-next-action=\"{next_action}\" \
         data-setup-stage=\"{setup_stage}\" data-verification-required=\"{verify}\" \
         data-ready=\"{ready}\" data-can-retry=\"{retry}\" data-can-resend=\"{resend}\" \
         data-can-start-over=\"{start_over}\">\
         <p data-i18n=\"cloud-refresh-status\">{state}</p>{reference}{error}</section>",
        verify = verify,
        ready = ready,
        retry = retry,
        resend = resend,
        start_over = start_over,
    );
    html_response(StatusCode::OK, html)
}
