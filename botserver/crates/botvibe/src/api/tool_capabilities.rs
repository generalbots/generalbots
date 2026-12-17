//! `api::tool_capabilities` — split per #1443 (AGENTS.md 450-line rule).

use super::*;
use crate::telemetry::ToolCallRecord;

#[derive(Debug, Default, Deserialize)]
pub(crate) struct ScopedToolsQuery {
    pub(crate) project_id: Option<String>,
}

pub(crate) async fn list_capabilities_for_use_case(
    Extension(api): Extension<Arc<VibeApiInner>>,
    Path(use_case): Path<String>,
    Query(query): Query<ScopedToolsQuery>,
) -> impl IntoResponse {
    let uc = parse_use_case(&use_case).unwrap_or(VibeUseCase::SoftwareDevelopment);
    let tools = api
        .tool_executor
        .list_tools_scoped(api.state.db_pool(), query.project_id.as_deref())
        .await;
    let capabilities = crate::capability_registry::build_capabilities(&tools);
    let filtered = crate::capability_registry::capabilities_for(&capabilities, uc);
    Json(CapabilitiesResponse {
        success: true,
        capabilities: filtered,
        error: None,
    })
}

pub(crate) async fn list_tools_for_use_case(
    Extension(api): Extension<Arc<VibeApiInner>>,
    Path(use_case): Path<String>,
    Query(query): Query<ScopedToolsQuery>,
) -> impl IntoResponse {
    let uc = parse_use_case(&use_case).unwrap_or(VibeUseCase::SoftwareDevelopment);
    let tools = api
        .tool_executor
        .list_tools_for_use_case_scoped(
            api.state.db_pool(),
            query.project_id.as_deref(),
            uc,
        )
        .await;
    Json(ListToolsResponse { tools })
}

pub(crate) async fn execute_run(
    Extension(api): Extension<Arc<VibeApiInner>>,
    Path(run_id): Path<Uuid>,
) -> impl IntoResponse {
    let run = {
        let runs = api.runs.read().await;
        match runs.get(&run_id).cloned() {
            Some(r) => r,
            None => {
                return Json(ActionResponse {
                    success: false,
                    message: None,
                    error: Some("Run not found".to_string()),
                });
            }
        }
    };

    let use_case = run.use_case;
    // #2751 — the run's user is server-recorded at creation; stamp it on every
    // project-admin tool before execution so a stored client payload can never
    // supply its own acting user.
    let acting_user = run.user_id;
    let project_id = run.config.project_id.clone();
    let tool_calls = run.tool_calls.clone();
    let state_clone = api.state.clone();
    let mut current_run = run;
    current_run.transition(VibeRunState::Running);
    current_run.current_operation = None;
    current_run.waiting_condition = Some("Waiting for model response".to_string());
    current_run.touch();
    {
        let mut state_runs = api.state.active_runs().write().await;
        state_runs.insert(run_id, current_run.clone());
    }
    if let Err(e) = api.runs_store.save_run(&current_run) {
        error!("Vibe: persist running run {run_id} failed: {e}");
    }

    for (index, tool_call) in tool_calls.iter().enumerate() {
        if !tool_call.approved && tool_call.requires_approval {
            return Json(ActionResponse {
                success: false,
                message: Some("Approval required".to_string()),
                error: None,
            });
        }

        let mut owned = tool_call.clone();
        crate::tool_executor::stamp_acting_user(
            &owned.tool_name,
            &mut owned.arguments,
            acting_user,
        );
        current_run.current_operation = Some(owned.tool_name.clone());
        current_run.waiting_condition = None;
        current_run.touch();
        {
            let mut state_runs = api.state.active_runs().write().await;
            state_runs.insert(run_id, current_run.clone());
        }
        let started = std::time::Instant::now();
        let dispatch = api
            .tool_executor
            .execute_scoped(
                &mut owned,
                use_case,
                state_clone.as_ref(),
                project_id.as_deref(),
            )
            .await;
        let latency_ms = owned
            .result
            .as_ref()
            .map(|recorded| recorded.latency_ms)
            .unwrap_or_else(|| started.elapsed().as_millis() as u64);
        let failure = match dispatch {
            Ok(()) => owned.recorded_failure(),
            Err(error) => Some(error),
        };
        let success = failure.is_none() && owned.handler_succeeded();
        let recorded_error = failure.clone();
        if let Some(call) = current_run.tool_calls.get_mut(index) {
            *call = owned;
            call.attempts = call.attempts.max(1);
        }
        api.telemetry
            .record_tool_call(ToolCallRecord {
                run_id,
                use_case,
                tool_name: tool_call.tool_name.clone(),
                latency_ms,
                tokens: None,
                cost: 0.0,
                success,
                error: recorded_error.clone(),
                metadata: std::collections::HashMap::new(),
            })
            .await;
        current_run.current_operation = None;
        current_run.waiting_condition = Some("Waiting for model response".to_string());
        current_run.touch();
        {
            let mut state_runs = api.state.active_runs().write().await;
            state_runs.insert(run_id, current_run.clone());
        }
        if let Err(e) = api.runs_store.save_run(&current_run) {
            error!("Vibe: persist run {run_id} after tool result failed: {e}");
        }

        if !success {
            let message = failure.unwrap_or_else(|| {
                format!("tool '{}' did not record a successful result", tool_call.tool_name)
            });
            error!("Vibe run {run_id} tool '{}' failed: {message}", tool_call.tool_name);
            current_run.transition(VibeRunState::Failed);
            current_run.error = Some(format!(
                "Tool '{}' failed: {message}",
                tool_call.tool_name
            ));
            current_run.current_operation = None;
            current_run.waiting_condition = None;
            if let Err(e) = api.runs_store.save_run(&current_run) {
                error!("Vibe: persist failed run {run_id} failed: {e}");
            }
            {
                let mut runs = api.runs.write().await;
                runs.insert(run_id, current_run.clone());
            }
            {
                let mut state_runs = api.state.active_runs().write().await;
                state_runs.insert(run_id, current_run);
            }
            return Json(ActionResponse {
                success: false,
                message: None,
                error: Some(format!(
                    "Tool '{}' failed: {message}",
                    tool_call.tool_name
                )),
            });
        }
        info!("Tool {} executed successfully", tool_call.tool_name);
    }

    current_run.transition(VibeRunState::Completed);
    current_run.error = None;
    current_run.current_operation = None;
    current_run.waiting_condition = None;
    if let Err(e) = api.runs_store.save_run(&current_run) {
        error!("Vibe: persist completed run {run_id} failed: {e}");
    }
    {
        let mut runs = api.runs.write().await;
        runs.insert(run_id, current_run.clone());
    }
    {
        let mut state_runs = api.state.active_runs().write().await;
        state_runs.insert(run_id, current_run);
    }
    Json(ActionResponse {
        success: true,
        message: Some("Run executed".to_string()),
        error: None,
    })
}
