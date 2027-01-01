use axum::{extract::{Path, Query, State}, http::{HeaderMap, StatusCode}, middleware, routing::{get, post, put, delete}, Json, Router};
use axum::response::{IntoResponse, Response};
use axum::body::Body;
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::{ExpressionMethods, RunQueryDsl};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(QueryableByName, Debug)]
struct OrgRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

#[derive(QueryableByName, Debug)]
struct BranchIdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

use crate::{integration, notifier, CalculatorPayload, SaasConfig, SaasService};

/// JWT authentication middleware for cloud API routes.
/// Validates Bearer token or the HttpOnly `gb-access-token` session cookie on
/// all routes except `/api/cloud/auth/*`. Cookie-authenticated writes are
/// already guarded by the global CSRF double-submit middleware.
async fn cloud_jwt_middleware(
    axum::Extension(jwt_secret): axum::Extension<String>,
    mut request: axum::http::Request<Body>,
    next: middleware::Next,
) -> Response {
    let path = request.uri().path().to_string();

    // Skip auth for public endpoints
    if path.starts_with("/api/cloud/auth/")
        || path.starts_with("/api/domains/resolve")
        || path.starts_with("/api/domains/tls-ask")
        || path == "/api/cloud/tenant/settings/oauth/google/callback"
    {
        return next.run(request).await;
    }

    // #4227 — anonymous signup selection: writes only an opaque,
    // browser-flow-bound selection row and HttpOnly cookies; no account,
    // customer, invoice or auth state is created here.
    if request.method() == "POST"
        && (path == "/api/cloud/storefront/context"
            || path == "/api/cloud/storefront/context/clear")
    {
        return next.run(request).await;
    }

    // Public GET endpoints for anonymous product/plan/seller browsing
    if request.method() == "GET"
        && ((path == "/api/cloud/store" || path.starts_with("/api/cloud/store/"))
            || path.starts_with("/api/cloud/plans")
            || path.starts_with("/api/cloud/offers")
            || path.starts_with("/api/cloud/llm-providers")
            || path.starts_with("/api/cloud/ai/offers")
            || path == "/api/cloud/storefront/providers"
            || path == "/api/cloud/storefront/offers"
            || path == "/api/cloud/storefront/resolve"
            || path == "/api/cloud/storefront/context"
            || path == "/api/cloud/storefront/handoff"
            || path.starts_with("/api/products/")
            || path.starts_with("/api/catalog/"))
        {
            return next.run(request).await;
        }

    let extracted = bearer_or_cookie_token(request.headers());

    match extracted {
        Some((token, from_cookie)) => {
            let token = if from_cookie && token.split('.').count() != 3 {
                let Some(user) = request
                    .extensions()
                    .get::<botsecurity_auth::auth_api::types::AuthenticatedUser>()
                else {
                    let err = serde_json::json!({"error": "Invalid token format"});
                    return (StatusCode::UNAUTHORIZED, Json(err)).into_response();
                };
                if !user.is_authenticated()
                    || user.metadata.get("credential").map(String::as_str) == Some("api_key")
                {
                    let err = serde_json::json!({"error": "Invalid token format"});
                    return (StatusCode::UNAUTHORIZED, Json(err)).into_response();
                }
                match bridge_token_for_session(user, &jwt_secret) {
                    Ok(bridged) => bridged,
                    Err(reason) => {
                        tracing::error!("cloud session bridge failed: {reason}");
                        let err = serde_json::json!({"error": "Session token could not be verified"});
                        return (StatusCode::UNAUTHORIZED, Json(err)).into_response();
                    }
                }
            } else {
                token
            };
            let parts: Vec<&str> = token.split('.').collect();
            if parts.len() != 3 {
                let err = serde_json::json!({"error": "Invalid token format"});
                return (StatusCode::UNAUTHORIZED, Json(err)).into_response();
            }
            let (header_b64, sig_b64) = (parts[0], parts[2]);
            let message = format!("{}.{}", header_b64, parts[1]);
            let expected_sig = jwt_sign_inner(&message, jwt_secret.as_bytes());
            // #3624 — the signature is an HMAC over the token, so a `!=`
            // comparison would let a remote caller recover it byte by byte
            // from response timing. An empty HMAC means the crypto backend
            // failed, so fail closed instead of matching an empty signature.
            if expected_sig.is_empty()
                || !botsecurity::constant_time::eq_str(sig_b64, &expected_sig)
            {
                let err = serde_json::json!({"error": "Invalid token signature"});
                return (StatusCode::UNAUTHORIZED, Json(err)).into_response();
            }

            // #2631 — a valid signature alone is not enough: expired and
            // logged-out tokens must be rejected on every request. The single
            // verifier enforces exp and exposes the signed jti for the shared
            // blacklist lookup (same store logout writes to).
            let verified = match botsecurity::botsecurity_core::verified_jwt::verify_hs256_jwt(
                &token,
                &jwt_secret,
            ) {
                Ok(verified) => verified,
                Err(reason) => {
                    tracing::warn!("cloud JWT rejected: {reason}");
                    let err = serde_json::json!({"error": "Invalid or expired token"});
                    return (StatusCode::UNAUTHORIZED, Json(err)).into_response();
                }
            };
            if let Some(jti) = verified.jti.as_deref() {
                if botsecurity_auth::jwt::revocation::global_blacklist()
                    .contains(jti)
                    .await
                {
                    let err = serde_json::json!({"error": "Token has been revoked"});
                    return (StatusCode::UNAUTHORIZED, Json(err)).into_response();
                }
            }
            if from_cookie {
                match format!("Bearer {token}").parse::<axum::http::HeaderValue>() {
                    Ok(value) => {
                        request.headers_mut().insert("authorization", value);
                    }
                    Err(_) => {
                        let err = serde_json::json!({"error": "Invalid token format"});
                        return (StatusCode::UNAUTHORIZED, Json(err)).into_response();
                    }
                }
            }
            next.run(request).await
        }
        None => {
            let err = serde_json::json!({"error": "Missing Authorization header"});
            (StatusCode::UNAUTHORIZED, Json(err)).into_response()
        }
    }
}

// #1370 — this module used to be a single 3646-line file. It is split by
// responsibility: api_types (JWT + payloads), helpers (validation and user
// provisioning), signup, login/login_helpers, jwt_api, orgs, workspaces_api,
// resources, branches, catalog, billing_api, llm_api, byok. Handlers were
// private before the split, so they are re-exported at crate visibility.
mod api_tests;
mod api_types;
mod auth_providers;
mod auth_providers_common;
mod auth_providers_lifecycle;
mod cloud_cookie_auth;
pub(crate) use cloud_cookie_auth::{bearer_or_cookie_token, bridge_token_for_session};
mod billing_api;
mod bot_create_api;
mod branches;
mod byok;
mod catalog;
mod checkout;
mod checkout_order_binding;
pub(crate) mod checkout_binding;
pub(crate) mod checkout_settlement;
mod checkout_success;
mod commercial_records;
mod helpers;
#[cfg(test)]
mod helpers_tests;
mod jwt_api;
#[cfg(test)]
mod jwt_api_tests;
mod llm_api;
mod llm_usage;
mod login;
mod login_helpers;
mod login_identity;
mod oidc_callback;
mod oidc_login;
mod orgs;
mod private_cloud_deployment_api;
mod quote_api;
pub(crate) mod quote_checkout;
mod quote_request_api;
mod resources;
mod saas_provider_admin_actions;
mod saas_provider_admin_fragments;
#[cfg(test)]
mod saas_provider_admin_tests;
mod saas_provider_db;
mod saas_provider_offer_db;
mod saas_provider_offer_policy;
mod saas_provider_offers;
mod saas_provider_projection;
mod saas_provider_updates;
mod saas_reconciliation_api;
mod saas_providers;
mod signup;
mod signup_resume;
mod workspaces_api;

pub use api_types::*;
pub(crate) use auth_providers::*;
pub(crate) use auth_providers_lifecycle::*;
pub use billing_api::*;
pub use branches::*;
pub use jwt_api::*;
pub use workspaces_api::*;
pub(crate) use byok::*;
pub(crate) use bot_create_api::*;
pub(crate) use catalog::*;
pub(crate) use checkout::*;
pub(crate) use checkout_success::*;
pub(crate) use helpers::*;
pub(crate) use llm_api::*;
pub(crate) use llm_usage::*;
pub(crate) use login::*;
pub(crate) use login_helpers::*;
pub(crate) use login_identity::*;
pub(crate) use orgs::*;
pub(crate) use quote_api::*;
pub(crate) use resources::*;
pub(crate) use saas_provider_admin_actions::*;
pub(crate) use saas_provider_admin_fragments::*;
pub(crate) use saas_provider_offers::*;
pub(crate) use saas_provider_updates::*;
pub(crate) use saas_providers::*;
pub(crate) use signup::*;
pub fn configure_cloud_api_routes(config: SaasConfig) -> Router<Arc<SaasService>> {
    let jwt_secret = config.jwt_secret.clone();
    Router::new()
        .merge(crate::cloud_ui::bot_creation_fragments())
        // Auth
        .route("/api/cloud/auth/login", post(handle_login))
        .route("/api/cloud/auth/signup", post(handle_signup))
        .route("/api/cloud/auth/providers", get(discover_auth_providers))
        // #4593 — Google/Microsoft OIDC login start and verified callback.
        .route("/api/cloud/auth/oauth/:provider/start", get(oidc_login::handle_oidc_start))
        .route("/api/cloud/auth/oauth/:provider/callback", get(oidc_login::handle_oidc_callback))
        // Checkout / Plans
        .route("/api/cloud/checkout", post(handle_checkout))
        .route("/api/cloud/checkout/success", get(checkout_success))
        .route("/api/cloud/quotes", post(create_quote))
        .route("/api/cloud/quotes/:quote_id", get(get_quote))
        .route("/api/cloud/quotes/:quote_id/confirm", post(confirm_quote))
        .route("/api/cloud/plans", get(list_plans))
        .route("/api/cloud/plans/:plan_id", get(get_plan_detail))
        // Durable platform LLM usage/allowance (#4647)
        .route("/api/cloud/llm/usage", get(get_llm_usage))
        // Organizations
        .route("/api/cloud/organizations", get(list_organizations).post(create_organization))
        .route("/api/cloud/organizations/:org_id", get(get_organization).put(update_organization).delete(delete_organization))
        .route("/api/cloud/organizations/:org_id/billing", get(org_billing_portal))
        // Branches per organization
        .route("/api/cloud/organizations/:org_id/branches", get(list_branches).post(create_branch_handler))
        .route("/api/cloud/organizations/:org_id/branches/:branch_id", put(update_branch_handler).delete(delete_branch_handler))
        // Workspaces per organization
        .route("/api/cloud/organizations/:org_id/workspaces", get(list_workspaces).post(create_workspace))
        .route("/api/cloud/organizations/:org_id/workspaces/:ws_id", put(update_workspace).delete(delete_workspace))
        // Resources per workspace
        .route("/api/cloud/organizations/:org_id/workspaces/:ws_id/resources", get(list_workspace_resources).post(assign_resource))
        .route("/api/cloud/organizations/:org_id/workspaces/:ws_id/resources/:res_id", delete(remove_resource))
        // Private Cloud migrations per workspace (#4237)
        .route(
            "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations",
            get(crate::workspace_migration::api::list_migrations)
                .post(crate::workspace_migration::api::plan_migration),
        )
        .route(
            "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id",
            get(crate::workspace_migration::api::get_migration),
        )
        .route(
            "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id/action",
            post(crate::workspace_migration::api::migration_action),
        )
        .route(
            "/api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id/audit",
            get(crate::workspace_migration::api::migration_audit),
        )
        // Private Cloud quote requests and deployments (#4236)
        .route(
            "/api/cloud/organizations/:org_id/private-cloud/context",
            get(quote_request_api::delivery_context),
        )
        .route(
            "/api/cloud/organizations/:org_id/private-cloud/billing-quotes",
            get(quote_request_api::list_delivery_billing_quotes),
        )
        .route(
            "/api/cloud/organizations/:org_id/private-cloud/quote-requests",
            get(quote_request_api::list_quote_requests).post(quote_request_api::submit_quote_request),
        )
        .route(
            "/api/cloud/organizations/:org_id/private-cloud/quote-requests/:request_id",
            get(quote_request_api::get_quote_request),
        )
        .route(
            "/api/cloud/organizations/:org_id/private-cloud/quote-requests/:request_id/transition",
            post(quote_request_api::transition_quote_request),
        )
        .route(
            "/api/cloud/organizations/:org_id/private-cloud/deployments",
            get(private_cloud_deployment_api::list_deployments)
                .post(private_cloud_deployment_api::create_deployment),
        )
        .route(
            "/api/cloud/organizations/:org_id/private-cloud/deployments/:deployment_id",
            get(private_cloud_deployment_api::get_deployment),
        )
        .route(
            "/api/cloud/organizations/:org_id/private-cloud/deployments/:deployment_id/transition",
            post(private_cloud_deployment_api::transition_deployment),
        )
        // Services (purchased add-ons) and additional bot creation (#4232)
        .route("/api/cloud/bots", get(list_bots).post(create_bot_json))
        .route("/api/cloud/bots/create-context", get(get_bot_create_context))
        .route("/api/cloud/bots/creations", get(list_bot_creations))
        .route("/api/cloud/bots/creations/:creation_id", get(get_bot_creation))
        .route("/api/cloud/services", get(list_services))
        // #4235 — authenticated subscription snapshot alias used by the
        // Cloud/Settings in-place Standard comparison flow.
        .route("/api/cloud/subscriptions", get(list_services))
        .route("/api/cloud/services/:id/cancel", post(cancel_service))
        // Invoices
        .route("/api/cloud/invoices", get(list_invoices))
        // Vouchers
        .route("/api/cloud/vouchers", post(crate::vouchers::create_voucher).get(crate::vouchers::list_vouchers))
        .route("/api/cloud/vouchers/redeem", post(crate::vouchers::redeem_voucher))
        .route("/api/cloud/vouchers/my", get(crate::vouchers::get_my_redemptions))
        // Payment cards (Stripe SetupIntent / hosted Checkout setup mode)
        .route("/api/cloud/payment-cards", get(crate::payment_cards::list_payment_cards))
        .route("/api/cloud/payment-cards/setup", post(crate::payment_cards::create_payment_card_setup))
        .route("/api/cloud/payment-cards/setup-intent", post(crate::payment_cards::create_payment_card_setup_intent))
        .route("/api/cloud/payment-cards/:pm_id/default", post(crate::payment_cards::set_default_payment_card))
        .route("/api/cloud/payment-cards/:pm_id", delete(crate::payment_cards::delete_payment_card))
        // Store items
        .route("/api/cloud/store", get(list_store_items))
        .route("/api/cloud/store/purchase", post(handle_store_purchase))
        .route("/api/cloud/billing-portal", get(billing_portal))
        // Profile
        .route("/api/cloud/profile", get(get_profile).post(update_profile).put(update_profile))
        // Top-up (Special Offers)
        .route("/api/cloud/topup", post(handle_topup))
        // App Store Publishing Consultancy
        .route("/api/cloud/appstore/purchase", post(handle_appstore_purchase))
        // Offers (combo bundles)
        .route("/api/cloud/offers", get(list_offers))
        // LLM Providers catalog
        .route("/api/cloud/llm-providers", get(list_llm_providers))
        // Provider-sold AI subscriptions (#4240)
        .route("/api/cloud/ai/offers", get(crate::ai_subscription::api::handle_list_public_offers).post(crate::ai_subscription::api::handle_publish_offer))
        .route("/api/cloud/ai/packs", post(crate::ai_subscription::api::handle_create_pack))
        .route("/api/cloud/ai/quotes", post(crate::ai_subscription::api::handle_create_quote))
        .route("/api/cloud/ai/subscriptions", post(crate::ai_subscription::api::handle_create_subscription))
        .route("/api/cloud/ai/subscriptions/mine", get(crate::ai_subscription::api::handle_my_subscriptions))
        .route("/api/cloud/ai/subscriptions/:id/overage-consent", post(crate::ai_subscription::api::handle_set_overage_consent))
        .route("/api/cloud/ai/subscriptions/:id/usage", get(crate::ai_subscription::api::handle_usage_visibility))
        .route("/api/cloud/ai/usage/reserve", post(crate::ai_subscription::api::handle_reserve_usage))
        .route("/api/cloud/ai/usage/settle", post(crate::ai_subscription::api::handle_settle_usage))
        .route("/api/cloud/ai/usage/release", post(crate::ai_subscription::api::handle_release_usage))
        .route("/api/cloud/ai/topups/verify", post(crate::ai_subscription::api::handle_verified_topup))
        .route("/api/cloud/ai/adjustments", post(crate::ai_subscription::api::handle_credit_adjustment))
        .route("/api/cloud/ai/provider/usage", get(crate::ai_subscription::api::handle_provider_usage))
        // BYOK (Bring Your Own Key) — encrypted server-side storage
        .route("/api/cloud/tenant/settings/byok", post(handle_save_byok))
        .route("/api/cloud/tenant/settings/llm-status", get(handle_byok_status))
        .route("/api/cloud/tenant/settings/oauth/:provider/start", get(handle_oauth_start))
        .route("/api/cloud/tenant/settings/oauth/google/callback", get(handle_google_oauth_callback))
        // Admin
        .route("/api/cloud/admin/server-capacity", get(get_server_capacity))
        .route("/api/cloud/admin/auth-providers", get(list_auth_providers))
        .route(
            "/api/cloud/admin/auth-providers/:provider",
            get(get_auth_provider)
                .put(upsert_auth_provider)
                .post(upsert_auth_provider),
        )
        .route(
            "/api/cloud/admin/auth-providers/:provider/enable",
            post(enable_auth_provider),
        )
        .route(
            "/api/cloud/admin/auth-providers/:provider/disable",
            post(disable_auth_provider),
        )
        .route(
            "/api/cloud/admin/auth-providers/:provider/secret",
            post(rotate_auth_provider_secret).put(rotate_auth_provider_secret),
        )
        .route(
            "/api/cloud/admin/auth-providers/:provider/secret/rotate",
            post(rotate_auth_provider_secret),
        )
        .route(
            "/api/cloud/admin/auth-providers/:provider/test",
            post(test_auth_provider),
        )
        .route("/api/cloud/admin/saas-providers", get(list_saas_providers).post(create_saas_provider))
        .route("/api/cloud/admin/saas-providers/search", get(search_saas_providers))
        .route("/api/cloud/admin/saas-providers/eligible-organizations", get(eligible_saas_provider_organizations))
        .route("/api/cloud/admin/saas-providers/:provider_id", get(get_saas_provider).put(update_saas_provider))
        .route("/api/cloud/admin/saas-providers/:provider_id/transfer", post(transfer_saas_provider))
        .route("/api/cloud/admin/saas-providers/:provider_id/impact", get(preview_saas_provider_impact))
        .route("/api/cloud/admin/saas-providers/:provider_id/domains", post(upsert_saas_provider_domain))
        .route("/api/cloud/admin/saas-providers/:provider_id/grants", get(list_saas_provider_grants).post(grant_saas_provider_operator))
        .route("/api/cloud/admin/saas-providers/:provider_id/grants/:grant_id", delete(revoke_saas_provider_operator))
        // Commercial ownership scope surface (#4225)
        .route("/api/cloud/commercial/records/:record_type", get(commercial_records::list_commercial_records))
        .route("/api/cloud/commercial/records/:record_type/count", get(commercial_records::count_commercial_records))
        .route("/api/cloud/commercial/records/:record_type/search", get(commercial_records::search_commercial_records))
        .route("/api/cloud/commercial/records/:record_type/export", get(commercial_records::export_commercial_records))
        .route("/api/cloud/commercial/records/:record_type/bulk-archive", post(commercial_records::bulk_archive_commercial_records))
        .route("/api/cloud/commercial/records/:record_type/jobs", post(commercial_records::enqueue_commercial_job))
        .route("/api/cloud/commercial/records/:record_type/events", post(commercial_records::publish_commercial_event))
        .route("/api/cloud/commercial/records/:record_type/notifications", post(commercial_records::notify_commercial_record))
        .route("/api/cloud/commercial/records/:record_type/detail/:record_id", get(commercial_records::get_commercial_record))
        .route("/api/cloud/commercial/records/:record_type/mutate/:record_id", post(commercial_records::mutate_commercial_record))
        // Legacy ownership reconciliation, review queue and feature switch (#4225)
        .route("/api/cloud/admin/installations/:installation_id/ownership-summary", get(saas_reconciliation_api::get_ownership_summary))
        .route("/api/cloud/admin/installations/:installation_id/reconciliation/dry-run", post(saas_reconciliation_api::reconciliation_dry_run))
        .route("/api/cloud/admin/installations/:installation_id/reconciliation/apply", post(saas_reconciliation_api::reconciliation_apply))
        .route("/api/cloud/admin/installations/:installation_id/review-queue", get(saas_reconciliation_api::get_review_queue))
        .route("/api/cloud/admin/installations/:installation_id/reconciliation/quarantine/:quarantine_id/resolve", post(saas_reconciliation_api::resolve_quarantine_item))
        .route("/api/cloud/admin/installations/:installation_id/feature-switch", get(saas_reconciliation_api::get_feature_switch).put(saas_reconciliation_api::put_feature_switch))
        // Provider operator offers (delegated grants, own provider only)
        .route("/api/cloud/provider/offers", get(list_provider_offers).post(create_provider_offer))
        .route("/api/cloud/provider/offers/:offer_id", put(update_provider_offer))
        .route("/api/cloud/provider/offers/:offer_id/publish", post(publish_provider_offer))
        // Delegated provider workspace/customer operations (#4239)
        .merge(crate::provider_workspace::configure_provider_workspace_routes())
        // Storefront context (#4227) — public seller directory, published
        // offers, trusted-origin resolution and browser-bound signup selection.
        .route(
            "/api/cloud/storefront/providers",
            get(crate::domains::storefront_context::list_storefront_providers),
        )
        .route(
            "/api/cloud/storefront/offers",
            get(crate::domains::storefront_context::storefront_offers),
        )
        .route(
            "/api/cloud/storefront/resolve",
            get(crate::domains::storefront_context::resolve_storefront_entry),
        )
        .route(
            "/api/cloud/storefront/context",
            get(crate::domains::storefront_context::get_storefront_context)
                .post(crate::domains::storefront_context::issue_storefront_context),
        )
        .route(
            "/api/cloud/storefront/context/clear",
            post(crate::domains::storefront_context::clear_storefront_context),
        )
        .route(
            "/api/cloud/storefront/handoff",
            get(crate::domains::storefront_context::storefront_auth_handoff),
        )
        // Domains (CRUD — admin only, all require JWT)
        .route("/api/cloud/domains", get(crate::domains::list_domains).post(crate::domains::create_domain))
        .route("/api/cloud/domains/:id", put(crate::domains::update_domain).delete(crate::domains::delete_domain))
        // Domain resolution (public — no JWT required)
        .route("/api/domains/resolve", get(crate::domains::resolve_domain))
        // Caddy on-demand TLS decision endpoint (public — the proxy itself calls it)
        .route("/api/domains/tls-ask", get(crate::domains::tls_ask_domain))
        // JWT auth middleware — protects all routes except /api/cloud/auth/*
        .layer(middleware::from_fn(cloud_jwt_middleware))
        .layer(axum::Extension(jwt_secret))
}

