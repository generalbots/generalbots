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
    if request
        .website
        .as_ref()
        .is_some_and(|value| !value.trim().is_empty())
    {
        return Ok(Json(serde_json::json!({ "status": "accepted" })));
    }

    let caller = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .or_else(|| {
            headers
                .get("x-real-ip")
                .and_then(|value| value.to_str().ok())
        })
        .unwrap_or("local");
    if !state.rate_limiter.allow(&format!("{slug}:{caller}")) {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "rate_limited" })),
        ));
    }

    let site = state.live_site(&slug).await.ok_or((
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": "site_not_found" })),
    ))?;
    let site_id = site.app_id;
    // #3078 — the tenant that owns this site comes from the site row itself.
    // Resolving it from a process-wide "default bot" branch wrote every lead
    // into a foreign tenant and made campaign attribution impossible.
    let owner = state.site_owner(&site).await;
    // #2888 — the site owner is the only branch the lead may be written to.
    // A verified claim from the visitor must agree with it; a nil owning
    // branch is a misconfigured site, never a valid tenant.
    let site_branch = match super::resolve_form_branch(
        owner.branch_id,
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
    // insert a contact/lead. It is keyed by the site id and e-mail, so two
    // sites of different branches never share a claim. Released when this
    // request finishes.
    let claim = state.claim_submission(site_id, &request.email).await;
    let existing = state.submission(&slug, &request.email).await;
    // #3078 — one submission per e-mail: a reload/resubmit reuses the stored
    // record instead of inserting a second CRM lead.
    let already_synced = existing.as_ref().is_some_and(|item| item.crm_synced);
    let mut submission: FormSubmission = forms::upsert_submission(
        existing.as_ref(),
        site_id,
        &request,
        &slug,
        campaign.as_deref(),
    );
    // The submission remembers the site owner, so a later read and a restart
    // both keep the tenant the CRM write used. It is refreshed on every submit
    // in case a legacy site was claimed by its publisher (#3078).
    submission.branch_id = site_branch;
    let crm_submission = submission.clone();
    state.record_submission(submission).await;

    if already_synced {
        // The lead already exists, but a later visit through a campaign link
        // still earns its attribution (#3078); the event insert is idempotent.
        let attribution = match campaign.as_deref() {
            Some(campaign_id) if should_attribute(existing.as_ref(), campaign_id) => {
                attribute_and_mark(&state, &crm_submission, site_branch, campaign_id).await
            }
            _ => (
                existing.as_ref().is_some_and(|item| item.attributed),
                existing
                    .as_ref()
                    .and_then(|item| item.attribution_error.clone()),
            ),
        };
        log::info!(
            "WEBA resubmit for {} reused the existing lead",
            crm_submission.email
        );
        return Ok(Json(serde_json::json!({
            "status": "accepted",
            "duplicate": true,
            "campaign": campaign,
            "branch_id": site_branch,
            "attributed": attribution.0,
            "attribution_error": attribution.1,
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
    let attribution = match campaign.as_deref() {
        Some(campaign_id) => {
            attribute_and_mark(&state, &crm_submission, site_branch, campaign_id).await
        }
        None => (false, None),
    };
    drop(claim);

    Ok(Json(serde_json::json!({
        "status": "accepted",
        "duplicate": false,
        "campaign": campaign,
        "branch_id": site_branch,
        "attributed": attribution.0,
        "attribution_error": attribution.1,
    })))
}

/// True when the stored submission still needs a campaign attribution: either
/// it was captured through another campaign, or the previous attempt failed.
fn should_attribute(existing: Option<&FormSubmission>, campaign: &str) -> bool {
    match existing {
        Some(item) => item.campaign_id.as_deref() != Some(campaign) || !item.attributed,
        None => true,
    }
}

/// Records the campaign attribution of one stored submission and mirrors the
/// result onto the submission itself (#3078).
///
/// A failed attribution is logged and returned as `(false, Some(reason))`, so
/// the submissions payload shows why a capture has no campaign event instead
/// of silently reporting success.
async fn attribute_and_mark(
    state: &Arc<WebaState>,
    submission: &FormSubmission,
    site_branch: Uuid,
    campaign_id: &str,
) -> (bool, Option<String>) {
    match crate::campaign_attr::attribute_campaign(site_branch, campaign_id, submission) {
        Ok(attributed) => {
            state
                .mark_submission_attribution(submission.id, attributed, None)
                .await;
            (attributed, None)
        }
        Err(reason) => {
            log::warn!(
                "WEBA campaign {campaign_id} not attributed in branch {site_branch}: {reason}"
            );
            state
                .mark_submission_attribution(submission.id, false, Some(reason.clone()))
                .await;
            (false, Some(reason))
        }
    }
}
