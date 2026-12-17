//! HTMX fragment for the platform-admin ownership summary (#4225).

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::saas_ownership_admin::{load_ownership_summary, OwnershipSummary};
use crate::SaasService;

const TEMPLATE: &str = include_str!("../../../../botui/ui/cloud/partials/admin/ownership-summary.html");

#[derive(Debug, Deserialize, Default)]
pub struct OwnershipSummaryQuery {
    pub installation_id: Option<Uuid>,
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

/// Renders redacted count cards. Every visible label uses data-i18n keys from
/// all ten locale catalogs; only numeric counters are interpolated.
#[must_use]
pub fn render_ownership_summary(summary: &OwnershipSummary) -> String {
    let (key, label) = if summary.multi_seller_enabled {
        ("cloud-ownership-enabled", "Enabled")
    } else {
        ("cloud-ownership-disabled", "Disabled")
    };
    TEMPLATE
        .replace("{{PROVIDERS}}", &summary.providers.to_string())
        .replace("{{CUSTOMER_ACCOUNTS}}", &summary.customer_accounts.to_string())
        .replace("{{ACTIVE_BINDINGS}}", &summary.active_bindings.to_string())
        .replace("{{ACTIVE_LINKS}}", &summary.active_links.to_string())
        .replace("{{APPROVED_MAPPINGS}}", &summary.approved_mappings.to_string())
        .replace("{{OPEN_QUARANTINE}}", &summary.open_quarantine.to_string())
        .replace("{{MULTI_SELLER_KEY}}", key)
        .replace("{{MULTI_SELLER_LABEL}}", label)
}

/// `GET /cloud/partials/admin/ownership-summary`
pub async fn ownership_summary_partial(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Query(query): Query<OwnershipSummaryQuery>,
) -> Response {
    let mut conn = match service.pool().get() {
        Ok(conn) => conn,
        Err(_) => {
            return html_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "<p role=\"alert\" data-i18n=\"cloud-ownership-error\">Could not load ownership summary.</p>".to_string(),
            );
        }
    };
    let allowed = crate::api::is_super_admin(&headers, &mut conn).unwrap_or(false);
    if !allowed {
        return html_response(
            StatusCode::FORBIDDEN,
            "<p role=\"alert\" data-i18n=\"cloud-ownership-forbidden\">Ownership check is restricted to platform administrators.</p>".to_string(),
        );
    }
    let installation_id = query.installation_id.unwrap_or_else(botbilling::commercial::local_installation_id);
    match load_ownership_summary(&mut conn, installation_id) {
        Ok(summary) => html_response(StatusCode::OK, render_ownership_summary(&summary)),
        Err(_) => html_response(
            StatusCode::NOT_FOUND,
            "<p role=\"alert\" data-i18n=\"cloud-ownership-error\">Could not load ownership summary.</p>".to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(enabled: bool, open: i64) -> OwnershipSummary {
        OwnershipSummary {
            installation_id: Uuid::from_u128(1),
            revision: 2,
            multi_seller_enabled: enabled,
            providers: 2,
            active_providers: 2,
            customer_accounts: 4,
            active_accounts: 4,
            active_bindings: 4,
            active_links: 7,
            approved_mappings: 3,
            open_quarantine: open,
            total_quarantine: open,
        }
    }

    #[test]
    fn fragment_uses_localized_labels_and_redacted_counts_only() {
        let html = render_ownership_summary(&summary(false, 2));
        assert!(html.contains("data-i18n=\"cloud-ownership-providers\""));
        assert!(html.contains("data-i18n=\"cloud-ownership-accounts\""));
        assert!(html.contains("data-i18n=\"cloud-ownership-quarantined\""));
        assert!(html.contains("data-i18n=\"cloud-ownership-disabled\""));
        assert!(html.contains(">7<"));
        assert!(html.contains(">4<"));
        assert!(!html.contains("{{"));
        let enabled = render_ownership_summary(&summary(true, 0));
        assert!(enabled.contains("data-i18n=\"cloud-ownership-enabled\""));
    }
}
