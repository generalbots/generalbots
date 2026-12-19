//! Shared isolated workspace and mock state helpers for #4458 contract tests.

use crate::tool_executor::VibeToolExecutor;
use crate::types::{
    DbPool, LlmConfig, VibeProgressEvent, VibeRun, VibeRunSignal, VibeState, VibeToolCall,
    VibeToolResult, VibeUseCase,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use uuid::Uuid;

pub(super) struct MockState {
    runs: Arc<RwLock<HashMap<Uuid, VibeRun>>>,
}

impl MockState {
    pub(super) fn new() -> Self {
        Self {
            runs: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

impl VibeState for MockState {
    fn db_pool(&self) -> &DbPool {
        unreachable!("db_pool is not exercised by the harness command matrix")
    }
    fn broadcast_progress(&self, _event: VibeProgressEvent) {}
    fn progress_sender(&self) -> Option<&broadcast::Sender<VibeProgressEvent>> {
        None
    }
    fn active_runs(&self) -> &Arc<RwLock<HashMap<Uuid, VibeRun>>> {
        &self.runs
    }
    fn run_signal_sender(&self) -> Option<&broadcast::Sender<VibeRunSignal>> {
        None
    }
    fn llm_config(&self, _bot_id: &Uuid) -> Option<LlmConfig> {
        None
    }
}

pub(super) struct WorkspaceFixture {
    pub(super) root: PathBuf,
    previous: Option<PathBuf>,
}

impl WorkspaceFixture {
    pub(super) fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join(format!("vibe-4458-{label}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create isolated workspace root");
        let previous = crate::harness::set_workspace_root(&root);
        Self { root, previous }
    }
}

impl Drop for WorkspaceFixture {
    fn drop(&mut self) {
        crate::harness::restore_workspace_root(self.previous.take());
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub(super) fn wrong_value(spec: &Value) -> Value {
    if spec.get("enum").is_some() {
        return json!(true);
    }
    match spec.get("type").and_then(Value::as_str) {
        Some("string") => json!(42),
        Some("integer") => json!("not-an-integer"),
        Some("number") => json!("not-a-number"),
        Some("boolean") => json!("not-a-boolean"),
        Some("array") => json!("not-an-array"),
        Some("object") => json!("not-an-object"),
        _ => json!(true),
    }
}

pub(super) async fn invoke(executor: &VibeToolExecutor, name: &str, args: Value) -> VibeToolResult {
    let state = MockState::new();
    let mut call = VibeToolCall::new(Uuid::nil(), name.to_string(), args, false);
    executor
        .execute(&mut call, VibeUseCase::SoftwareDevelopment, &state)
        .await
        .unwrap_or_else(|error| panic!("{name} dispatch failed: {error}"));
    call.result
        .unwrap_or_else(|| panic!("{name} did not record a result"))
}

