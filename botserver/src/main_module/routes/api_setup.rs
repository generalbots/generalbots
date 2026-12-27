use axum::{
    routing::{get, post},
    Router,
};
use botcore::shared::state::AppState;
use botcore::urls::ApiUrls;
use std::sync::Arc;

pub fn setup_api_routes() -> Router<Arc<AppState>> {
    let mut api_router = Router::new()
        // Opt-in peer-network foundation (#1864). The handlers themselves
        // return `peer_network_disabled` until GB_PEER_NETWORK opts in.
        .merge(super::peer_network::configure_peer_routes())
        // #2756 — public and liveness-only. `?deep=1` is downgraded in the
        // handler; never route this to `readiness_response()`. Dependency
        // probes, build metadata and admission telemetry belong only on the
        // authenticated `/ready` route below. #3162 — the one exception is the
        // bounded, cached Vault probe, so `/health` reports `vault: sealed`
        // with a 503 instead of a constant 200 during a secrets outage.
        .route("/health", get(crate::health_check_simple))
        // #3162 — the deep readiness map is reachable on the deployed edge as
        // `/api/ready`. Every public host proxies only `/api/*` (and `/ws`) to
        // botserver, so an unprefixed `/ready` is answered by the static UI
        // server with 404 while `/api/health` works. The unprefixed `/ready`
        // stays mounted as the loopback alias the desktop sidecar probes
        // (`botapp/src/desktop/sidecar/probe.rs:16`) and the runbook uses.
        // Neither path is in the anonymous list: the payload carries build
        // metadata and admission telemetry (#2756, #2757), so a caller must
        // present a token. Load balancers use the public `/api/health`.
        .route("/api/ready", get(crate::main_module::health_ready))
        .route("/ready", get(crate::main_module::health_ready))
        .route(ApiUrls::HEALTH, get(crate::health_check))
        .route("/api/config/reload", post(botcore::config_reload::reload_config))
        .route("/api/product", get(super::product_handlers::get_product_config))
        .route(
            "/api/appearance",
            get(super::appearance::handle_get_appearance)
                .put(super::appearance::handle_put_appearance),
        )
        .route(
            "/api/settings/chat-profile",
            get(super::chat_profile::get).put(super::chat_profile::put),
        )
        .route(
            "/api/settings/custom-instructions",
            get(super::custom_instructions::handle_get).put(super::custom_instructions::handle_put),
        )
        .route(
            "/api/settings/sample",
            get(super::sample_settings::handle_get).put(super::sample_settings::handle_put),
        )
        .route("/api/settings/sample/preview", get(super::sample_settings::handle_preview))
        .route("/api/settings/sample/sign-in", post(super::sample_settings::handle_sign_in))
        .route("/api/settings/sample/runs/:run/status", get(super::sample_settings::handle_run_status))
        .route("/api/settings/sample/runs/:run/participants/:id/credentials", post(super::sample_settings::handle_credentials))
        .route("/api/settings/sample/runs/:run/participants/:id/revoke", post(super::sample_settings::handle_revoke))
        .route("/api/settings/sample/runs/:run/reset", post(super::sample_settings::handle_reset))
        .route("/api/settings/sample/runs/:run/records", get(super::sample_settings::handle_records))
        .route("/api/settings/sample/runs/:run/records/:key/transition", post(super::sample_settings::handle_transition))
        .route("/api/settings/sample/runs/:run/drive", get(super::sample_settings::handle_drive_list))
        .route("/api/settings/sample/runs/:run/drive/content", get(super::sample_settings::handle_drive_content))
        .route("/api/settings/sample/runs/:run/drive/update", post(super::sample_settings::handle_drive_update))
        .route("/api/settings/sample/runs/:run/events", get(super::sample_settings::handle_events))
        .route("/api/manifest", get(super::product_handlers::get_workspace_manifest))
        .route("/api/whats-new", get(super::product_handlers::get_whats_new))
        // #2723 — public, read-only advisory API. Handlers serve the canonical
        // records from botlib; anonymous access is declared in
        // botsecurity-auth's routes_public.rs.
        .route("/api/advisories", get(super::advisories::list))
        .route("/api/advisories/:id", get(super::advisories::get))
        .route("/api/client-errors", post(crate::receive_client_errors))
        .route(
            "/api/desktop/activity",
            get(super::desktop_status::activity),
        )
        .route("/api/bot/config", get(crate::core::bot::get_bot_config))
        .route(
            "/api/bot/public",
            get(crate::core::bot::get_public_bot_config),
        )
        .route("/api/weather", get(crate::weather::weather))
        // Live voice: one authenticated socket bridged to BotModels'
        // /v1/audio/duplex (binary PCM both ways, barge-in control frames).
        .route("/api/speech/duplex", get(super::speech_duplex::duplex))
        .route(
            "/api/bots/:bot_name/access",
            get(crate::core::bot::check_access_handler),
        )
        .route(
            ApiUrls::SESSIONS,
            post(crate::core::session::create_session),
        )
        .route(
            ApiUrls::SESSION_START,
            post(crate::core::session::start_session),
        )
        .route(ApiUrls::WS, get(crate::core::bot::websocket_handler))
        .route(
            "/ws/:bot_name",
            get(crate::core::bot::websocket_handler_with_bot),
        )
        // AutoTask progress stream — botui proxies /ws/task-progress[/:task_id]
        // here (issue #1266: the endpoint was missing so every client dial
        // failed and progress events never reached the UI).
        .route(
            "/ws/task-progress",
            get(super::task_progress_ws::task_progress_ws),
        )
        .route(
            "/ws/task-progress/:task_id",
            get(super::task_progress_ws::task_progress_ws_with_id),
        )
        .route(
            "/ws/free-router",
            get(super::free_router_ws::free_router_ws),
        );

    #[cfg(feature = "drive")]
    {
        use crate::security::rbac_middleware::require_admin_middleware;
        use axum::routing::{delete as axum_delete, get as axum_get, post as axum_post};

        // Admin-only drive routes (bot management)
        let admin_drive_routes = axum::Router::new()
            .route(
                "/api/files/bots",
                axum_post(crate::drive::drive_handlers::create_bot),
            )
            .route(
                "/api/files/bots/delete",
                axum_post(crate::drive::drive_handlers::delete_bot),
            )
            .layer(axum::middleware::from_fn(require_admin_middleware));
        api_router = api_router.merge(admin_drive_routes);
        api_router = api_router.merge(botdrive::gbarchive::configure());

        // Regular authenticated drive routes
        api_router = api_router
            // The handler filters this discovery list by the caller's tenant.
            // My Files needs it for ordinary signed-in users as well.
            .route(
                "/api/files/buckets",
                axum_get(crate::drive::drive_handlers::list_buckets),
            )
            .route(
                "/api/files/list",
                axum_get(crate::drive::drive_handlers::list_files),
            )
            // #2928 — authoritative bucket for a bot: the Drive UI calls this
            // instead of fabricating `{bot}.gbai` for an org-owned bot.
            .route(
                "/api/files/bucket",
                axum_get(crate::drive::drive_handlers::resolve_drive_bucket),
            )
            .route(
                "/api/files/quota",
                axum_get(crate::drive::drive_handlers::quota),
            )
            .route(
                "/api/files/recent",
                axum_get(crate::drive::drive_handlers::recent_files),
            )
            .route(
                "/api/files/search",
                axum_get(crate::drive::drive_handlers::search_files),
            )
            .route(
                "/api/files/export",
                axum_post(crate::drive::drive_handlers::export_archive),
            )
            // #4663 — archive inspection, extraction and ZIP compression.
            .route(
                "/api/files/archive",
                axum_get(crate::drive::drive_handlers::archive_list),
            )
            .route(
                "/api/files/archive/entry",
                axum_get(crate::drive::drive_handlers::archive_entry),
            )
            .route(
                "/api/files/archive/formats",
                axum_get(crate::drive::drive_handlers::archive_formats),
            )
            .route(
                "/api/files/archive/extract",
                axum_post(crate::drive::drive_handlers::archive_extract),
            )
            .route(
                "/api/files/archive/extract-entry",
                axum_post(crate::drive::drive_handlers::archive_extract_entry),
            )
            .route(
                "/api/files/archive/compress",
                axum_post(crate::drive::drive_handlers::archive_compress),
            )
            .route("/api/files/metadata", axum_get(crate::drive::drive_handlers::file_metadata_get).post(crate::drive::drive_handlers::file_metadata))
            .route(
                "/api/files/write",
                axum_post(crate::drive::drive_handlers::upload_file_to_drive).layer(
                    botsecurity_core::upload_policy::body_limit(
                        botsecurity_core::upload_policy::UploadClass::Drive,
                    ),
                ),
            )
            .route(
                "/api/files/versions/list",
                axum_post(crate::drive::drive_handlers::list_versions),
            )
            .route(
                "/api/files/versions/restore",
                axum_post(crate::drive::drive_handlers::restore_version),
            )
            .route(
                "/api/files/read",
                axum_post(crate::drive::drive_handlers::read_file),
            )
            .route(
                "/api/files/download",
                axum_post(crate::drive::drive_handlers::download_file),
            )
            // #1955 — local sync manager: rsync jobs owned by the server.
            .route(
                "/api/drive/sync/jobs",
                axum_get(crate::main_module::routes::drive_sync::list_jobs),
            )
            .route(
                "/api/drive/sync/jobs",
                axum_post(crate::main_module::routes::drive_sync::create_job),
            )
            .route(
                "/api/drive/sync/jobs/:id",
                axum_post(crate::main_module::routes::drive_sync::update_job),
            )
            .route(
                "/api/drive/sync/jobs/:id",
                axum_delete(crate::main_module::routes::drive_sync::delete_job),
            )
            .route(
                "/api/drive/sync/jobs/:id/run",
                axum_post(crate::main_module::routes::drive_sync::run_job),
            )
            .route(
                "/api/drive/sync/jobs/:id/conflicts",
                axum_get(crate::main_module::routes::drive_sync::list_conflicts),
            )
            .route(
                "/api/drive/sync/jobs/:id/resolve",
                axum_post(crate::main_module::routes::drive_sync::resolve_conflict),
            )
            .route(
                "/api/drive/sync/status",
                axum_get(crate::main_module::routes::drive_sync::status),
            )
            .route(
                "/api/files/download-binary",
                axum_post(crate::drive::drive_handlers::download_file_binary),
            )
            .route(
                "/api/files/download-inline",
                axum_post(crate::drive::drive_handlers::download_file_inline),
            )
            .route(
                "/api/files/delete",
                axum_post(crate::drive::drive_handlers::delete_file),
            )
            .route(
                "/api/files/createFolder",
                axum_post(crate::drive::drive_handlers::create_folder),
            )
            .route(
                "/api/files/copy",
                axum_post(crate::drive::drive_handlers::copy_file),
            )
            .route(
                "/api/files/move",
                axum_post(crate::drive::drive_handlers::move_file),
            )
            .route(
                "/api/files/open",
                axum_post(crate::drive::drive_handlers::open_file),
            )
            .route(
                "/api/files/ai/chat",
                axum_post(crate::drive::drive_handlers::ai_chat_handler),
            )
            .route(
                "/api/files/favorite",
                axum_get(crate::drive::drive_handlers::list_favorites),
            )
            .route(
                "/api/files/favorite/toggle",
                axum_post(crate::drive::drive_handlers::toggle_star),
            )
            .route(
                "/api/files/shared",
                axum_get(crate::drive::drive_handlers::list_shared),
            )
            .route(
                "/api/files/share",
                axum_post(crate::drive::drive_handlers::share_folder),
            )
            .route(
                "/api/files/share/recipients",
                axum_get(crate::drive::drive_handlers::list_share_recipients),
            )
            .route(
                "/api/files/share/email/accounts",
                axum_get(crate::drive::drive_handlers::share_email_accounts),
            )
            .route(
                "/api/files/share/email",
                axum_post(crate::drive::drive_handlers::send_share_email),
            )
            .route(
                "/api/files/trash",
                axum_get(crate::drive::drive_handlers::list_trash),
            )
            .route(
                "/api/files/trash/move",
                axum_post(crate::drive::drive_handlers::trash_file),
            )
            .route(
                "/api/files/trash/restore",
                axum_post(crate::drive::drive_handlers::restore_trash),
            )
            .route(
                "/api/files/trash/preview",
                axum_post(crate::drive::drive_handlers::preview_restore),
            )
            .route(
                "/api/files/trash/empty",
                axum_post(crate::drive::drive_handlers::empty_trash),
            )
            .route(
                "/api/files/upload-binary",
                axum_post(crate::drive::drive_handlers::upload_file_binary).layer(
                    botsecurity_core::upload_policy::body_limit(
                        botsecurity_core::upload_policy::UploadClass::Drive,
                    ),
                ),
            )
            // Public share links (token-based). The download endpoint is
            // registered here but served anonymously via the
            // /api/files/public allowlist in security_setup.rs.
            .route(
                "/api/files/share-link",
                axum_post(crate::drive::drive_handlers::create_public_link),
            )
            .route(
                "/api/files/share-links",
                axum_get(crate::drive::drive_handlers::list_public_links),
            )
            .route(
                "/api/files/revoke-link",
                axum_post(crate::drive::drive_handlers::revoke_public_link),
            )
            .route(
                "/api/files/public/:token",
                axum_get(crate::drive::drive_handlers::public_link_download),
            )
            .route(
                "/api/agent/drive/conversations",
                axum_get(super::agent_drive_files::list_conversation_folders),
            )
            .route(
                "/api/agent/drive/file",
                axum_get(super::agent_drive_files::conversation_file),
            );
        #[cfg(feature = "agent-vm")]
        {
            api_router = api_router
                .route(
                    "/api/agent/drive/save",
                    axum_post(super::agent_drive::save_output),
                )
                .route(
                    "/api/agent/drive/share",
                    axum_post(super::agent_drive::share_output),
                );
        }
    }

    api_router = api_router.route(
        ApiUrls::AUTH,
        get(super::anonymous_auth::anonymous_auth_handler),
    );

    // External drives (OneDrive / Google Drive) — the Drive app's External tab.
    // Merged here (not in the feature-gated drive block) because the backing
    // tables are created at boot regardless of the `drive` feature.
    api_router = api_router.merge(botdrive::external::routes::configure());
    #[cfg(feature = "llm")]
    {
        api_router = api_router.merge(super::llm_limits::router());
    }
    // Subscription accounts run inside the agent workspace.
    #[cfg(feature = "agent-vm")]
    {
        api_router = api_router.merge(crate::main_module::routes::ai_accounts::router());
        api_router = api_router.merge(crate::main_module::routes::subscription_llm::router());
    }

    // Public catalog API — no auth required (before auth middleware)
    api_router = api_router.merge(super::catalog::configure_catalog_routes());
    // Scale role/cluster administration surface (#4567/#4572).
    api_router = api_router.merge(super::scale::router());

    api_router
}

pub fn add_base_api_routes(mut api_router: Router<Arc<AppState>>) -> Router<Arc<AppState>> {
    use super::cloud_sso_handler::{handle_cloud_sso, handle_suite_sso, handle_unified_login};
    use super::org_handlers::*;

    // Cross-app collaboration layer (threaded comments, reactions, presence).
    api_router = api_router.merge(super::collab_routes::configure_collab_routes());
    // #3038 — server-backed sticky notes shared through collab grants.
    api_router = api_router.merge(super::notes_routes::configure_notes_routes());

    #[cfg(feature = "directory")]
    {
        api_router = api_router.nest("/api/auth", crate::directory::auth_routes::configure());
    }
    api_router = api_router
        .route("/api/auth/suite-sso", get(handle_suite_sso))
        .route("/api/auth/cloud-sso", post(handle_cloud_sso))
        .route("/api/auth/unified-login", post(handle_unified_login))
        .route(
            "/api/organizations/current",
            get(handle_get_organization)
                .put(handle_update_organization)
                .post(handle_update_organization)
                .delete(handle_delete_organization),
        )
        .route("/api/organizations", post(handle_create_organization))
        .route(
            "/api/organizations/current/settings",
            get(handle_get_org_settings),
        )
        .route(
            "/api/organizations/current/stats",
            get(handle_get_org_stats),
        )
        .route(
            "/api/organizations/current/contact",
            post(handle_update_organization_contact),
        )
        .route(
            "/api/organizations/current/branding",
            post(handle_update_organization_branding),
        )
        .route(
            "/api/organizations/current/audit",
            get(handle_get_org_audit),
        )
        .route(
            "/api/organizations/current/export",
            get(handle_export_org_data),
        );
    #[cfg(feature = "directory")]
    {
        api_router = api_router.route(
            "/api/admin/migrate/office365",
            post(handle_office365_migration),
        );
    }
    // #2624 — admin-only by the /api/admin/** RBAC rule; counts only.
    api_router = api_router.route(
        "/api/admin/dlp/violations",
        get(super::dlp_admin::handle_dlp_violations),
    );
    api_router = api_router.route(
        "/api/admin/prompt-security/signals",
        get(super::dlp_admin::handle_prompt_security_signals),
    );
    api_router
}
