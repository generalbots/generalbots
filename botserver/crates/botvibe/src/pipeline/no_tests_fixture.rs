//! Shared offline pipeline fixtures for #4457 regressions.

use super::*;
use crate::tool_executor::{ToolCategory, ToolDescriptor, ToolHandler, ToolSchema};
use crate::types::{
    DbPool, LlmConfig, VibeProgressEvent, VibeRun, VibeRunSignal, VibeToolResult,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tokio::sync::{broadcast, RwLock};

pub(super) struct CapturingState {
    pool: DbPool,
    pub(super) runs: Arc<RwLock<HashMap<Uuid, VibeRun>>>,
    events: Arc<Mutex<Vec<VibeProgressEvent>>>,
}

impl CapturingState {
    pub(super) fn new() -> Self {
        let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
            "postgres://offline/offline",
        );
        Self {
            pool: diesel::r2d2::Pool::builder()
                .connection_timeout(std::time::Duration::from_millis(50))
                .build_unchecked(manager),
            runs: Arc::new(RwLock::new(HashMap::new())),
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub(super) fn events(&self) -> Vec<VibeProgressEvent> {
        self.events
            .lock()
            .map(|events| events.clone())
            .unwrap_or_else(|e| {
                log::warn!("pipeline fixture event lock poisoned: {e}");
                Vec::new()
            })
    }
}

impl VibeState for CapturingState {
    fn db_pool(&self) -> &DbPool {
        &self.pool
    }
    fn broadcast_progress(&self, event: VibeProgressEvent) {
        if let Ok(mut events) = self.events.lock() {
            events.push(event);
        }
    }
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

pub(super) fn ok_result() -> VibeToolResult {
    VibeToolResult {
        success: true,
        data: serde_json::Value::Null,
        error: None,
        latency_ms: 0,
    }
}

pub(super) fn ok_handler() -> ToolHandler {
    Arc::new(|_, _| Box::pin(async { ok_result() }))
}

pub(super) fn recording_handler(sink: Arc<Mutex<Vec<serde_json::Value>>>) -> ToolHandler {
    Arc::new(move |args, _| {
        let sink = Arc::clone(&sink);
        Box::pin(async move {
            if let Ok(mut calls) = sink.lock() {
                calls.push(args);
            }
            ok_result()
        })
    })
}

pub(super) fn counting_test_handler(attempts: Arc<AtomicUsize>) -> ToolHandler {
    let real = crate::harness::test_tools::test_run();
    Arc::new(move |args, state| {
        attempts.fetch_add(1, Ordering::SeqCst);
        real(args, state)
    })
}

pub(super) fn fixture_descriptor(name: &str) -> ToolDescriptor {
    ToolDescriptor {
        schema: ToolSchema::new(name, "isolated pipeline fixture")
            .with_parameters(serde_json::json!({ "type": "object" })),
        category: ToolCategory::Deployment,
    }
}
