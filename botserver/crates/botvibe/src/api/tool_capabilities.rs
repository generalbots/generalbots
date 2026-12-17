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
                    tool: None,
                    result: None,
                    latency_ms: None,
                    failure_kind: None,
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
    api.state.persist_run(&current_run);

    for (index, tool_call) in tool_calls.iter().enumerate() {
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
        let (failure_kind, failure) = if !tool_call.approved && tool_call.requires_approval {
            let error = "tool requires interactive approval; it was not executed".to_string();
            owned.attempts = 0;
            owned.result = Some(crate::types::VibeToolResult {
                success: false,
                data: serde_json::Value::Null,
                error: Some(error.clone()),
                latency_ms: 0,
            });
            (Some("refused"), Some(error))
        } else {
            let dispatch = api
                .tool_executor
                .execute_scoped(
                    &mut owned,
                    use_case,
                    state_clone.as_ref(),
                    project_id.as_deref(),
                )
                .await;
            match dispatch {
                Ok(()) => match owned.recorded_failure() {
                    Some(error) => {
                        let kind = if owned.result.is_some() {
                            "handler_failed"
                        } else {
                            "missing_result"
                        };
                        (Some(kind), Some(error))
                    }
                    None => (None, None),
                },
                Err(error) => {
                    let latency_ms = owned
                        .result
                        .as_ref()
                        .map(|recorded| recorded.latency_ms)
                        .unwrap_or_else(|| started.elapsed().as_millis() as u64);
                    if owned.result.is_none() {
                        owned.result = Some(crate::types::VibeToolResult {
                            success: false,
                            data: serde_json::Value::Null,
                            error: Some(error.clone()),
                            latency_ms,
                        });
                    }
                    (Some(dispatch_failure_kind(&error)), Some(error))
                }
            }
        };
        let latency_ms = owned
            .result
            .as_ref()
            .map(|recorded| recorded.latency_ms)
            .unwrap_or_else(|| started.elapsed().as_millis() as u64);
        let success = failure.is_none() && owned.handler_succeeded();
        let recorded_error = failure.clone();
        let call_id = owned.call_id.to_string();
        let result_payload = owned
            .result
            .as_ref()
            .map(|recorded| recorded.data.clone())
            .unwrap_or(serde_json::Value::Null);
        if let Some(call) = current_run.tool_calls.get_mut(index) {
            *call = owned;
            call.attempts = call.attempts.max(1);
        }
        if !success {
            // Dependent calls after a failed step never execute; keep them
            // visible as skipped rather than as missing results.
            for pending in current_run.tool_calls.iter_mut().skip(index + 1) {
                pending.skipped = true;
                pending.attempts = 0;
            }
        }
        let mut metadata = std::collections::HashMap::new();
        metadata.insert("call_id".to_string(), call_id);
        metadata.insert(
            "outcome".to_string(),
            if success { "completed" } else { "failed" }.to_string(),
        );
        if let Some(kind) = failure_kind {
            metadata.insert("failure_kind".to_string(), kind.to_string());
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
                metadata,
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
        api.state.persist_run(&current_run);

        if !success {
            let message = failure.unwrap_or_else(|| {
                format!("tool '{}' did not record a successful result", tool_call.tool_name)
            });
            error!("Vibe run {run_id} tool '{}' failed: {message}", tool_call.tool_name);
            current_run.transition(VibeRunState::Failed);
            let error_text = format!("Tool '{}' failed: {message}", tool_call.tool_name);
            current_run.error = Some(error_text.clone());
            current_run.current_operation = None;
            current_run.waiting_condition = None;
            if let Err(e) = api.runs_store.save_run(&current_run) {
                error!("Vibe: persist failed run {run_id} failed: {e}");
            }
            api.state.persist_run(&current_run);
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
                error: Some(error_text),
                tool: Some(tool_call.tool_name.clone()),
                result: Some(result_payload),
                latency_ms: Some(latency_ms),
                failure_kind: failure_kind.map(str::to_string),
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
    api.state.persist_run(&current_run);
    let last_call = current_run.tool_calls.last();
    let tool = last_call.map(|call| call.tool_name.clone());
    let result = last_call.and_then(|call| {
        call.result
            .as_ref()
            .map(|recorded| recorded.data.clone())
    });
    let latency_ms = last_call.and_then(|call| {
        call.result
            .as_ref()
            .map(|recorded| recorded.latency_ms)
    });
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
        tool,
        result,
        latency_ms,
        failure_kind: None,
    })
}
