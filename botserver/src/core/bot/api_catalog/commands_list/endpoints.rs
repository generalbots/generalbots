use super::ApiEndpoint;
use std::sync::OnceLock;

mod files_user_and_commerce;
mod player_dashboards_and_vibe;
mod xrm_autopilot;
mod xrm_sales_and_compliance;

static ALL: OnceLock<Vec<ApiEndpoint>> = OnceLock::new();

pub fn all() -> &'static [ApiEndpoint] {
    ALL.get_or_init(|| {
        // #3104 — the migration importer and the translation workspace answer
        // from their own catalog tables (`migration_verbs`,
        // `translation_verbs`), which carry the parameters and the returned
        // JSON, and from the endpoint inventory, which is the registered-route
        // gate `api.exec` reads. Listing them here as well would advertise the
        // same path twice with less information.
        let mut v = Vec::with_capacity(
            files_user_and_commerce::FILES_USER_AND_COMMERCE.len()
                + xrm_sales_and_compliance::XRM_SALES_AND_COMPLIANCE.len()
                + xrm_autopilot::XRM_AUTOPILOT.len()
                + player_dashboards_and_vibe::PLAYER_DASHBOARDS_AND_VIBE.len(),
        );
        v.extend_from_slice(files_user_and_commerce::FILES_USER_AND_COMMERCE);
        v.extend_from_slice(xrm_sales_and_compliance::XRM_SALES_AND_COMPLIANCE);
        v.extend_from_slice(xrm_autopilot::XRM_AUTOPILOT);
        v.extend_from_slice(player_dashboards_and_vibe::PLAYER_DASHBOARDS_AND_VIBE);
        v
    })
    .as_slice()
}
