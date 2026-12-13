use axum::{
    routing::{delete, get, post},
    Router,
};
use std::sync::Arc;

use crate::handlers::*;
use crate::unified_inbox;
use crate::threading;
use crate::thread_actions;
use crate::search_handler;
use crate::draft_handler;

pub fn configure(state: Arc<crate::models::AppState>) -> Router {
    let router = Router::new()
        .route("/api/email/accounts", get(account_list::list_email_accounts))
        .route("/api/email/accounts/add", post(accounts::add_email_account))
        .route("/api/email/accounts/:account_id/oauth", post(accounts::connect_account_oauth))
        .route("/api/email/accounts/:account_id", delete(accounts::delete_email_account))
        // Mailbox OAuth2 consent flow (Microsoft 365, Outlook.com, Gmail). The
        // callback is reached by a browser redirect from the provider and is
        // authenticated by its signed `state`, not by a bearer token.
        .route("/api/email/oauth/start", post(oauth::start_mail_oauth))
        .route("/api/email/oauth/callback", get(oauth::mail_oauth_callback))
        .route("/api/email/list", post(messages::list_emails))
        .route("/api/email/send", post(messages::send_email))
        // #3298 — what the outbound spool still holds, with each message's
        // waiting time and next retry. Answers 503 (not an empty list) when the
        // spool cannot be read.
        .route("/api/email/queue", get(messages::queue_status))
        .route("/api/email/draft", post(messages::save_draft))
        .route("/api/email/bulk/archive", post(messages::archive_emails_bulk))
        .route("/api/email/bulk/mark-read", post(messages::mark_emails_read_bulk))
        .route("/api/email/bulk/delete", post(messages::delete_emails_bulk))
        .route("/api/email/labels", post(messages::create_label))
        .route("/api/email/bulk/add-label", post(messages::add_label_to_emails_bulk))
        .route("/api/email/rules", post(htmx::create_rule))
        .route("/api/email/templates", post(htmx::create_template))
        .route("/api/email/folders/:account_id", get(messages::list_folders))
        .route("/api/email/latest", get(tracking::get_latest_email))
        .route("/api/email/campaign/:campaign_id", get(tracking::get_email))
        .route("/api/email/campaign/:campaign_id/:email", post(tracking::track_click))
        .route("/api/email/tracking/pixel/:tracking_id", get(tracking::serve_tracking_pixel))
        .route("/api/email/tracking/status/:tracking_id", get(tracking::get_tracking_status))
        .route("/api/email/tracking/list", get(tracking::list_sent_emails_tracking))
        .route("/api/email/tracking/stats", get(tracking::get_tracking_stats))
        // #3468 — administrator configuration check plus the sender's two
        // privacy controls: revoke a token or delete the retained metadata.
        .route("/api/email/tracking/preview", get(tracking::preview_tracking))
        .route(
            "/api/email/tracking/:tracking_id/revoke",
            post(tracking::revoke_tracking),
        )
        .route("/api/email/tracking/:tracking_id", delete(tracking::delete_tracking))
        .route("/api/ui/email/accounts", get(accounts::list_email_accounts_htmx))
        .route("/api/ui/email/list", get(htmx::list_emails_htmx))
        .route("/api/ui/email/folders", get(htmx::list_folders_htmx))
        .route("/api/ui/email/compose", get(htmx::compose_email_htmx))
        .route("/api/ui/email/content/:id", get(htmx::get_email_content_htmx))
        // #3075 D4 — downloads the stored part of a received or sent message.
        .route(
            "/api/ui/email/:id/attachment/:index",
            get(crate::attachments::download_attachment),
        )
        .route("/api/ui/email/:id/delete", delete(htmx::delete_email_htmx))
        .route("/api/ui/email/labels", get(htmx::list_labels_htmx))
        .route("/api/ui/email/templates", get(htmx::list_templates_htmx))
        .route("/api/ui/email/signatures", get(htmx::list_signatures_htmx))
        .route("/api/ui/email/rules", get(htmx::list_rules_htmx))
        .route("/api/ui/email/search", get(htmx::search_emails_htmx))
        .route("/api/ui/email/unified-list", get(unified_inbox::list_unified_inbox))
        .route("/api/ui/email/unified-stats", get(unified_inbox::unified_stats))
        .route("/api/ui/email/search-all", get(search_handler::search_emails))
        // #3232 — one conversation per row; the pane groups by the same
        // contract and the actions apply to every message of the thread.
        .route("/api/ui/email/thread/:thread_id", get(threading::get_thread))
        .route(
            "/api/ui/email/thread/:thread_id/read",
            post(thread_actions::mark_thread_read),
        )
        .route(
            "/api/ui/email/thread/:thread_id/flag",
            post(thread_actions::flag_thread),
        )
        .route(
            "/api/ui/email/thread/:thread_id/archive",
            post(thread_actions::archive_thread),
        )
        .route("/api/email/draft/auto", post(draft_handler::upsert_draft))
        // #3483 — reopen a saved draft instead of losing it on close.
        .route("/api/email/draft/:id", get(draft_handler::get_draft))
        .route("/api/ui/email/auto-responder", post(htmx::save_auto_responder))
        .route("/api/features/:org_id/enabled", get(integration::get_feature_flags))
        .route("/api/ai/extract-lead", post(integration::extract_lead_from_email))
        .route("/api/xrm/contact/by-email/:email", get(integration::get_xrm_context_by_email))
        .route("/api/email/xrm/link", post(integration::link_email_to_crm))
        .route("/api/ai/categorize-email", post(integration::categorize_email))
        .route("/api/ai/generate-reply", post(integration::generate_smart_reply))
        .route("/api/email/refine-draft", post(integration::handle_refine_draft))
        .route("/api/email/meeting/resolve", post(integration::handle_resolve_meeting))
        .route("/api/email/snooze", post(snooze::snooze_emails))
        .route("/api/email/snoozed", get(snooze::get_snoozed_emails))
        .route("/api/email/nudges", post(nudges::check_nudges))
        .route("/api/email/nudge/dismiss", post(nudges::dismiss_nudge))
        .route("/api/email/flag", post(flags::flag_for_followup))
        .route("/api/email/flag/clear", post(flags::clear_flag))
        .route("/api/email/signatures", get(signatures::list_signatures).post(signatures::create_signature))
        .route("/api/email/signatures/default", get(signatures::get_default_signature))
        // #3484 — validates the vector source and flattens the JPEG; stores nothing.
        .route("/api/email/signatures/render", post(signatures::render_signature))
        .route("/api/email/signatures/:id", get(signatures::get_signature).put(signatures::update_signature).delete(signatures::delete_signature));

    // #3206 — the stale-list banner's Retry action: one sync pass for the
    // caller's mailbox, then the same list fragment. The sync worker only
    // exists in the `mail` build.
    #[cfg(feature = "mail")]
    let router = router.route(
        "/api/email/accounts/:account_id/sync",
        post(messages::sync_account_now),
    );

    router.with_state(state)
}
