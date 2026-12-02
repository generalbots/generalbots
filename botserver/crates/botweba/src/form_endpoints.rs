//! Public form capture for published sites (#2538, #3078).
//!
//! A published document is sandboxed (`connect-src 'none'`), so the only way a
//! visitor reaches the server is a native form POST or the JSON endpoint. Both
//! paths land here: validate, rate-limit, persist the submission, then write the
//! CRM contact/lead once and record the campaign attribution.

use super::*;
use crate::forms::{self, FormSubmitRequest};
use crate::persistence::FormSubmission;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use botsecurity_core::error_sanitizer::log_and_sanitize_json;

pub(super) async fn submit_form(
    State(state): State<Arc<WebaState>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FormSubmitRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    submit_form_inner(state, slug, headers, request).await
}

/// Plain-HTML form endpoint. The body is decoded as a flat field map first:
/// `serde_urlencoded` cannot fill the nested `fields` map, so a browser form
/// posting `company=…` used to lose every extra input (#3078).
pub(super) async fn submit_form_html(
    State(state): State<Arc<WebaState>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    axum::Form(values): axum::Form<HashMap<String, String>>,
) -> Result<axum::response::Response, (StatusCode, Json<serde_json::Value>)> {
    let request = forms::request_from_form(values);
    let campaign = forms::request_campaign(&request, &headers);
    drop(submit_form_inner(state, slug.clone(), headers, request).await?);
    let location = match campaign {
        Some(campaign) => format!("/render/{slug}?submitted=1&utm_campaign={campaign}"),
        None => format!("/render/{slug}?submitted=1"),
    };
    Ok((
        StatusCode::SEE_OTHER,
        [(axum::http::header::LOCATION, location)],
    )
        .into_response())
}

async fn submit_form_inner(
    state: Arc<WebaState>,
    slug: String,
    headers: HeaderMap,
    request: FormSubmitRequest,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if let Some(reason) = forms::validate(&request) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": reason })),
        ));
    }
    // Honeypot: silently accept so a bot learns nothing.
    if request.website.as_ref().is_some_and(|value| !value.trim().is_empty()) {
        return Ok(Json(serde_json::json!({ "status": "accepted" })));
    }

    let caller = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .or_else(|| headers.get("x-real-ip").and_then(|value| value.to_str().ok()))
        .unwrap_or("local");
    if !state.rate_limiter.allow(&format!("{slug}:{caller}")) {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "rate_limited" })),
        ));
    }

    let site_id = state
        .live_site(&slug)
        .await
        .map(|site| site.app_id)
        .ok_or((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "site_not_found" })),
        ))?;
    // #2888 — the tenant that owns this site/form is the only branch the lead
    // may be written to. Any verified claim from the visitor must agree with
    // it; a nil owning branch is a misconfigured site, never a valid tenant.
    let site_branch = match super::resolve_form_branch(
        state.branch_id,
        botsecurity_core::scope::branch_from_claim(&headers),
    ) {
        Ok(branch) => branch,
        Err(super::FormTenantError::UnboundSite) => {
            return Err((
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "error": "site_not_bound" })),
            ));
        }
        Err(super::FormTenantError::BranchMismatch) => {
            return Err((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "tenant_mismatch" })),
            ));
        }
    };

    let campaign = forms::request_campaign(&request, &headers);
    // #3078 — one visitor, one lead. The claim serializes the lookup, the CRM
    // write and the "already synced" flag: two simultaneous posts (double
    // click, browser retry) used to both read `crm_synced == false` and each
    // insert a contact/lead. Released when this request finishes.
    let claim = state.claim_submission(&slug, &request.email).await;
    let existing = state.submission(&slug, &request.email).await;
    // #3078 — one submission per e-mail: a reload/resubmit reuses the stored
    // record instead of inserting a second CRM lead.
    let already_synced = existing.as_ref().is_some_and(|item| item.crm_synced);
    let submission: FormSubmission = forms::upsert_submission(
        existing.as_ref(),
        site_id,
        &request,
        &slug,
        campaign.as_deref(),
    );
    let crm_submission = submission.clone();
    state.record_submission(submission).await;

    if already_synced {
        // The lead already exists, but a later visit through a campaign link
        // still earns its attribution (#3078); the event insert is idempotent.
        if let Some(campaign) = campaign.as_deref() {
            if existing.as_ref().and_then(|item| item.campaign_id.as_deref()) != Some(campaign) {
                crate::campaign_attr::attribute_campaign(site_branch, campaign, &crm_submission);
            }
        }
        log::info!("WEBA resubmit for {} reused the existing lead", crm_submission.email);
        return Ok(Json(serde_json::json!({
            "status": "accepted",
            "duplicate": true,
            "campaign": campaign,
        })));
    }

    if let Err(error) = forms::sync_crm(site_branch, &slug, &crm_submission).await {
        let sanitized = log_and_sanitize_json(&error, "weba::form_endpoints::submit_form", None);
        log::error!("WEBA CRM sync: {sanitized}");
        return Err((
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": "crm_sync_failed" })),
        ));
    }
    state.mark_submission_synced(crm_submission.id).await;
    drop(claim);

    Ok(Json(serde_json::json!({
        "status": "accepted",
        "duplicate": false,
        "campaign": campaign,
    })))
}
