//! Split from `api.rs` per #1443 (AGENTS.md 450-line rule).

mod core;
mod mcp;
mod metrics;
mod run;
mod run_metrics;
mod run_ownership;
mod run_snapshot;
mod retry;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod mcp_surface_tests;
#[cfg(test)]
mod mcp_registry_tests;
#[cfg(test)]
mod mcp_http_test_support;
#[cfg(test)]
mod mcp_http_tests;
#[cfg(test)]
mod mcp_http_lifecycle_tests;
#[cfg(test)]
mod tool_failure_tests;
#[cfg(test)]
mod tool_outcome_tests;
#[cfg(test)]
mod retry_tests;
#[cfg(test)]
mod run_status_tests;
#[cfg(test)]
mod tests;
mod tool_capabilities;
mod tools;

use crate::agent_loop::AgentLoop;
use crate::pipeline::{
    PipelineEngine, PipelineRunContext, PipelineStageReport, RunPipeline, StageStatus,
};
use crate::projects::{CreateProjectRequest, ProjectRegistryRef};
use crate::prompt_manager::VibePromptManager;
use crate::telemetry::VibeTelemetry;
use crate::tool_executor::{ToolDescriptor, VibeToolExecutor};
use crate::types::{
    VibeProgressEvent, VibeRun, VibeRunConfig, VibeRunState, VibeState, VibeUseCase,
};
use axum::{
    extract::{Extension, Path, Query},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use diesel::prelude::*;
use log::{error, info, warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

pub(crate) use core::{dispatch_failure_kind, parse_site_env_param, parse_use_case, SiteEnvQuery};
pub use core::{ActionResponse, CancelRunRequest, CapabilitiesResponse, PipelineQuery};
pub(crate) use metrics::create_run;
pub use metrics::{CreateRunResponse, ListRunsQuery, MetricsResponse};
pub use run::PipelineResponse;
pub(crate) use run::{
    bot_accessible_to_user, get_pipeline, get_run_events, list_runs, preferred_run_bot_id,
    resolve_effective_bot_id, resolve_project, truncate_chars, UnpublishSiteRequest,
    MAX_INTENT_CHARS, MAX_TIMEOUT_SECONDS,
};
pub(crate) use run_metrics::{
    cancel_run, get_global_metrics, get_run, get_run_metrics, promote_project_site,
    rollback_project_site, unpublish_project_site,
};
pub(crate) use run_ownership::{caller_run_scope, load_owned_run, run_not_found};
pub(crate) use tool_capabilities::{
    execute_run, list_capabilities_for_use_case, list_tools_for_use_case, ScopedToolsQuery,
};
#[cfg(test)]
pub(crate) use tools::rebuild_run_map;
pub(crate) use tools::{is_modifying_intent, run_to_response, VibeApiInner, MAX_TOOL_CALLS};
pub use tools::{
    router, CreateRunRequest, GetRunResponse, ListToolsResponse, VibeApiDeps, VibeSecurityDeps,
};
