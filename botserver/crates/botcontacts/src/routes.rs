use axum::{routing::{delete, get, post, put}, Router};
use std::sync::Arc;

use crate::handlers;
use crate::routes_sales::configure_sales_routes;
use crate::ui;
use crate::CrateState;

pub fn configure_crm_api_routes() -> Router<Arc<CrateState>> {
    Router::new()
        .route("/api/crm/contacts", get(handlers::contacts::list_contacts).post(handlers::contacts::create_contact))
        .route("/api/crm/contacts/:id", get(handlers::contacts::get_contact).put(handlers::contacts::update_contact).delete(handlers::contacts::delete_contact))
        .route("/api/crm/contacts/search", get(ui::crm_ui::handle_crm_contacts_search))
        // #3083 — JSON recipient suggestions, branch- and visibility-scoped.
        .route("/api/crm/contacts/suggestions", get(ui::crm_ui::handle_crm_recipient_suggestions))
        .route("/api/crm/accounts", get(handlers::accounts::list_accounts).post(handlers::accounts::create_account))
        .route("/api/crm/accounts/:id", get(handlers::accounts::get_account).put(handlers::accounts::update_account).delete(handlers::accounts::delete_account))
        .route("/api/crm/leads", get(handlers::deals::list_leads).post(handlers::deals::create_lead_form))
        .route("/api/crm/leads/bulk", post(handlers::bulk_csv::bulk_leads))
        .route("/api/crm/leads/export", get(handlers::csv_io::export_leads_csv))
        .route("/api/crm/leads/import", post(handlers::csv_io::import_leads_csv))
        .route("/api/crm/audit", get(handlers::csv_io::list_audit))
        .route("/api/crm/leads/:id", get(handlers::deals::get_lead).put(handlers::lifecycle::update_lead).delete(handlers::lifecycle::delete_lead))
        .route("/api/crm/leads/:id/stage", put(handlers::deals::update_lead_stage))
        .route("/api/crm/leads/:id/convert", post(handlers::lifecycle::convert_lead_to_opportunity))
        .route("/api/crm/contacts/bulk", post(handlers::bulk_csv::bulk_contacts))
        .route("/api/crm/contacts/export", get(handlers::contacts_csv::export_contacts_csv))
        .route("/api/crm/contacts/import", post(handlers::contacts_csv::import_contacts_csv))
        .route("/api/crm/opportunities", get(handlers::opportunities::list_opportunities).post(handlers::opportunities::create_opportunity))
        .route("/api/crm/opportunities/:id", get(handlers::opportunities::get_opportunity).put(handlers::opportunities::update_opportunity).delete(handlers::opportunities::delete_opportunity))
        .route("/api/crm/opportunities/:id/close", post(handlers::opportunities::close_opportunity))
        // #3071 — deal documents registered against a Drive object.
        .route("/api/crm/opportunities/:id/attachments", get(handlers::attachments::list_attachments).post(handlers::attachments::create_attachment))
        .route("/api/crm/opportunities/:id/attachments/:attachment_id", delete(handlers::attachments::delete_attachment))
        .route("/api/crm/deals", get(handlers::crm::list_deals).post(handlers::crm::create_deal))
        .route("/api/crm/deals/:id", get(handlers::crm::get_deal).put(handlers::deals_mutate::update_deal).delete(handlers::deals_mutate::delete_deal))
        .route("/api/crm/activities", get(handlers::activities::list_activities).post(handlers::activities::create_activity))
        .route("/api/crm/pipeline/stages", get(crate::stages::get_pipeline_stages)
            .post(crate::stages::create_stage))
        .route("/api/crm/pipeline/stages/:id", put(crate::stages::update_stage).delete(crate::stages::delete_stage))
        .route("/api/crm/stats", get(handlers::crm::get_crm_stats))
        // #2548 — auditable revenue attribution / contact-segment bridge.
        .route("/api/crm/revenue/attribution", get(crate::revenue::api::attribution))
        .route("/api/crm/revenue/contacts/:id/bridge", get(crate::revenue::api::contact_bridge))
        .route("/api/crm/revenue/contacts/:id/timeline", get(crate::revenue::api::contact_timeline))
        .route("/api/crm/search", get(ui::crm_ui::handle_crm_search))
        .route("/api/crm/count", get(ui::crm_ui::handle_crm_count))
        .route("/api/crm/pipeline", get(ui::crm_ui::handle_crm_pipeline))
        .route("/api/crm/stats/pipeline-value", get(ui::crm_ui::handle_crm_stats_pipeline_value))
        .route("/api/crm/stats/conversion-rate", get(ui::crm_ui::handle_crm_stats_conversion_rate))
        .route("/api/crm/stats/avg-deal", get(ui::crm_ui::handle_crm_stats_avg_deal))
        .route("/api/crm/stats/won-month", get(ui::crm_ui::handle_crm_stats_won_month))
        .route("/api/crm/accounts/search", get(ui::crm_ui::handle_crm_accounts_search))
        .route("/api/crm/opportunities/search", get(ui::crm_ui::handle_crm_opportunities_search))
}

pub fn configure_crm_ui_routes() -> Router<Arc<CrateState>> {
    Router::new()
        .route("/api/ui/crm/count", get(ui::crm_ui::handle_crm_count))
        .route("/api/ui/crm/pipeline", get(ui::crm_ui::handle_crm_pipeline))
        .route("/api/ui/crm/contacts", get(ui::crm_ui::handle_crm_contacts))
        .route("/api/ui/crm/accounts", get(ui::crm_ui::handle_crm_accounts))
        .route("/api/ui/crm/deals", get(ui::crm_ui::handle_crm_deals))
        .route("/api/ui/crm/opportunities", get(ui::crm_ui::handle_crm_opportunities))
        .route("/api/ui/crm/leads/:id", get(ui::folder_view::handle_lead_detail))
        // #1441 C1 — one detail fragment for every record type (drawer).
        .route("/api/ui/crm/records/:entity/:id", get(ui::crm_ui::handle_record_detail))
        // #1441 C7 — reporting: weighted forecast and funnel by source.
        .route("/api/ui/crm/stats/forecast", get(ui::crm_ui::handle_crm_stats_forecast))
        .route("/api/ui/crm/stats/funnel", get(ui::crm_ui::handle_crm_stats_funnel))
        .route("/api/ui/crm/campaigns", get(ui::crm_ui::handle_crm_campaigns))
        .route("/api/ui/crm/revenue/attribution", get(crate::revenue::fragment::attribution_fragment))
}

#[cfg(feature = "calendar")]
pub fn configure_calendar_routes() -> Router<Arc<CrateState>> {
    crate::calendar_routes::calendar_integration_routes()
}

#[cfg(feature = "tasks")]
pub fn configure_tasks_routes() -> Router<Arc<CrateState>> {
    crate::tasks_routes::tasks_integration_routes()
}

#[cfg(feature = "external_sync")]
pub fn configure_external_sync_routes() -> Router<Arc<CrateState>> {
    crate::sync_routes::external_sync_routes()
}

pub fn configure_all_routes() -> Router<Arc<CrateState>> {
    let router = Router::new()
        .merge(configure_crm_api_routes())
        .merge(configure_crm_ui_routes())
        // #2540 — tombstoned /api/sales/* routes; only 410 + migration hint.
        .merge(configure_sales_routes());

    #[cfg(feature = "calendar")]
    let router = router.merge(configure_calendar_routes());

    #[cfg(feature = "tasks")]
    let router = router.merge(configure_tasks_routes());

    #[cfg(feature = "external_sync")]
    let router = router.merge(configure_external_sync_routes());

    #[cfg(not(any(feature = "calendar", feature = "tasks", feature = "external_sync")))]
    let router = router;

    router
}
