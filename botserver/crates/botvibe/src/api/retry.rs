//! Explicit retry for an incomplete Vibe run (#4335).
//!
//! Retrying never rewrites, clears or replays the earlier run: the original
//! run keeps its tool history and results, the child run copies the same
//! configured budget (including `max_tool_calls` and `budget_cents`), links
//! back through `config.retry_of`, and starts with empty execution history so
//! side-effectful calls are not automatically re-dispatched by the retry
//! itself.

use super::*;
use axum::extract::Path;
use axum::Json;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct RetryRunResponse {
    pub success: bool,
    pub previous_run_id: Uuid,
    pub run_id: Option<Uuid>,
    pub state: String,
    pub max_tool_calls: u32,
    pub preserved_tool_calls: usize,
    pub skipped_tool_calls: Vec<String>,
    pub error: Option<String>,
}

/// Builds the child run for an explicit retry without touching the source run
/// or raising its configured budget. Pure so the retry contract is testable
/// without executing model calls.
pub(crate) fn prepare_retry_run(
    source: &VibeRun,
    user: &AuthenticatedUser,
) -> Result<VibeRun, String> {
    if source.user_id != user.user_id {
        return Err("Run not found".to_string());
    }
    match source.state {
        VibeRunState::Failed | VibeRunState::Cancelled => {}
        VibeRunState::Completed => {
            return Err("Run already completed; nothing to retry".to_string());
        }
        _ => {
            return Err("Run is still active; wait or cancel it before retrying".to_string());
        }
    }
    let mut config = source.config.clone();
    config.retry_of = Some(source.run_id);
    Ok(VibeRun::new(
        source.bot_id,
        source.session_id,
        source.user_id,
        source.intent.clone(),
        config,
    ))
}

pub(crate) async fn retry_run(
    Extension(api): Extension<Arc<VibeApiInner>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(run_id): Path<Uuid>,
) -> Json<RetryRunResponse> {
    let live = {
        let active = api.state.active_runs().read().await;
        active.get(&run_id).cloned()
    };
    let live = match live {
        Some(run) => Some(run),
        None => {
            let runs = api.runs.read().await;
            runs.get(&run_id).cloned()
        }
    };
    let source = live.or_else(|| api.runs_store.get_run(run_id));
    let Some(source) = source else {
        return Json(RetryRunResponse {
            success: false,
            previous_run_id: run_id,
            run_id: None,
            state: "not_found".to_string(),
            max_tool_calls: 0,
            preserved_tool_calls: 0,
            skipped_tool_calls: Vec::new(),
            error: Some("Run not found".to_string()),
        });
    };
    let previous_run_id = source.run_id;
    let max_tool_calls = source.config.max_tool_calls;
    let preserved_tool_calls = source.tool_calls.len();
    let skipped_tool_calls = source.skipped_tool_calls.clone();
    let state_before = source.state.to_string();
    let mut child = match prepare_retry_run(&source, &user) {
        Ok(child) => child,
        Err(error) => {
            return Json(RetryRunResponse {
                success: false,
                previous_run_id,
                run_id: None,
                state: state_before,
                max_tool_calls,
                preserved_tool_calls,
                skipped_tool_calls,
                error: Some(error),
            });
        }
    };
    let child_id = child.run_id;
    let child_state = child.state.to_string();
    let retry_max_tool_calls = child.config.max_tool_calls;
    if let Err(e) = api.runs_store.save_run(&child) {
        error!("Vibe: persist retry run {child_id} failed: {e}");
    }
    api.telemetry.record_run_start(&child).await;
    {
        let mut runs = api.runs.write().await;
        runs.insert(child_id, child.clone());
    }
    {
        let mut active = api.state.active_runs().write().await;
        active.insert(child_id, child.clone());
    }
    let api_clone = api.clone();
    let agent_loop = Arc::new(
        AgentLoop::new(
            api.prompt_manager.clone(),
            api.tool_executor.clone(),
            api.telemetry.clone(),
            api.state.clone(),
        )
        .with_security(api.permissions.clone(), api.skills.clone()),
    );
    tokio::spawn(async move {
        let mut run = child;
        run.transition(VibeRunState::Running);
        {
            let mut runs = api_clone.runs.write().await;
            runs.insert(child_id, run.clone());
        }
        {
            let mut active = api_clone.state.active_runs().write().await;
            active.insert(child_id, run.clone());
        }
        if super::run_metrics::active_run_cancelled(api_clone.state.as_ref(), child_id).await {
            run.transition(VibeRunState::Cancelled);
        }
        if !run.state.is_terminal() {
            agent_loop.execute_run(&mut run).await;
        }
        if let Err(e) = api_clone.runs_store.save_run(&run) {
            error!("Vibe: persist retried run {child_id} failed: {e}");
        }
        let final_run = run.clone();
        {
            let mut runs = api_clone.runs.write().await;
            runs.insert(child_id, run);
        }
        {
            let mut active = api_clone.state.active_runs().write().await;
            active.insert(child_id, final_run);
        }
    });
    info!("Vibe run {previous_run_id} explicitly retried as {child_id}");
    Json(RetryRunResponse {
        success: true,
        previous_run_id,
        run_id: Some(child_id),
        state: child_state,
        max_tool_calls: retry_max_tool_calls,
        preserved_tool_calls,
        skipped_tool_calls,
        error: None,
    })
}
