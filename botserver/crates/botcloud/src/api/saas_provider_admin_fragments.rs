//! Server-rendered HTMX fragments for SaaS provider administration (#4224).
//!
//! These routes are proxied by the Cloud/Login UI routers with the narrow
//! fragment policy. Every request performs the platform-superadmin check
//! server-side, including the organization search fragment, and renders only
//! escaped, public-safe organization/branch/provider fields.

use super::*;

use axum::extract::{Extension, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use botbilling::commercial::local_installation_id;
use botsecurity_auth::auth_api::types::AuthenticatedUser;

use crate::bot_create::render::escape_html;

use super::saas_provider_db::{
    internal_error, load_snapshot, require_platform_admin_request,
};
use super::saas_provider_offer_db::load_provider_offers;
use super::saas_provider_projection::{filter_providers, provider_json};
use super::saas_providers::{eligible_organizations_json, ProviderQuery};

#[derive(Debug, Deserialize, Default)]
pub(crate) struct EligibleOrganizationsFragmentQuery {
    pub q: Option<String>,
    pub installation_id: Option<Uuid>,
    pub mode: Option<String>,
}

fn html_response(status: StatusCode, html: String) -> Response {
    let mut response = (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        html,
    )
        .into_response();
    *response.status_mut() = status;
    response
}

fn forbidden_fragment() -> Response {
    html_response(
        StatusCode::FORBIDDEN,
        "<p role=\"alert\" data-i18n=\"cloud-saas-superadmin-required\">Platform superadmin access is required to manage SaaS providers.</p>".to_string(),
    )
}

/// Renders the searchable organization picker. Mirrors the browser renderer so
/// an HTMX swap keeps the same `.branch-option` / `.transfer-branch-option`
/// delegation targets, data attributes and 44 px buttons.
pub(crate) fn render_eligible_organizations_fragment(
    organizations: &[serde_json::Value],
    transfer: bool,
) -> String {
    let (heading_id, heading_key, heading_fallback, empty_key, empty_fallback, class) = if transfer {
        (
            "transfer-eligible-title",
            "cloud-saas-transfer-eligible",
            "Eligible target organizations",
            "cloud-saas-no-eligible",
            "No eligible organizations found.",
            "transfer-branch-option",
        )
    } else {
        (
            "eligible-title",
            "cloud-saas-eligible-title",
            "Eligible organizations",
            "cloud-saas-no-eligible",
            "No eligible organizations found.",
            "branch-option",
        )
    };
    let mut html = format!(
        "<h3 id=\"{}\" data-i18n=\"{}\">{}</h3>",
        escape_html(heading_id),
        escape_html(heading_key),
        escape_html(heading_fallback)
    );
    if organizations.is_empty() {
        html.push_str(&format!(
            "<p class=\"seller-hint\" data-i18n=\"{}\">{}</p>",
            escape_html(empty_key),
            escape_html(empty_fallback)
        ));
        return html;
    }
    for org in organizations {
        let org_id = org.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let org_name = org.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let org_slug = org.get("slug").and_then(|v| v.as_str()).unwrap_or("");
        html.push_str("<fieldset class=\"org-option\"><legend>");
        html.push_str(&escape_html(&format!("{org_name} ({org_slug})")));
        html.push_str("</legend><div class=\"seller-actions\">");
        if let Some(branches) = org.get("branches").and_then(|v| v.as_array()) {
            for branch in branches {
                let branch_id = branch.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let branch_name = branch.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let branch_slug = branch.get("slug").and_then(|v| v.as_str()).unwrap_or("");
                html.push_str(&format!(
                    "<button type=\"button\" class=\"btn btn-outline btn-sm {class}\" \
                     data-org-id=\"{org_id}\" data-branch-id=\"{branch_id}\" \
                     data-org-label=\"{org_label}\" data-branch-label=\"{branch_label}\" \
                     aria-pressed=\"false\">{label}</button>",
                    class = escape_html(class),
                    org_id = escape_html(org_id),
                    branch_id = escape_html(branch_id),
                    org_label = escape_html(org_name),
                    branch_label = escape_html(branch_name),
                    label = escape_html(&format!("{branch_name} ({branch_slug})")),
                ));
            }
        }
        html.push_str("</div></fieldset>");
    }
    html
}

/// `GET /cloud/partials/admin/eligible-organizations` — platform-superadmin
/// search fragment for the operating-organization picker.
pub(crate) async fn eligible_organizations_fragment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
    Query(query): Query<EligibleOrganizationsFragmentQuery>,
) -> Response {
    let mut conn = match service.pool().get() {
        Ok(conn) => conn,
        Err(e) => {
            let (status, _) = internal_error("DB", e);
            return html_response(
                status,
                "<p role=\"alert\" data-i18n=\"cloud-saas-eligible-error\">Could not load eligible organizations.</p>".to_string(),
            );
        }
    };
    let extension_user = user.as_ref().map(|ext| &ext.0);
    if let Err((status, _)) = require_platform_admin_request(&headers, extension_user, &mut conn) {
        if status == StatusCode::FORBIDDEN {
            return forbidden_fragment();
        }
        return html_response(
            status,
            "<p role=\"alert\" data-i18n=\"cloud-saas-eligible-error\">Could not load eligible organizations.</p>".to_string(),
        );
    }
    let installation_id = query.installation_id.unwrap_or_else(local_installation_id);
    let snapshot = match load_snapshot(&mut conn, installation_id) {
        Ok(snapshot) => snapshot,
        Err((status, _)) => {
            return html_response(
                status,
                "<p role=\"alert\" data-i18n=\"cloud-saas-eligible-error\">Could not load eligible organizations.</p>".to_string(),
            );
        }
    };
    let organizations = eligible_organizations_json(&snapshot, query.q.as_deref());
    let transfer = query.mode.as_deref() == Some("transfer");
    html_response(
        StatusCode::OK,
        render_eligible_organizations_fragment(&organizations, transfer),
    )
}

/// Renders the registered-provider list fragment. The browser module still
/// owns mutations; this server view is safe for a no-script/HTMX reload and
/// escapes every provider-controlled value.
pub(crate) fn render_saas_providers_fragment(providers: &[serde_json::Value]) -> String {
    if providers.is_empty() {
        return "<p class=\"seller-hint\" data-i18n=\"cloud-saas-empty\">No SaaS providers registered on this installation yet.</p>".to_string();
    }
    let mut html = String::new();
    for provider in providers {
        let id = provider.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let name = provider
            .get("display_name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let slug = provider.get("slug").and_then(|v| v.as_str()).unwrap_or("");
        let status = provider.get("status").and_then(|v| v.as_str()).unwrap_or("");
        let revision = provider
            .get("revision")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let org = provider
            .get("operating_org_name")
            .and_then(|v| v.as_str())
            .or_else(|| provider.get("operating_org_id").and_then(|v| v.as_str()))
            .unwrap_or("");
        let branch = provider
            .get("commercial_branch_name")
            .and_then(|v| v.as_str())
            .or_else(|| provider.get("commercial_branch_id").and_then(|v| v.as_str()))
            .unwrap_or("");
        html.push_str(&format!(
            "<article class=\"provider-item\" role=\"listitem\" data-provider-id=\"{id}\">\
             <h3 class=\"provider-title\">{name}</h3>\
             <div class=\"provider-meta\">\
               <span data-i18n=\"cloud-saas-slug\">Public slug</span>: <span>{slug}</span>\
               <span data-i18n=\"cloud-saas-org\">Organization</span>: <span>{org}</span>\
               <span data-i18n=\"cloud-saas-branch\">Branch</span>: <span>{branch}</span>\
               <span data-i18n=\"cloud-saas-status\">Status</span>: <span>{status}</span>\
               <span data-i18n=\"cloud-saas-revision\">Revision</span>: <span>{revision}</span>\
             </div>\
             <div class=\"seller-actions\">\
               <button type=\"button\" class=\"btn btn-outline btn-sm\" data-provider-action=\"manage\" data-id=\"{id}\" data-i18n=\"cloud-saas-manage\">Manage</button>\
               <button type=\"button\" class=\"btn btn-outline btn-sm\" data-provider-action=\"edit\" data-id=\"{id}\" data-i18n=\"cloud-saas-edit\">Edit</button>\
             </div></article>",
            id = escape_html(id),
            name = escape_html(name),
            slug = escape_html(slug),
            org = escape_html(org),
            branch = escape_html(branch),
            status = escape_html(status),
            revision = revision,
        ));
    }
    html
}

/// `GET /cloud/partials/admin/saas-providers` — platform-superadmin provider
/// search/list fragment. Same query contract as the JSON collection endpoint.
pub(crate) async fn saas_providers_fragment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
    Query(query): Query<ProviderQuery>,
) -> Response {
    let mut conn = match service.pool().get() {
        Ok(conn) => conn,
        Err(e) => {
            let (status, _) = internal_error("DB", e);
            return html_response(
                status,
                "<p role=\"alert\" data-i18n=\"cloud-saas-load-error\">Could not load SaaS providers.</p>".to_string(),
            );
        }
    };
    let extension_user = user.as_ref().map(|ext| &ext.0);
    if let Err((status, _)) = require_platform_admin_request(&headers, extension_user, &mut conn) {
        if status == StatusCode::FORBIDDEN {
            return forbidden_fragment();
        }
        return html_response(
            status,
            "<p role=\"alert\" data-i18n=\"cloud-saas-load-error\">Could not load SaaS providers.</p>".to_string(),
        );
    }
    let installation_id = query.installation_id.unwrap_or_else(local_installation_id);
    let snapshot = match load_snapshot(&mut conn, installation_id) {
        Ok(snapshot) => snapshot,
        Err((status, _)) => {
            return html_response(
                status,
                "<p role=\"alert\" data-i18n=\"cloud-saas-load-error\">Could not load SaaS providers.</p>".to_string(),
            );
        }
    };
    let offers = match load_provider_offers(&mut conn, installation_id) {
        Ok(offers) => offers,
        Err((status, _)) => {
            return html_response(
                status,
                "<p role=\"alert\" data-i18n=\"cloud-saas-load-error\">Could not load SaaS providers.</p>".to_string(),
            );
        }
    };
    let rows = match filter_providers(&snapshot, &query) {
        Ok(rows) => rows,
        Err((status, _)) => {
            return html_response(
                status,
                "<p role=\"alert\" data-i18n=\"cloud-saas-load-error\">Could not load SaaS providers.</p>".to_string(),
            );
        }
    };
    let providers: Vec<serde_json::Value> = rows
        .iter()
        .map(|provider| provider_json(&snapshot, provider, &offers))
        .collect();
    html_response(StatusCode::OK, render_saas_providers_fragment(&providers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn organization_fragment_escapes_provider_supplied_values() {
        let organizations = vec![serde_json::json!({
            "id": "org-1",
            "name": "Acme <script> & Co",
            "slug": "acme",
            "branches": [{"id": "b1", "name": "Retail \"East\"", "slug": "retail"}]
        })];
        let html = render_eligible_organizations_fragment(&organizations, false);
        assert!(html.contains("Acme &lt;script&gt; &amp; Co"));
        assert!(html.contains("branch-option"));
        assert!(html.contains("data-org-id=\"org-1\""));
        assert!(html.contains("data-branch-id=\"b1\""));
        assert!(html.contains("aria-pressed=\"false\""));
        assert!(!html.contains("<script>"));
        let transfer = render_eligible_organizations_fragment(&organizations, true);
        assert!(transfer.contains("transfer-branch-option"));
        assert!(transfer.contains("transfer-eligible-title"));
    }

    #[test]
    fn empty_fragment_is_localized_and_safe() {
        let html = render_eligible_organizations_fragment(&[], false);
        assert!(html.contains("data-i18n=\"cloud-saas-no-eligible\""));
        assert!(html.contains("eligible-title"));
    }

    #[test]
    fn provider_fragment_escapes_all_fields_and_keeps_actions() {
        let providers = vec![serde_json::json!({
            "id": "p1",
            "display_name": "Alpha <img src=x>",
            "slug": "alpha",
            "operating_org_name": "Org & Co",
            "commercial_branch_name": "Main",
            "status": "active",
            "revision": 3
        })];
        let html = render_saas_providers_fragment(&providers);
        assert!(html.contains("Alpha &lt;img src=x&gt;"));
        assert!(html.contains("Org &amp; Co"));
        assert!(html.contains("data-provider-action=\"manage\""));
        assert!(html.contains("data-provider-action=\"edit\""));
        assert!(!html.contains("<img"));
    }
}
