use crate::handlers::integrations_etl_handlers;
use crate::handlers::integrations_handlers;
use crate::handlers::*;
use crate::state::AppState;
use axum::{
    routing::{delete, get, post},
    Router,
};
use botsecurity_core::upload_policy;
use std::sync::Arc;

const API_SOURCES_KB: &str = "/api/sources/kb";
const API_SOURCES_SKILLS: &str = "/api/sources/skills";
const API_SOURCES_MCP: &str = "/api/sources/mcp";
const API_UI_SOURCES: &str = "/api/ui/sources";
const API_INTEGRATIONS: &str = "/api/integrations";

pub fn configure_sources_api_routes() -> Router<Arc<AppState>> {
    let m365_routes = crate::routes_m365::configure_m365_api_routes();

    let kb_routes =
        Router::new()
            .route(
                "/",
                get(handle_list_sources).post(handle_upload_document).layer(
                    upload_policy::body_limit(upload_policy::UploadClass::KnowledgeBase),
                ),
            )
            .route("/query", axum::routing::post(handle_query_knowledge_base))
            .route("/reindex", axum::routing::post(handle_reindex_sources))
            .route("/stats", get(handle_get_stats))
            .route("/:id", get(handle_get_source).delete(handle_delete_source));

    let mcp_routes = Router::new()
        .route(
            "/",
            get(handle_list_mcp_servers_json).post(handle_add_mcp_server),
        )
        .route("/scan", axum::routing::post(handle_scan_mcp_directory))
        .route("/examples", get(handle_get_mcp_examples))
        .route("/tools", get(handle_list_all_tools))
        .route(
            "/:name",
            get(handle_get_mcp_server)
                .put(handle_update_mcp_server)
                .delete(handle_delete_mcp_server),
        )
        .route("/:name/test", axum::routing::post(handle_test_mcp_server))
        .route("/:name/tools", get(handle_list_mcp_server_tools))
        .route("/:name/ui", get(handle_mcp_ui_catalog))
        .route("/:name/ui/:index", get(handle_mcp_ui_preview))
        .route(
            "/:name/enable",
            axum::routing::post(handle_enable_mcp_server),
        )
        .route(
            "/:name/disable",
            axum::routing::post(handle_disable_mcp_server),
        );

    let skill_routes = Router::new()
        .route("/", get(handle_list_skills).post(handle_install_skill))
        .route("/:id", delete(uninstall_skill))
        .route("/:id/enable", axum::routing::post(enable_skill))
        .route("/:id/disable", axum::routing::post(disable_skill))
        // #3090 — the learning loop. A proposal is derived and reviewed before
        // anything is stored; editing / disabling / deleting a learned skill
        // stays on the package routes above.
        .route(
            "/learned",
            get(crate::skills_learning::handlers::list_learned_skills),
        )
        .route(
            "/proposals",
            axum::routing::post(crate::skills_learning::handlers::propose_skill),
        )
        .route(
            "/proposals/accept",
            axum::routing::post(crate::skills_learning::handlers::accept_proposal),
        );

    let ui_sources_routes = Router::new()
        .route("/repositories", get(handle_list_repositories))
        .route(
            "/repositories/:id/connect",
            axum::routing::post(handle_connect_repository),
        )
        .route(
            "/repositories/:id/disconnect",
            axum::routing::post(handle_disconnect_repository),
        )
        .route("/apps", get(handle_list_apps))
        .route("/prompts", get(handle_prompts))
        .route("/prompts/save", post(handle_prompts_save))
        .route("/templates", get(handle_templates))
        .route("/news", get(handle_news))
        .route("/mcp-servers", get(handle_mcp_servers))
        .route("/mcp/add-from-catalog", post(handle_add_from_catalog))
        .route("/llm-tools", get(handle_llm_tools))
        .route("/models", get(handle_models))
        .route("/search", get(handle_search))
        .route("/mentions", get(handle_mentions_autocomplete))
        .route("/api-keys", get(handle_list_api_keys))
        .route("/api-keys", axum::routing::post(handle_add_api_key))
        .route(
            "/api-keys/:id",
            axum::routing::delete(handle_delete_api_key),
        )
        .route(
            "/accounts",
            get(accounts_handlers::handle_list_accounts_htmx),
        )
        .route(
            "/accounts/add",
            post(accounts_handlers::handle_add_imap_account),
        )
        .route(
            "/accounts/:id/remove",
            delete(accounts_handlers::handle_delete_account),
        );

    let integrations_routes = Router::new()
        .route(
            "/connectors/templates",
            get(integrations_handlers::handle_list_connector_templates),
        )
        .route(
            "/connectors",
            get(integrations_handlers::handle_list_connectors)
                .post(integrations_handlers::handle_create_connector),
        )
        .route(
            "/connectors/:id/connect",
            post(integrations_handlers::handle_connect_connector),
        )
        .route(
            "/connectors/:id/test",
            post(integrations_handlers::handle_test_connector),
        )
        .route(
            "/connectors/:id/sync",
            post(integrations_handlers::handle_sync_connector),
        )
        .route(
            "/connectors/:id/disconnect",
            delete(integrations_handlers::handle_disconnect_connector),
        )
        .route(
            "/etl",
            get(integrations_etl_handlers::handle_list_etl_jobs)
                .post(integrations_etl_handlers::handle_create_etl_job),
        )
        .route(
            "/etl/:id/run",
            post(integrations_etl_handlers::handle_run_etl_job),
        )
        .route(
            "/etl/:id",
            delete(integrations_etl_handlers::handle_delete_etl_job),
        );

    Router::new()
        .nest(API_SOURCES_SKILLS, skill_routes)
        .nest(API_SOURCES_KB, kb_routes)
        .nest(API_SOURCES_MCP, mcp_routes)
        .nest(API_UI_SOURCES, ui_sources_routes)
        .nest(API_INTEGRATIONS, integrations_routes)
        .merge(crate::ui::configure_sources_ui_routes())
        .merge(m365_routes)
}
