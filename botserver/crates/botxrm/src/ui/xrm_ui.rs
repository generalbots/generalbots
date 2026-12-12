//! #1441 — XRM HTMX fragment surface.
//!
//! The handlers live in `fragments/` (grids, search, stats, campaigns, record
//! detail); this module keeps the historical `ui::xrm_ui::*` paths working so
//! the router registration and any other caller stay unchanged.

pub use super::fragments::campaigns::handle_xrm_campaigns;
pub use super::fragments::lists::{handle_xrm_accounts, handle_xrm_contacts};
pub use super::fragments::pipeline_lists::{handle_xrm_deals, handle_xrm_opportunities};
pub use super::fragments::record_detail::handle_record_detail;
pub use super::fragments::search::{
    handle_xrm_accounts_search, handle_xrm_contacts_search, handle_xrm_opportunities_search,
    handle_xrm_search,
};
// #3083 — visibility-scoped recipient suggestions for the Mail composer.
pub use super::fragments::recipient_suggestions::handle_xrm_recipient_suggestions;
pub use super::fragments::stats::{
    handle_xrm_count, handle_xrm_pipeline, handle_xrm_stats_avg_deal,
    handle_xrm_stats_conversion_rate, handle_xrm_stats_funnel, handle_xrm_stats_forecast,
    handle_xrm_stats_pipeline_value, handle_xrm_stats_won_month,
};
