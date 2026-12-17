//! Shared deterministic test fixtures for the Vibe MCP/tool/run surfaces
//! (#4335/#4336/#4337). Compiled only under `#[cfg(test)]`.

use super::*;
use super::mcp::VibeMcpQuery;
use super::tools::{DirectToolParams, DirectToolRequest};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use crate::permissions::PermissionEngine;
use crate::projects::ProjectRegistry;
use crate::prompt_manager::VibePromptManager;
use crate::rbac::ProjectRbac;
use crate::run_store::VibeRunStore;
use crate::skills::SkillStore;
use crate::telemetry::VibeTelemetry;
use crate::tool_executor::{ToolDescriptor, ToolRegistry, VibeToolExecutor};
use crate::types::{
    DbPool, LlmConfig, VibeProgressEvent, VibeRun, VibeRunSignal, VibeState,
};
use axum::body::Bytes;
use axum::extract::{Extension, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

pub(crate) struct TestState {
    pub(crate) pool: DbPool,
    pub(crate) runs: Arc<RwLock<HashMap<Uuid, VibeRun>>>,
    pub(crate) events: std::sync::Mutex<Vec<VibeProgressEvent>>,
    pub(crate) persisted: std::sync::Mutex<Vec<VibeRun>>,
}

impl TestState {
    pub(crate) fn new() -> Self {
        Self {
            pool: detached_pool(),
            runs: Arc::new(RwLock::new(HashMap::new())),
            events: std::sync::Mutex::new(Vec::new()),
            persisted: std::sync::Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn events_snapshot(&self) -> Vec<VibeProgressEvent> {
        self.events
            .lock()
            .map(|events| events.clone())
            .unwrap_or_default()
    }

    pub(crate) fn persisted_for(&self, run_id: Uuid) -> Vec<VibeRun> {
        self.persisted
            .lock()
            .map(|runs| {
                runs.iter()
                    .filter(|run| run.run_id == run_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl VibeState for TestState {
    fn db_pool(&self) -> &DbPool {
        &self.pool
    }

    fn broadcast_progress(&self, event: VibeProgressEvent) {
        if let Ok(mut events) = self.events.lock() {
            events.push(event);
        }
    }

    fn progress_sender(&self) -> Option<&tokio::sync::broadcast::Sender<VibeProgressEvent>> {
        None
    }

    fn active_runs(&self) -> &Arc<RwLock<HashMap<Uuid, VibeRun>>> {
        &self.runs
    }

    fn persist_run(&self, run: &VibeRun) {
        if let Ok(mut persisted) = self.persisted.lock() {
            persisted.push(run.clone());
        }
    }

    fn run_signal_sender(
        &self,
    ) -> Option<&tokio::sync::broadcast::Sender<VibeRunSignal>> {
        None
    }

    fn llm_config(&self, _bot_id: &Uuid) -> Option<LlmConfig> {
        None
    }
}

/// Detached pool: `build_unchecked` never opens a connection, and the short
/// timeout keeps DB-backed best-effort persistence paths from stalling tests.
pub(crate) fn detached_pool() -> DbPool {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://fixture:fixture@127.0.0.1:1/fixture",
    );
    diesel::r2d2::Pool::builder()
        .connection_timeout(std::time::Duration::from_millis(50))
        .build_unchecked(manager)
}

pub(crate) struct TestWorkspace {
    root: std::path::PathBuf,
    previous: Option<std::path::PathBuf>,
}

impl TestWorkspace {
    pub(crate) fn new() -> Self {
        let root = std::env::temp_dir().join(format!("vibe-wave1-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create temp workspace root");
        let previous = crate::harness::set_workspace_root(&root);
        Self { root, previous }
    }

    pub(crate) fn seed_file(&self, project: &str, content: &str) {
        crate::harness::ensure_workspace(project).expect("ensure fixture workspace");
        crate::harness::write_rel_file(project, "README.md", content.as_bytes())
            .expect("write fixture file");
    }
}

impl Drop for TestWorkspace {
    fn drop(&mut self) {
        crate::harness::restore_workspace_root(self.previous.take());
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub(crate) struct TestHarness {
    pub(crate) api: Arc<VibeApiInner>,
    pub(crate) state: Arc<TestState>,
    pub(crate) telemetry: Arc<VibeTelemetry>,
    pub(crate) registry: Arc<ToolRegistry>,
    pub(crate) executor: Arc<VibeToolExecutor>,
}

pub(crate) fn test_user() -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "fixture-user".to_string())
}

pub(crate) fn test_harness() -> TestHarness {
    let state = Arc::new(TestState::new());
    let pool = state.pool.clone();
    let registry = Arc::new(ToolRegistry::new());
    let executor = Arc::new(VibeToolExecutor::new(registry.clone()));
    let telemetry = Arc::new(VibeTelemetry::new());
    let api = Arc::new(VibeApiInner {
        state: state.clone(),
        prompt_manager: Arc::new(VibePromptManager::new()),
        tool_executor: executor.clone(),
        telemetry: telemetry.clone(),
        permissions: Arc::new(PermissionEngine::new()),
        skills: Arc::new(SkillStore::new()),
        runs: Arc::new(RwLock::new(HashMap::new())),
        runs_store: VibeRunStore::new(pool.clone()),
        project_registry: Arc::new(ProjectRegistry::new(pool.clone())),
        project_rbac: ProjectRbac::new(pool),
        project_locks: Arc::new(crate::project_locks::ProjectLockRegistry::new()),
    });
    TestHarness {
        api,
        state,
        telemetry,
        registry,
        executor,
    }
}

pub(crate) async fn read_json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read response body");
    if bytes.is_empty() {
        return (status, Value::Null);
    }
    let value = serde_json::from_slice(&bytes).expect("parse JSON response");
    (status, value)
}

pub(crate) async fn mcp_rpc(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    query: VibeMcpQuery,
    payload: Value,
) -> (StatusCode, Option<Value>) {
    let response = super::mcp::vibe_mcp_rpc(
        Extension(harness.api.clone()),
        Extension(user.clone()),
        Query(query),
        Bytes::from(payload.to_string()),
    )
    .await;
    let (status, value) = read_json(response).await;
    if value.is_null() {
        (status, None)
    } else {
        (status, Some(value))
    }
}

pub(crate) fn rpc_request(id: Value, method: &str, params: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    })
}

pub(crate) async fn mcp_rpc_scoped(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    project: Option<&str>,
    project_id: Option<&str>,
    use_case: Option<&str>,
    payload: Value,
) -> (StatusCode, Option<Value>) {
    mcp_rpc(
        harness,
        user,
        VibeMcpQuery {
            project: project.map(str::to_string),
            project_id: project_id.map(str::to_string),
            use_case: use_case.map(str::to_string),
        },
        payload,
    )
    .await
}

pub(crate) fn seed_scoped_project(name: &str, branch_id: Uuid) -> crate::projects::Project {
    super::mcp::register_test_project_in_branch(name, branch_id)
}

pub(crate) fn seed_project_role(
    project_id: Uuid,
    user_id: Uuid,
    role: crate::rbac::ProjectRole,
) {
    super::mcp::register_test_project_role(project_id, user_id, role);
}

pub(crate) async fn direct_tool_call(
    harness: &TestHarness,
    user: &AuthenticatedUser,
    tool_name: &str,
    arguments: Value,
) -> (StatusCode, Value) {
    let response = super::tools::execute_tool_direct(
        Extension(harness.api.clone()),
        Extension(user.clone()),
        Query(DirectToolParams {
            name: tool_name.to_string(),
        }),
        Json(DirectToolRequest { arguments }),
    )
    .await;
    read_json(response).await
}

pub(crate) async fn rest_list_tools(harness: &TestHarness) -> Vec<ToolDescriptor> {
    let response = super::tools::list_tools(
        Extension(harness.api.clone()),
        Query(ScopedToolsQuery { project_id: None }),
    )
    .await
    .into_response();
    let (_, value) = read_json(response).await;
    serde_json::from_value(value["tools"].clone()).expect("parse REST tool list")
}

pub(crate) fn find_run_tool<'a>(
    events: &'a [crate::types::VibeTelemetryEvent],
    tool_name: &str,
) -> Option<&'a crate::types::VibeTelemetryEvent> {
    events
        .iter()
        .find(|event| event.tool_name.as_deref() == Some(tool_name))
}
