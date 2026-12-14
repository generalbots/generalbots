use super::*;
use crate::form_endpoints::{submit_form, submit_form_html};
use crate::render_routes::{embed_app, embed_page, preview_app, render_app, render_page};
use axum::http::{HeaderMap, StatusCode};
use botsecurity_auth::auth_api::types::AuthenticatedUser;

pub fn configure_routes(state: Arc<WebaState>) -> Router {
    Router::new()
        .route("/apps", get(list_apps).post(create_app))
        .route("/apps/:id", get(get_app).put(update_app).delete(delete_app))
        .route("/apps/:id/pages", get(list_pages).post(create_page))
        .route(
            "/apps/:id/pages/:page_id",
            get(get_page).put(update_page).delete(delete_page),
        )
        .route("/apps/:id/publish", post(publish_app))
        .route("/apps/:id/domain", get(domain_status).post(set_domain))
        .route("/apps/:id/campaign-link", post(set_campaign_link))
        .route("/apps/:id/campaign-clicks", get(campaign_clicks))
        .route("/apps/:id/unpublish", post(unpublish_app))
        .route("/apps/:id/submissions", get(list_submissions))
        .route("/apps/:id/preview", get(preview_app))
        .route("/render/:slug", get(render_app))
        .route("/render/:slug/*path", get(render_page))
        // Isolated presentation surface: the suite embeds this instead of the
        // rendered document, so the app always runs in a sandboxed iframe.
        .route("/embed/:slug", get(embed_app))
        .route("/embed/:slug/*path", get(embed_page))
        // Public form capture for a published site.
        .route("/forms/:slug/submit", post(submit_form))
        .route("/forms/:slug/submit-form", post(submit_form_html))
        .with_state(state)
}

/// #2888 — A captured form may only be written to the tenant that owns the
/// published site. `site_branch` is the owner recorded on the site row itself
/// (#3078), never a process-wide default bot; `claimed_branch` is the
/// visitor's verified JWT branch when one is present. This is deliberately
/// pure so the tenant rule is testable without a database or a running server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormTenantError {
    /// The site has no owning branch — a lead may never land in the nil tenant.
    UnboundSite,
    /// The visitor's verified branch is not the branch that owns the site.
    BranchMismatch,
}

/// Resolves the single branch a form submission is allowed to be written to.
#[must_use]
pub fn resolve_form_branch(
    site_branch: Uuid,
    claimed_branch: Option<Uuid>,
) -> Result<Uuid, FormTenantError> {
    if site_branch.is_nil() {
        return Err(FormTenantError::UnboundSite);
    }
    match claimed_branch {
        Some(claim) if claim != site_branch => Err(FormTenantError::BranchMismatch),
        _ => Ok(site_branch),
    }
}

/// A published document is handed to every visitor, so publishing is an
/// administrative act. A single-user desktop install has no directory account:
/// the local OS user owns the instance and keeps the ability to publish.
pub(crate) fn authorize_publisher(user: &AuthenticatedUser) -> Result<(), StatusCode> {
    if user.is_admin()
        || user
            .metadata
            .get("desktop_local")
            .is_some_and(|value| value == "true")
    {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

/// Whether this caller may read or mutate `app` (#3629).
///
/// Every `/apps/:id` handler calls this before returning or writing anything.
/// A denial is reported as `404` by the caller so a foreign id and a missing id
/// are indistinguishable. The tenant comes from the site row itself (#3078);
/// the caller's scope is the same verified-branch resolution `create_app` uses.
pub(super) fn may_manage_site(headers: &HeaderMap, user: &AuthenticatedUser, app: &WebApp) -> bool {
    crate::weba_scope::caller_owns_site(
        crate::weba_scope::SiteOwner {
            branch_id: app.branch_id,
            org_id: app.org_id,
        },
        crate::weba_scope::requester_owner(headers),
        user.is_admin(),
        is_desktop_local(user),
    )
}

/// The single-user desktop principal owns the whole local store.
pub(super) fn is_desktop_local(user: &AuthenticatedUser) -> bool {
    user.metadata
        .get("desktop_local")
        .is_some_and(|value| value == "true")
}

#[path = "configure_routes_handlers.rs"]
mod handlers;
#[path = "configure_routes_pages.rs"]
mod pages;
use handlers::*;
use pages::*;

pub(super) async fn domain_status(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let apps = state.apps.read().await;
    let app = apps
        .get(&id)
        .filter(|app| may_manage_site(&headers, &user, app))
        .ok_or((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error":"not_found"})),
        ))?;
    Ok(Json(serde_json::json!({
        "domain": app.config.custom_domain,
        "state": app.config.domain_state,
        "tls_note": "TLS is terminated by the edge proxy; add an A/AAAA record pointing at the appliance and wait for verification."
    })))
}

#[derive(serde::Deserialize)]
pub struct DomainRequest {
    domain: String,
}

pub(super) async fn set_domain(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<DomainRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let domain = req.domain.trim().to_ascii_lowercase();
    let valid = domain.len() <= 253
        && domain.split('.').count() >= 2
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if !valid {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":"invalid_domain"})),
        ));
    }
    // persist() takes read locks on the same map, so the write guard must be
    // dropped before saving or the handler deadlocks.
    {
        let mut apps = state.apps.write().await;
        let app = apps
            .get_mut(&id)
            .filter(|app| may_manage_site(&headers, &user, app))
            .ok_or((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error":"not_found"})),
            ))?;
        app.config.custom_domain = Some(domain.clone());
        app.config.domain_state = "pending".to_string();
    }
    state.persist().await;
    Ok(Json(serde_json::json!({"domain":domain,"state":"pending"})))
}

#[derive(serde::Deserialize)]
pub struct CampaignLinkRequest {
    campaign_id: String,
    page: String,
}

pub(super) async fn set_campaign_link(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<CampaignLinkRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let Some(campaign_id) = crate::forms::campaign_id(&req.campaign_id) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":"invalid_campaign"})),
        ));
    };
    let link;
    {
        let mut apps = state.apps.write().await;
        let app = apps
            .get_mut(&id)
            .filter(|app| may_manage_site(&headers, &user, app))
            .ok_or((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error":"not_found"})),
            ))?;
        // An empty page means the site index: `/render/{slug}` and not
        // `/render/{slug}/`, which the published snapshot does not own (#3078).
        let page = req.page.trim_start_matches('/');
        link = if page.is_empty() {
            format!("/render/{}?utm_campaign={}", app.slug, campaign_id)
        } else {
            format!("/render/{}/{}?utm_campaign={}", app.slug, page, campaign_id)
        };
        app.config.campaign_link = Some(link.clone());
    }
    state.persist().await;
    Ok(Json(
        serde_json::json!({"link":link,"campaign_id":campaign_id}),
    ))
}

/// #2538 — attributed clicks on campaign links to this site's pages.
pub(super) async fn campaign_clicks(
    State(state): State<Arc<WebaState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let apps = state.apps.read().await;
    let app = apps
        .get(&id)
        .filter(|app| may_manage_site(&headers, &user, app))
        .ok_or((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "not_found" })),
        ))?;
    let slug = app.slug.clone();
    drop(apps);
    let clicks = state.clicks.read().await;
    let matched: Vec<&crate::persistence::CampaignClick> = clicks
        .iter()
        .filter(|click| click.app_id == id || click.slug == slug)
        .collect();
    Ok(Json(serde_json::json!({ "site": slug, "clicks": matched })))
}

#[cfg(test)]
mod tenant_tests {
    use super::*;

    #[test]
    fn rejects_a_site_without_a_tenant() {
        assert_eq!(
            resolve_form_branch(Uuid::nil(), None),
            Err(FormTenantError::UnboundSite)
        );
    }

    #[test]
    fn rejects_a_nil_site_even_when_a_claim_is_present() {
        assert_eq!(
            resolve_form_branch(Uuid::nil(), Some(Uuid::new_v4())),
            Err(FormTenantError::UnboundSite)
        );
    }

    #[test]
    fn uses_the_site_owner_when_no_claim_is_present() {
        let branch = Uuid::new_v4();
        assert_eq!(resolve_form_branch(branch, None), Ok(branch));
    }

    #[test]
    fn accepts_a_claim_that_matches_the_site_owner() {
        let branch = Uuid::new_v4();
        assert_eq!(resolve_form_branch(branch, Some(branch)), Ok(branch));
    }

    #[test]
    fn rejects_a_claim_from_another_tenant() {
        let site = Uuid::new_v4();
        let other = Uuid::new_v4();
        assert_eq!(
            resolve_form_branch(site, Some(other)),
            Err(FormTenantError::BranchMismatch)
        );
    }
}
