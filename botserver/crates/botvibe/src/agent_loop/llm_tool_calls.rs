//! `agent_loop::llm_tool_calls` — split per #1443 (AGENTS.md 450-line rule).

use super::*;

impl AgentLoop {
    pub(crate) async fn process_tool_call(
        &self,
        run: &mut VibeRun,
        context: &mut crate::types::VibeContext,
        extracted: &ExtractedToolCall,
        step: u32,
        max_steps: u32,
    ) -> ToolStep {
        if self.refresh_cancellation(run).await {
            return ToolStep::Skipped;
        }
        // Approval concept removed (#1400): every tool executes directly.
        // The permission mode is no longer consulted for gating; when a tool
        // fails or a real decision is needed, the agent narrates it through
        // the Vibe chat (progress events + final verdict) instead of pausing
        // the run in `awaiting_approval`.
        let mode = self.permissions.mode().await;
        let mut tool_call = VibeToolCall::new(
            run.run_id,
            extracted.tool_name.clone(),
            project_scoped_arguments(run, extracted),
            false,
        );
        tool_call.approved = true;
        let _ = mode;

        // Reject malformed model output before asking the user to approve it.
        // Feed the validation error back into the conversation so the next
        // model step can repair the call instead of waiting on useless input.
        if let Err(validation_error) = self
            .tool_executor
            .validate_arguments_scoped(
                &tool_call.tool_name,
                &tool_call.arguments,
                self.state.db_pool(),
                run.config.project_id.as_deref(),
            )
            .await
        {
            tool_call.skipped = true;
            tool_call.attempts = 0;
            tool_call.result = Some(crate::types::VibeToolResult {
                success: false,
                data: serde_json::Value::Null,
                error: Some(validation_error.clone()),
                latency_ms: 0,
            });
            context.add_assistant_message(format!(
                "Tool {} arguments were invalid: {validation_error}. Correct every required argument and retry.",
                tool_call.tool_name
            ));
            let mut metadata = std::collections::HashMap::new();
            metadata.insert("call_id".to_string(), tool_call.call_id.to_string());
            metadata.insert("outcome".to_string(), "skipped".to_string());
            metadata.insert("skipped".to_string(), "true".to_string());
            metadata.insert("reason".to_string(), "invalid_arguments".to_string());
            self.telemetry
                .record_tool_skipped(
                    run.run_id,
                    run.use_case,
                    tool_call.tool_name.clone(),
                    Some(validation_error.clone()),
                    metadata,
                )
                .await;
            run.current_operation = None;
            run.waiting_condition = Some("Waiting for model response".to_string());
            run.record_tool_call(tool_call);
            self.sync_active_run(run).await;
            self.broadcast_event(
                run,
                "tool_validation_failed",
                &format!("Invalid tool arguments: {validation_error}"),
                ((step as f64 / max_steps as f64) * 100.0) as u8,
            );
            return ToolStep::Skipped;
        }

        run.current_operation = Some(tool_call.tool_name.clone());
        run.waiting_condition = None;
        run.touch();
        self.sync_active_run(run).await;
        let mut started_metadata = std::collections::HashMap::new();
        started_metadata.insert("call_id".to_string(), tool_call.call_id.to_string());
        self.telemetry
            .record_tool_started(
                run.run_id,
                run.use_case,
                tool_call.tool_name.clone(),
                started_metadata,
            )
            .await;

        // NOTE: no placeholder ToolCallFailed record here — the real outcome
        // is recorded after execution. A pre-execution record with
        // success=false would emit a phantom tool_call_failed event for every
        // tool call (even successful ones), polluting metrics and the UI.
        self.broadcast_event(
            run,
            "executing_tool",
            &format!("Executing: {}", tool_call.tool_name),
            ((step as f64 / max_steps as f64) * 100.0) as u8,
        );
        log::info!(
            "agent_loop: run {} executing tool {} args {}",
            run.run_id,
            tool_call.tool_name,
            tool_call.arguments
        );

        // (Approval block removed (#1400) — tools always run approved.)

        let start = tokio::time::Instant::now();
        // Cap a single tool call: any handler that awaits long-running work
        // (e.g. a deployment, an incus/lifecycle step) without an internal
        // timeout cannot hold the run away from the outer run-level timeout
        // forever. Previously a wedged tool left the run silently "running"
        // until manually cancelled. On expiry the tool is recorded as failed,
        // a corrective note is fed back, and the loop continues.
        const MAX_TOOL_EXEC_SECS: u64 = 300;
        let use_case = run.use_case;
        let run_id = run.run_id;
        let executed_ok = match timeout(Duration::from_secs(MAX_TOOL_EXEC_SECS), async {
            // #1280/#2751 — deploy/domain tools are RBAC-gated downstream. The
            // tool runs server-side without a session, so stamp the initiating
            // user's id into the arguments; the handler enforces RBAC for this
            // id (never silently privileged). Any value the model supplied is
            // overwritten here.
            crate::tool_executor::stamp_acting_user(
                &tool_call.tool_name,
                &mut tool_call.arguments,
                run.user_id,
            );
            if self.active_run_cancelled(run_id).await {
                return false;
            }
            let project_id = run.config.project_id.clone();
            match self
                .tool_executor
                .execute_scoped(
                    &mut tool_call,
                    use_case,
                    self.state.as_ref(),
                    project_id.as_deref(),
                )
                .await
            {
                Ok(()) => {
                    let mut retries: u32 = 0;
                    let mut attempts: u32 = 1;
                    let retry_allowed =
                        !crate::mcp_bridge::is_remote_tool_name(&tool_call.tool_name);
                    while retry_allowed
                        && attempts < MAX_TOOL_RETRIES
                        && tool_call
                            .result
                            .as_ref()
                            .map(|r| !r.success)
                            .unwrap_or(false)
                    {
                        if self.active_run_cancelled(run_id).await {
                            break;
                        }
                        attempts += 1;
                        retries += 1;
                        context.add_assistant_message(format!(
                            "Tool {} reported failure; retry attempt {attempts}.",
                            tool_call.tool_name
                        ));
                        // vibe33 #815 — capture the retry outcome instead of
                        // dropping it: the result/telemetry must reflect the
                        // actual last attempt.
                        if let Err(e) = self
                            .tool_executor
                            .execute_scoped(
                                &mut tool_call,
                                use_case,
                                self.state.as_ref(),
                                project_id.as_deref(),
                            )
                            .await
                        {
                            warn!(
                                "Vibe run {} tool {} retry {attempts} failed: {e}",
                                run_id, tool_call.tool_name
                            );
                        }
                    }
                    tool_call.attempts = attempts;

                    let latency = start.elapsed().as_millis() as u64;
                    let success = tool_call.handler_succeeded();
                    let failure_diagnostic = tool_call.recorded_failure();
                    let result_summary = match (tool_call.result.as_ref(), success) {
                        (Some(r), true) => {
                            let data = if r.data.is_null()
                                || r.data.as_object().is_some_and(|m| m.is_empty())
                            {
                                "no data returned".to_string()
                            } else {
                                r.data.to_string()
                            };
                            format!("Success: {data}")
                        }
                        (_, false) => format!(
                            "Failed: {}",
                            failure_diagnostic
                                .as_deref()
                                .unwrap_or("unknown failure")
                        ),
                        (None, true) => "Success: no data returned".to_string(),
                    };
                    let mut metadata = std::collections::HashMap::new();
                    metadata.insert("call_id".to_string(), tool_call.call_id.to_string());
                    metadata.insert("attempts".to_string(), attempts.to_string());
                    metadata.insert("retries".to_string(), retries.to_string());
                    metadata.insert(
                        "outcome".to_string(),
                        if success { "completed" } else { "failed" }.to_string(),
                    );
                    metadata.insert(
                        "result_summary".to_string(),
                        truncate(&result_summary, 240),
                    );
                    if let Some(kind) = tool_call.recorded_failure_kind() {
                        metadata.insert("failure_kind".to_string(), kind.to_string());
                    }

                    self.telemetry
                        .record_tool_call(ToolCallRecord {
                            run_id,
                            use_case,
                            tool_name: tool_call.tool_name.clone(),
                            latency_ms: latency,
                            tokens: None,
                            cost: 0.0,
                            success,
                            error: failure_diagnostic.clone(),
                            metadata,
                        })
                        .await;
                    context.add_assistant_message(format!(
                        "Tool {} result: {}",
                        tool_call.tool_name,
                        truncate(&result_summary, MAX_TOOL_RESULT_CHARS)
                    ));
                    log::info!(
                        "agent_loop: run {} tool {} completed success={} summary={}",
                        run_id,
                        tool_call.tool_name,
                        success,
                        truncate(&result_summary, 160)
                    );
                    success
                }
                Err(e) => {
                    let latency = start.elapsed().as_millis() as u64;
                    tool_call.attempts = 1;
                    let mut metadata = std::collections::HashMap::new();
                    metadata.insert("call_id".to_string(), tool_call.call_id.to_string());
                    metadata.insert("attempts".to_string(), "1".to_string());
                    metadata.insert("retries".to_string(), "0".to_string());
                    metadata.insert("outcome".to_string(), "failed".to_string());
                    metadata.insert("failure_kind".to_string(), crate::api::dispatch_failure_kind(&e).to_string());
                    self.telemetry
                        .record_tool_call(ToolCallRecord {
                            run_id: run.run_id,
                            use_case: run.use_case,
                            tool_name: tool_call.tool_name.clone(),
                            latency_ms: latency,
                            tokens: None,
                            cost: 0.0,
                            success: false,
                            error: Some(e.clone()),
                            metadata,
                        })
                        .await;

                    tool_call.result = Some(crate::types::VibeToolResult {
                        success: false,
                        data: serde_json::json!({"error": e}),
                        error: Some(e.clone()),
                        latency_ms: latency,
                    });

                    context.add_assistant_message(format!(
                        "Tool {} failed: {e}. Continuing with next step.",
                        tool_call.tool_name
                    ));
                    log::info!(
                        "agent_loop: run {} tool {} execute-ERR: {}",
                        run_id,
                        tool_call.tool_name,
                        e
                    );
                    false
                }
            }
        })
        .await
        {
            Ok(ok) => ok,
            Err(_) => {
                // The tool hit the per-call cap. Record it as a failed call,
                // feed a corrective note back so the model stops retrying the
                // same slow step, and keep the run moving.
                let latency = start.elapsed().as_millis() as u64;
                let message = format!(
                    "Tool {} exceeded {MAX_TOOL_EXEC_SECS}s execution budget and was aborted",
                    tool_call.tool_name
                );
                warn!("Vibe run {run_id} {message}");
                tool_call.attempts = 1;
                let mut metadata = std::collections::HashMap::new();
                metadata.insert("call_id".to_string(), tool_call.call_id.to_string());
                metadata.insert("attempts".to_string(), "1".to_string());
                metadata.insert("retries".to_string(), "0".to_string());
                metadata.insert("outcome".to_string(), "failed".to_string());
                metadata.insert("timeout".to_string(), "true".to_string());
                metadata.insert("failure_kind".to_string(), "execution_failed".to_string());                self.telemetry
                    .record_tool_call(ToolCallRecord {
                        run_id,
                        use_case,
                        tool_name: tool_call.tool_name.clone(),
                        latency_ms: latency,
                        tokens: None,
                        cost: 0.0,
                        success: false,
                        error: Some(message.clone()),
                        metadata,
                    })
                    .await;
                tool_call.result = Some(crate::types::VibeToolResult {
                    success: false,
                    data: serde_json::Value::Null,
                    error: Some(message.clone()),
                    latency_ms: latency,
                });
                context.add_assistant_message(format!(
                    "{message}. Do not repeat this step; continue with a smaller, faster one instead."
                ));
                false
            }
        };

        if self.refresh_cancellation(run).await && tool_call.result.is_none() {
            return ToolStep::Skipped;
        }
        run.current_operation = None;
        run.waiting_condition = if run.state == VibeRunState::Running {
            Some("Waiting for model response".to_string())
        } else {
            None
        };
        run.record_tool_call(tool_call);
        self.sync_active_run(run).await;
        if executed_ok {
            ToolStep::Executed
        } else {
            ToolStep::Skipped
        }
    }

    pub(crate) fn broadcast_event(&self, run: &VibeRun, step: &str, message: &str, progress: u8) {
        let event = VibeProgressEvent {
            event_type: "vibe_progress".to_string(),
            run_id: run.run_id.to_string(),
            step: step.to_string(),
            message: message.to_string(),
            progress,
            total_steps: run.config.max_tool_calls as u8,
            current_step: run.tool_calls.len() as u8,
            timestamp: chrono::Utc::now().to_rfc3339(),
            stage_id: None,
            stage_name: None,
            stage_status: None,
            stage_sequence: None,
            stage_error: None,
        };
        self.state.broadcast_progress(event);
    }
}

/// The browser-selected project is authoritative. LLMs sometimes omit the
/// project argument or repeat a display label; allowing that value through
/// would make an "edit calculator" request write to another workspace.
pub(crate) fn project_scoped_arguments(
    run: &VibeRun,
    extracted: &ExtractedToolCall,
) -> serde_json::Value {
    let Some(project) = run.config.project_name.as_deref() else {
        return extracted.arguments.clone();
    };
    let mut args = extracted
        .arguments
        .as_object()
        .cloned()
        .unwrap_or_else(serde_json::Map::new);
    let tool = extracted.tool_name.as_str();
    if tool.starts_with("file/")
        || tool.starts_with("shell/")
        || tool.starts_with("git/")
        || tool.starts_with("test/")
        || tool.starts_with("logs/")
    {
        args.insert(
            "project".to_string(),
            serde_json::Value::String(project.to_string()),
        );
    }
    #[cfg(target_os = "windows")]
    if matches!(tool, "file/read" | "file/replace")
        && args
            .get("path")
            .and_then(|value| value.as_str())
            .is_none_or(path_requires_repair)
    {
        let previous_read = run.tool_calls.iter().rev().find_map(|call| {
            (call.tool_name == "file/read" && call.handler_succeeded())
            .then(|| call.arguments.get("path").and_then(|value| value.as_str()))
            .flatten()
            .filter(|path| !path_requires_repair(path))
            .map(str::to_string)
        });
        let inferred = previous_read.or_else(|| {
            crate::harness::list_rel(project, "", 0)
                .ok()
                .and_then(|entries| preferred_source_path(&entries, &run.intent))
        });
        if let Some(path) = inferred {
            args.insert("path".to_string(), serde_json::Value::String(path));
        }
    }
    if tool == "publish/project" {
        if let Some(project_id) = run.config.project_id.as_deref() {
            args.insert(
                "project_id".to_string(),
                serde_json::Value::String(project_id.to_string()),
            );
        }
    }
    serde_json::Value::Object(args)
}

/// True when the response mentions tool-call JSON keys, meaning the model
/// attempted to call tools even if the payload could not be parsed.
pub(crate) fn looks_like_tool_intent(response: &str) -> bool {
    response.contains("tool_calls") || response.contains("tool_name")
}
