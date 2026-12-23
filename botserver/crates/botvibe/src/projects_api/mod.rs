//! Split from `projects_api.rs` per #1443 (AGENTS.md 450-line rule).
//! #743 — REST surface for the Vibe project registry. Handlers are thin:
//! validation + delegation to `ProjectRegistry`; errors are sanitized.
//! #768 — every mutation is gated by per-project RBAC: create grants the
//! creator `owner`; update requires `developer+`; delete requires `owner`.

mod branches;
pub(crate) mod checkout;
mod limits;
mod preview_html;
mod preview_html_markup;
mod projects;
mod serve;
mod workspace;
mod workspace_files;
mod workspace_preview;
mod workspace_run_tier;
pub(crate) mod workspace_run_tier_plan;
mod workspace_serve;

use crate::harness;
use crate::metering::VMetering;
use crate::projects::{
    CreateProjectRequest, ListProjectsQuery, Project, ProjectRegistryRef, UpdateProjectRequest,
};
use crate::rbac::{ProjectRbac, ProjectRole};
use crate::vm_lifecycle::VmLifecycle;
use axum::{
    extract::{Extension, Path, Query},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use botsecurity_auth::auth_api::types::{AuthenticatedUser, Role};
use diesel::{OptionalExtension, RunQueryDsl};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

pub use branches::ProjectResponse;
pub(crate) use branches::{
    delete_project, list_project_branches, list_projects, resolve_org_branch, switch_project_branch,
};
pub use limits::PolicyResponse;
pub(crate) use limits::{get_policy, get_project_limits, put_policy, put_project_limits};
pub use projects::DeleteProjectQuery;
pub(crate) use projects::{
    deleted, err_response, forbidden, history_resp, ok_project, ok_projects, project_run_port,
    project_run_port_for_name, vm_cleanup_pending, ApiResult, CreatePrRequest, ExportFile,
    ExportResponse, HistoryRunRow,
    HistoryTotalsRow, OneRow, ProjectHistoryResponse, ProjectRunRow, ProjectTokenTotals,
    VmPreviewQuery, DEV_VM_PORT_MAX, DEV_VM_PORT_MIN,
};
pub(crate) use serve::{
    default_gateway_ip, serve_inject_token, serve_mime_for, ServeQuery,
};
pub use workspace::{
    projects_router, WorkspaceFileQuery, WorkspaceFilesResponse, WriteWorkspaceFileRequest,
};
pub(crate) use workspace::{workspace_key, ws_ok};
pub use workspace_files::RunProjectQuery;
pub(crate) use workspace_files::{
    classify_workspace_error, create_project_pr, export_project, list_project_files,
    read_project_file, run_project_app, ws_error, ws_forbidden,
};
pub(crate) use workspace_preview::{preview_vm_app, resolve_iframe_user, run_website_via_proxy};
pub(crate) use workspace_serve::{project_run_history, serve_project_file, write_project_file};
