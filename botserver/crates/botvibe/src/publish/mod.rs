//! Split from `publish.rs` per #1443 (AGENTS.md 450-line rule).
//! #757 — `publish_project` Vibe tool.
//!
//! Puts a project onto a live environment: ensures the target env VM
//! (#744), calls the deployment API (`/api/deployment/deploy`) so an Incus
//! container (or Caddy route) is raised, optionally binds a custom domain,
//! and records the deployment in the project payload (deployment history —
//! #772 reads the same records).

mod budget;
mod collect;
mod publish_entry;
mod publish_flow;
mod site;
#[cfg(test)]
mod tests;

use crate::domains::{BindDomainRequest, ProjectDomains};
use crate::harness;
use crate::projects::{Project, ProjectRegistry};
use crate::tool_executor::{ToolHandler, ToolSchema};
use crate::types::DbPool;
use crate::types::{VibeState, VibeToolResult, VibeUseCase};
use crate::vm_lifecycle::{CreateVmRequest, VmLifecycle};
use axum::extract::{Extension, Path as AxumPath};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::Router;
use diesel::RunQueryDsl;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

#[cfg(not(target_os = "windows"))]
pub(crate) use collect::api_base;
pub use budget::PayloadFile;
pub(crate) use budget::{
    check_payload_budget, format_payload_diagnostics, static_site_budget, BudgetViolation,
    PayloadFileMeta, STATIC_SITE_MAX_BYTES, STATIC_SITE_MAX_FILES,
    STATIC_SITE_MAX_SINGLE_FILE_BYTES,
};
pub use collect::publish_project_tool;
pub(crate) use collect::{
    collect_workspace_payload, probe_workspace_files, site_workspace_budget, walk_workspace,
    PUBLISH_DEFAULT_ENV,
};
pub(crate) use publish_entry::do_publish;
#[cfg(not(target_os = "windows"))]
pub(crate) use publish_flow::start_prod_app;
pub(crate) use publish_flow::SitePublish;
pub(crate) use site::{collect_workspace_files, production_approved};
pub use site::{
    publish_project_schema, publish_router, published_domain, PUBLISH_PRODUCTION_STAMP,
};
