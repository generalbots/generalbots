use super::*;

/// #3517 — the old server-rendered Compliance dashboard is retired. It drew
/// invented scores and a "Run Compliance Check" button that a cookie-only
/// session could not authorise. A saved `/suite/compliance` link keeps working
/// by landing on the surface that owns the real audit data.
pub async fn handle_compliance_dashboard_page(
    State(_pool): State<Arc<DbPool>>,
) -> axum::response::Redirect {
    axum::response::Redirect::permanent("/suite/settings/index.html?view=admin")
}
