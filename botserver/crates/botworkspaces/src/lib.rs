use axum::{
    extract::{Path, Query},
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::{delete, get, post, put},
    Json, Router,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use uuid::Uuid;

pub use botlib::db_pool::DbPool;

pub mod scope;

// Canonical definitions live in `botschema::workspaces` (#1497).
pub use botschema::{
    aiworkspace_comments, aiworkspace_members, aiworkspace_page_versions, aiworkspace_pages,
    aiworkspaces,
};

pub type GetDefaultBotFn = fn(&mut diesel::PgConnection) -> Uuid;

#[derive(Debug, Clone)]
pub struct WorkspacesState {
    pub pool: Arc<DbPool>,
    pub get_default_bot: GetDefaultBotFn,
}

// Canonical definition lives in `botschema` (#1497).
pub use botschema::bots;

pub use scope::WorkspaceScope;

// #1370 — this crate root used to be a 4055-line file. It is split by
// responsibility: models (DB rows), domain (API types), dto (converters and
// request payloads), handlers (REST), pages/page_ops (page logic), blocks /
// block_ops (block builder), collaboration / transform (realtime editing),
// ui* (HTMX fragments). The public surface is unchanged: the glob re-exports
// below expose exactly the items that were public before the split.
mod access;
mod block_ops;
#[cfg(test)]
mod block_ops_tests;
mod blocks;
mod collaboration;
mod domain;
#[cfg(test)]
mod domain_tests;
mod dto;
mod handlers;
mod handlers_collab;
mod handlers_pages;
mod models;
mod org_home;
mod page_move;
#[cfg(test)]
#[path = "page_move_tests.rs"]
mod page_move_tests;
mod page_ops;
#[cfg(test)]
mod page_ops_tests;
mod pages;
#[cfg(test)]
#[path = "pages_tests.rs"]
mod pages_tests;
pub mod seed;
mod seed_db;
#[cfg(test)]
mod seed_tests;
mod search;
mod storage_ext;
mod transform;
#[cfg(test)]
mod transform_tests;
mod ui;
mod ui_current;
mod ui_extra;
mod ui_forms;
mod ui_views;

pub(crate) use access::*;
pub use block_ops::*;
pub use blocks::*;
pub use collaboration::*;
pub use domain::*;
pub use dto::*;
// The REST handlers were private before the split; keep them crate-visible.
pub(crate) use handlers::*;
pub(crate) use handlers_collab::*;
pub(crate) use handlers_pages::*;
pub use models::*;
pub(crate) use org_home::*;
pub use page_move::*;
pub use page_ops::*;
pub use pages::*;
pub(crate) use search::*;
pub use seed::*;
pub use seed_db::seed_sample_workspace;
pub(crate) use storage_ext::*;
pub use transform::*;
pub use ui::*;
pub use ui_current::*;
pub use ui_extra::*;
pub use ui_forms::*;
pub use ui_views::*;
pub fn configure_workspaces_routes() -> Router<Arc<WorkspacesState>> {
    Router::new()
        .route("/api/workspaces", get(list_workspaces).post(create_workspace))
        .route(
            "/api/workspaces/:workspace_id",
            get(get_workspace).put(update_workspace).delete(delete_workspace),
        )
        .route(
            "/api/workspaces/:workspace_id/pages",
            get(list_pages).post(create_page),
        )
        .route("/api/workspaces/:workspace_id/members", post(add_member))
        .route(
            "/api/workspaces/:workspace_id/members/:user_id",
            delete(remove_member),
        )
        .route(
            "/api/workspaces/:workspace_id/org-home",
            post(workspace_org_home_seed),
        )
        .route(
            "/api/workspaces/:workspace_id/landing",
            put(workspace_landing_update),
        )
        .route("/api/workspaces/:workspace_id/search", get(search_pages))
        .route(
            "/api/pages/:page_id",
            get(get_page).put(update_page).delete(delete_page),
        )
        .route(
            "/api/pages/:page_id/comments",
            get(list_comments).post(create_comment),
        )
        .route(
            "/api/pages/:page_id/comments/:comment_id",
            delete(delete_comment),
        )
        .route(
            "/api/pages/:page_id/comments/:comment_id/resolve",
            put(resolve_comment),
        )
        .route("/api/pages/:page_id/versions", get(list_page_versions))
        .route(
            "/api/pages/:page_id/versions/:version_id/restore",
            post(restore_page_version),
        )
        .route("/api/workspaces/commands", get(get_slash_commands_handler))
}

