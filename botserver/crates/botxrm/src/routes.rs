use axum::{routing::{delete, get, post, put}, Router};
use std::sync::Arc;

use crate::handlers;
use crate::routes_sales::configure_sales_routes;
use crate::ui;
use crate::CrateState;

pub fn configure_xrm_api_routes() -> Router<Arc<CrateState>> {
    Router::new()
        .route("/api/xrm/contacts", get(handlers::contacts::list_contacts).post(handlers::contacts::create_contact))
        .route("/api/xrm/contacts/:id", get(handlers::contacts::get_contact).put(handlers::contacts::update_contact).delete(handlers::contacts::delete_contact))
        .route("/api/xrm/contacts/search", get(ui::xrm_ui::handle_xrm_contacts_search))
        // #3083 — JSON recipient suggestions, branch- and visibility-scoped.
        .route("/api/xrm/contacts/suggestions", get(ui::xrm_ui::handle_xrm_recipient_suggestions))
        .route("/api/xrm/accounts", get(handlers::accounts::list_accounts).post(handlers::accounts::create_account))
        .route("/api/xrm/accounts/:id", get(handlers::accounts::get_account).put(handlers::accounts::update_account).delete(handlers::accounts::delete_account))
        // #4238 — selling-organization customer timeline and safe projection retry.
        .route("/api/xrm/provider-timeline", get(crate::provider_timeline::get_provider_timeline))
        .route("/api/xrm/provider-timeline/retry", post(crate::provider_timeline::retry_provider_timeline))
        .route("/api/xrm/accounts/:id/saas-activity", get(crate::provider_timeline::get_account_saas_activity))
        .route("/api/xrm/leads", get(handlers::deals::list_leads).post(handlers::deals::create_lead_form))
        .route("/api/xrm/leads/bulk", post(handlers::bulk_csv::bulk_leads))
        .route("/api/xrm/leads/export", get(handlers::csv_io::export_leads_csv))
        .route("/api/xrm/leads/import", post(handlers::csv_io::import_leads_csv))
        .route("/api/xrm/audit", get(handlers::csv_io::list_audit))
        .route("/api/xrm/leads/:id", get(handlers::deals::get_lead).put(handlers::lifecycle::update_lead).delete(handlers::lifecycle::delete_lead))
        .route("/api/xrm/leads/:id/stage", put(handlers::deals::update_lead_stage))
        // #3473 — forecast preview for a pending stage move (read-only).
        .route("/api/xrm/leads/:id/stage-preview", get(handlers::stage_preview::preview_lead_stage))
        .route("/api/xrm/leads/:id/convert", post(handlers::lifecycle::convert_lead_to_opportunity))
        .route("/api/xrm/contacts/bulk", post(handlers::bulk_csv::bulk_contacts))
        .route("/api/xrm/contacts/export", get(handlers::contacts_csv::export_contacts_csv))
        .route("/api/xrm/contacts/import", post(handlers::contacts_csv::import_contacts_csv))
        .route("/api/xrm/opportunities", get(handlers::opportunities::list_opportunities).post(handlers::opportunities::create_opportunity))
        .route("/api/xrm/opportunities/:id", get(handlers::opportunities::get_opportunity).put(handlers::opportunities::update_opportunity).delete(handlers::opportunities::delete_opportunity))
        .route("/api/xrm/opportunities/:id/close", post(handlers::opportunities::close_opportunity))
        // #3071 — deal documents registered against a Drive object.
        .route("/api/xrm/opportunities/:id/attachments", get(handlers::attachments::list_attachments).post(handlers::attachments::create_attachment))
        .route("/api/xrm/opportunities/:id/attachments/:attachment_id", delete(handlers::attachments::delete_attachment))
        .route("/api/xrm/deals", get(handlers::xrm::list_deals).post(handlers::xrm::create_deal))
        .route("/api/xrm/deals/:id", get(handlers::xrm::get_deal).put(handlers::deals_mutate::update_deal).delete(handlers::deals_mutate::delete_deal))
        .route("/api/xrm/activities", get(handlers::activities::list_activities).post(handlers::activities::create_activity))
        .route("/api/xrm/pipeline/stages", get(crate::stages::get_pipeline_stages)
            .post(crate::stages::create_stage))
        .route("/api/xrm/pipeline/stages/:id", put(crate::stages::update_stage).delete(crate::stages::delete_stage))
        .route("/api/xrm/stats", get(handlers::xrm::get_xrm_stats))
        // #2548 — auditable revenue attribution / contact-segment bridge.
        .route("/api/xrm/revenue/attribution", get(crate::revenue::api::attribution))
        .route("/api/xrm/revenue/contacts/:id/bridge", get(crate::revenue::api::contact_bridge))
        .route("/api/xrm/revenue/contacts/:id/timeline", get(crate::revenue::api::contact_timeline))
        .route("/api/xrm/search", get(ui::xrm_ui::handle_xrm_search))
        .route("/api/xrm/count", get(ui::xrm_ui::handle_xrm_count))
        .route("/api/xrm/pipeline", get(ui::xrm_ui::handle_xrm_pipeline))
        .route("/api/xrm/stats/pipeline-value", get(ui::xrm_ui::handle_xrm_stats_pipeline_value))
        .route("/api/xrm/stats/conversion-rate", get(ui::xrm_ui::handle_xrm_stats_conversion_rate))
        .route("/api/xrm/stats/avg-deal", get(ui::xrm_ui::handle_xrm_stats_avg_deal))
        .route("/api/xrm/stats/won-month", get(ui::xrm_ui::handle_xrm_stats_won_month))
        .route("/api/xrm/accounts/search", get(ui::xrm_ui::handle_xrm_accounts_search))
        .route("/api/xrm/opportunities/search", get(ui::xrm_ui::handle_xrm_opportunities_search))
        // #3328 — category taxonomy and per-category pipelines.
        .route("/api/xrm/categories", get(crate::categories::list_categories))
        .route(
            "/api/xrm/categories/:slug",
            get(crate::categories::get_category).put(crate::categories::update_category),
        )
        .route("/api/xrm/pipelines", get(crate::pipelines::list_pipelines).post(crate::pipelines::create_pipeline))
        .route("/api/xrm/pipelines/:id", get(crate::pipelines::get_pipeline))
        .route(
            "/api/xrm/pipelines/:id/stages",
            put(crate::pipelines::update_pipeline_stages),
        )
        // #3343 — pipeline/portfolio integrity audit and deterministic repair.
        .route("/api/xrm/integrity", get(crate::integrity::get_integrity))
        .route(
            "/api/xrm/integrity/repair",
            post(crate::integrity::repair_integrity),
        )
        // #3328 — content entities.
        .route("/api/xrm/ideas", get(crate::content::list_ideas).post(crate::content::create_idea))
        .route(
            "/api/xrm/ideas/:id",
            get(crate::content::get_idea)
                .put(crate::content::update_idea)
                .delete(crate::content::delete_idea),
        )
        .route("/api/xrm/content", get(crate::content::list_content).post(crate::content::create_content))
        .route(
            "/api/xrm/content/:id",
            get(crate::content::get_content)
                .put(crate::content::update_content)
                .delete(crate::content::delete_content),
        )
        .route("/api/xrm/comments", get(crate::content_meta::list_comments).post(crate::content_meta::create_comment))
        .route("/api/xrm/comments/:id", delete(crate::content_meta::delete_comment))
        .route("/api/xrm/links", get(crate::content_meta::list_links).post(crate::content_meta::create_link))
        .route("/api/xrm/tags", get(crate::content_meta::list_tags).post(crate::content_meta::create_tag))
        .route("/api/xrm/tag-links", get(crate::content_meta::list_tag_links).post(crate::content_meta::create_tag_link))
        .route("/api/xrm/events", get(crate::content_meta::list_events).post(crate::content_meta::create_event))
        // #3328 — programmes and applications.
        .route("/api/xrm/programmes", get(crate::programmes::list_programmes).post(crate::programmes::create_programme))
        .route(
            "/api/xrm/programmes/:id",
            get(crate::programmes::get_programme)
                .put(crate::programmes::update_programme)
                .delete(crate::programmes::delete_programme),
        )
        .route(
            "/api/xrm/programmes/:id/fields",
            get(crate::programmes::list_programme_fields).post(crate::programmes::create_programme_field),
        )
        .route("/api/xrm/applications", get(crate::programmes::list_applications).post(crate::programmes::create_application))
        .route("/api/xrm/applications/:id", put(crate::programmes::update_application))
        // #3328 — Intel.
        .route("/api/xrm/intel/competitors", get(crate::intel::list_competitors).post(crate::intel::create_competitor))
        .route(
            "/api/xrm/intel/competitors/:id",
            put(crate::intel::update_competitor).delete(crate::intel::delete_competitor),
        )
        .route("/api/xrm/intel/keywords", get(crate::intel::list_keywords).post(crate::intel::create_keyword))
        .route(
            "/api/xrm/intel/keywords/:id",
            put(crate::intel::update_keyword).delete(crate::intel::delete_keyword),
        )
        .route("/api/xrm/intel/tools", get(crate::intel::list_tools).post(crate::intel::create_tool))
        .route(
            "/api/xrm/intel/tools/:id",
            put(crate::intel::update_tool).delete(crate::intel::delete_tool),
        )
        .route("/api/xrm/intel/sources", get(crate::intel_signals::list_sources).post(crate::intel_signals::create_source))
        .route(
            "/api/xrm/intel/sources/:id",
            put(crate::intel_signals::update_source).delete(crate::intel_signals::delete_source),
        )
        .route("/api/xrm/intel/signals", get(crate::intel_signals::list_signals).post(crate::intel_signals::create_signal))
        .route(
            "/api/xrm/intel/signals/:id",
            put(crate::intel_signals::update_signal).delete(crate::intel_signals::delete_signal),
        )
        .route("/api/xrm/intel/links", get(crate::intel_signals::list_intel_links).post(crate::intel_signals::create_intel_link))
        // #4541 — dry-run/apply historical proposal and contract inventory.
        .route("/api/xrm/historical/import", post(crate::historical_intelligence::import_historical))
        .route("/api/xrm/historical/search", post(crate::historical_intelligence::search_historical))
        // #3330 / #3331 — form scan/map, human handoff, tricks, task queue
        // and the deterministic hunt dry-run/apply pair.
        .merge(crate::forms::routes())
}

pub fn configure_xrm_ui_routes() -> Router<Arc<CrateState>> {
    Router::new()
        .route("/api/ui/xrm/count", get(ui::xrm_ui::handle_xrm_count))
        .route("/api/ui/xrm/pipeline", get(ui::xrm_ui::handle_xrm_pipeline))
        .route("/api/ui/xrm/contacts", get(ui::xrm_ui::handle_xrm_contacts))
        .route("/api/ui/xrm/accounts", get(ui::xrm_ui::handle_xrm_accounts))
        .route("/api/ui/xrm/deals", get(ui::xrm_ui::handle_xrm_deals))
        .route("/api/ui/xrm/opportunities", get(ui::xrm_ui::handle_xrm_opportunities))
        .route("/api/ui/xrm/leads/:id", get(ui::folder_view::handle_lead_detail))
        // #1441 C1 — one detail fragment for every record type (drawer).
        .route("/api/ui/xrm/records/:entity/:id", get(ui::xrm_ui::handle_record_detail))
        // #1441 C7 — reporting: weighted forecast and funnel by source.
        .route("/api/ui/xrm/stats/forecast", get(ui::xrm_ui::handle_xrm_stats_forecast))
        .route("/api/ui/xrm/stats/funnel", get(ui::xrm_ui::handle_xrm_stats_funnel))
        .route("/api/ui/xrm/campaigns", get(ui::xrm_ui::handle_xrm_campaigns))
        .route("/api/ui/xrm/revenue/attribution", get(crate::revenue::fragment::attribution_fragment))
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
        .merge(configure_xrm_api_routes())
        .merge(configure_xrm_ui_routes())
        // #2540 — tombstoned /api/sales/* routes; only 410 + migration hint.
        .merge(configure_sales_routes())
        // #3327 — pre-#3329 /api/crm/* callers get 410 + the /api/xrm/* hint.
        .merge(crate::compat::configure_legacy_routes());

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
