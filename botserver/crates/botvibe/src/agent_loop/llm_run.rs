//! `agent_loop::llm_run` — split per #1443 (AGENTS.md 450-line rule).

use super::*;

impl AgentLoop {
    pub(crate) async fn run_loop(
        &self,
        run: &mut VibeRun,
        max_steps: u32,
        deadline: tokio::time::Instant,
    ) {
        if self.refresh_cancellation(run).await {
            return;
        }
        let mut context =
            self.prompt_manager
                .build_context(run.use_case, &run.config.lang, &run.intent, &[]);
        context.run_id = run.run_id;
        if let Some(project) = run.config.project_name.as_deref() {
            context.system_prompt.push_str(&format!(
                "\\n\\nACTIVE VIBE PROJECT: {project}. For every file, shell, git, test, and log tool call, use this exact project value; never use a server path or another project."
            ));
        }

        // Unambiguous local Windows maintenance actions must not wait for
        // skill grounding or depend on a small model producing valid JSON.
        // They still pass through process_tool_call, which enforces project
        // scoping, approval, permissions, telemetry, and tool result checks.
        let local_tool_call = {
            let (_, _, api_url) = self.resolve_llm(run);
            Self::local_deterministic_tool_response(&api_url, run)
                .and_then(|response| self.parse_tool_calls(&response).into_iter().next())
        };
        if let Some(tool_call) = local_tool_call {
            if self.refresh_cancellation(run).await {
                return;
            }
            self.broadcast_event(run, "thinking", "Preparing local project action", 5);
            match self
                .process_tool_call(run, &mut context, &tool_call, 0, max_steps)
                .await
            {
                ToolStep::Executed | ToolStep::Skipped => {
                    self.finish_truthfully(run, "Local project action completed", None)
                        .await;
                }
            }
            return;
        }

        let triggered = self.skills.auto_trigger(&run.intent).await;
        let grounding_refs: Vec<String> = triggered.iter().map(|s| s.content.clone()).collect();

        // #3246 — the unknown-model price fallback comes from the project
        // record / branch policy; read once per run, not once per LLM call.
        let cost_fallback_per_1m =
            crate::policy::for_run(self.state.db_pool(), run.config.project_id.as_deref())
                .llm_cost_per_1m_tokens;

        // #1446 G8 — the planner sidecar was a pure REST router the loop
        // never called; the loop now decomposes the intent planner-style
        // with the run's own LLM and injects the steps as guidance. On
        // planner failure (or timeout) the normal loop path continues
        // unchanged. A reached budget stops before this paid request (#4515).
        match self
            .inject_planner_guidance(run, &mut context, cost_fallback_per_1m)
            .await
        {
            Ok(()) => {}
            Err(LlmCallError::BudgetReached) => {
                self.finish_budget_reached(
                    run,
                    "planning and all remaining agent steps including workspace review (self-verification)",
                    None,
                )
                .await;
                return;
            }
            Err(LlmCallError::Failed(error)) => {
                log::debug!(
                    "Vibe run {}: planner decomposition skipped: {error}",
                    run.run_id
                );
            }
        }
        if self.refresh_cancellation(run).await {
            return;
        }

        let mut empty_parse_rounds: u32 = 0;
        let mut verify_failures: u32 = 0;
        let mut review_failure: Option<String> = None;
        let mut last_review_fingerprint: Option<String> = None;
        let mut read_progress = super::read_progress::ReadProgress::default();
        for step in 0..max_steps {
            if self.refresh_cancellation(run).await {
                info!("Vibe run {} cancelled at step {}", run.run_id, step);
                return;
            }

            if self.budget_exceeded(run).await {
                self.finish_budget_reached(
                    run,
                    "remaining agent steps and workspace review (self-verification)",
                    None,
                )
                .await;
                return;
            }

            let progress = ((step as f64 / max_steps as f64) * 100.0) as u8;
            self.broadcast_event(
                run,
                "thinking",
                &format!("Step {}/{}", step + 1, max_steps),
                progress,
            );

            context.kb_references = {
                let mut refs = grounding_refs.clone();
                refs.extend(crate::grounding::sources_for_run(run));
                refs
            };

            let model_started = std::time::Instant::now();
            let llm_result = self
                .call_llm_with_retry(&context, run, &run.intent, deadline)
                .await;
            if self.refresh_cancellation(run).await {
                return;
            }
            let completion = match llm_result {
                Ok(completion) => completion,
                Err(LlmCallError::BudgetReached) => {
                    self.finish_budget_reached(
                        run,
                        "current model step and workspace review (self-verification)",
                        None,
                    )
                    .await;
                    return;
                }
                Err(LlmCallError::Failed(error)) => {
                    error!("LLM call failed at step {}: {}", step, error);
                    run.transition(VibeRunState::Failed);
                    run.error = Some(format!(
                        "LLM call failed at step {step} after {} attempts: {error}",
                        MAX_LLM_RETRIES + 1
                    ));
                    self.sync_active_run(run).await;
                    self.telemetry
                        .record_run_completion(run, 0, None, 0.0)
                        .await;
                    return;
                }
            };

            // #923/#4515 — record the actual resolved model and provider usage
            // once, including explicit unknown usage when the provider omits it.
            if let Some(model) = completion.model.as_deref() {
                self.record_llm_usage(
                    run,
                    model,
                    "agent_step",
                    completion.usage,
                    cost_fallback_per_1m,
                    model_started.elapsed().as_millis() as u64,
                    true,
                    None,
                    &[],
                )
                .await;
            }
            let llm_response = completion.content;
            let tool_calls = self.parse_tool_calls(&llm_response);

            if self.budget_exceeded(run).await {
                let unperformed = if tool_calls.is_empty() {
                    "workspace review (self-verification)".to_string()
                } else {
                    let names = tool_calls
                        .iter()
                        .map(|call| call.tool_name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!(
                        "requested workspace tool call(s) [{names}] and workspace review (self-verification)"
                    )
                };
                self.finish_budget_reached(run, &unperformed, None).await;
                return;
            }

            if tool_calls.is_empty() {
                read_progress.stalled(&[]);
                // #923b — when the intent requires a mutation and none has
                // succeeded yet, a prose-only reply is NOT completion: the
                // model described the change instead of applying it (observed
                // with small models that narrate after an exploratory
                // file/list). Nudge it toward the tools, within the empty
                // parse budget, before accepting the text as final.
                let mutation_pending = Self::intent_requires_mutation(&run.intent)
                    && !run.tool_calls.iter().any(|call| {
                        matches!(
                            call.tool_name.as_str(),
                            "file/write"
                                | "file/replace"
                                | "file/delete"
                                | "file/set-title"
                                | "shell/run"
                                | "git/commit"
                                | "publish/project"
                        ) && call.handler_succeeded()
                    });
                if !looks_like_tool_intent(&llm_response) && !mutation_pending
                    || empty_parse_rounds + 1 >= MAX_EMPTY_PARSE_RETRIES
                {
                    run.final_response = Some(llm_response.clone());
                    context.add_assistant_message(llm_response);
                    self.finish_truthfully(
                        run, "Agent finished — no more tool calls", review_failure.as_deref(),
                    ).await;
                    return;
                }
                empty_parse_rounds += 1;
                context.add_assistant_message(llm_response);
                // The nudge must arrive as a USER message: appended as an
                // assistant turn, small models read it back as their own
                // narration and keep producing prose (observed on dev with
                // six consecutive prose rounds while the file was never
                // written). As a user turn it is an authoritative demand.
                context.add_user_message(if mutation_pending {
                    "The requested change has NOT been applied yet. Reply with tool_calls \
                         now — for example {\"tool_calls\":[{\"tool_name\":\"file/replace\",\
                         \"arguments\":{\"project\":\"…\",\"path\":\"…\",\"old\":\"…\",\
                         \"new\":\"…\"}}]} — do not describe the change in prose.\
                         If the task is truly complete, answer plainly without any \
                         tool_calls key."
                        .to_string()
                } else {
                    "Your previous response could not be parsed into tool calls. \
                         Return a JSON object exactly like: \
                         {\"tool_calls\": [{\"tool_name\": \"example_tool\", \"arguments\": {}}]} \
                         — or, if the task is complete, answer plainly without any tool_calls key."
                        .to_string()
                });
                continue;
            }
            empty_parse_rounds = 0;
            context.add_assistant_message(llm_response);

            let mut step_mutated = false;
            let calls_before_turn = run.tool_calls.len();
            let mut cap_reached = false;
            let mut skipped_this_turn: Vec<String> = Vec::new();
            for (index, tc) in tool_calls.iter().enumerate() {
                if self.refresh_cancellation(run).await {
                    return;
                }
                if (run.tool_calls.len() as u32) >= max_steps {
                    info!(
                        "Vibe run {} reached tool-call cap ({max_steps}) at step {}",
                        run.run_id, step
                    );
                    cap_reached = true;
                    skipped_this_turn.extend(tool_calls[index..].iter().map(|call| {
                        if call.tool_name.trim().is_empty() {
                            "<unnamed>".to_string()
                        } else {
                            call.tool_name.clone()
                        }
                    }));
                    break;
                }
                match self
                    .process_tool_call(run, &mut context, tc, step, max_steps)
                    .await
                {
                    // Self-verification only makes sense after a step that can
                    // change the workspace. Read-only tools (`file/list`,
                    // `file/read`, `file/exists`, searches) leave nothing to
                    // verify, and asking right after a read made competent
                    // models answer FAILED, which ended the run through
                    // MAX_VERIFY_FAILURES before the first write.
                    ToolStep::Executed => {
                        step_mutated =
                            step_mutated || crate::permissions::is_mutating_tool(&tc.tool_name);
                    }
                    ToolStep::Skipped => {}
                }
            }

            if cap_reached {
                let skipped_names = skipped_this_turn.clone();
                run.record_skipped_tool_calls(skipped_this_turn);
                for name in skipped_names {
                    let mut metadata = std::collections::HashMap::new();
                    metadata.insert("outcome".to_string(), "skipped".to_string());
                    metadata.insert("skipped".to_string(), "true".to_string());
                    metadata.insert("reason".to_string(), "tool_call_limit".to_string());
                    self.telemetry
                        .record_tool_skipped(
                            run.run_id,
                            run.use_case,
                            name,
                            Some(format!(
                                "Tool-call limit ({max_steps}) reached; tool was not executed"
                            )),
                            metadata,
                        )
                        .await;
                }
                self.sync_active_run(run).await;
            }

            if step_mutated {
                if self.refresh_cancellation(run).await {
                    return;
                }
                // #4467 — never pay for the same review against an unchanged
                // workspace after a failed verification; stop with the last
                // failure reason instead of repeating identical work.
                let fingerprint = workspace_verification_fingerprint(run);
                if verify_failures > 0
                    && last_review_fingerprint.as_deref() == Some(fingerprint.as_str())
                {
                    let reason = format!(
                        "{} Workspace unchanged since the previous review; stopped repeating the same work.",
                        review_failure.clone().unwrap_or_default()
                    );
                    review_failure = Some(reason.clone());
                    self.finish_truthfully(run, "Agent finished", Some(&reason)).await;
                    return;
                }
                // #4515 — never start the paid self-verification after the cap
                // is reached; produced files stay in the workspace.
                if self.budget_exceeded(run).await {
                    self.finish_budget_reached(
                        run,
                        "workspace review (self-verification)",
                        None,
                    )
                    .await;
                    return;
                }
                self.broadcast_event(run, "verifying", "Reviewing the latest tool results", progress);
                let verified = self.verify_latest(&mut context, run, cost_fallback_per_1m).await;
                if self.refresh_cancellation(run).await {
                    return;
                }
                match verified {
                    Ok(()) => {
                        if self.budget_exceeded(run).await {
                            self.finish_budget_reached(
                                run,
                                "remaining agent steps after workspace review",
                                None,
                            )
                            .await;
                            return;
                        }
                        verify_failures = 0;
                        review_failure = None;
                    }
                    Err(VerifyFailure::BudgetReached) => {
                        self.finish_budget_reached(
                            run,
                            "workspace review (self-verification)",
                            None,
                        )
                        .await;
                        return;
                    }
                    Err(VerifyFailure::Reason(reason)) => {
                        last_review_fingerprint = Some(fingerprint.clone());
                        verify_failures += 1;
                        let action = review_action(verify_failures, false);
                        let message = match action {
                            ReviewAction::StopLimit => format!(
                                "{reason} Stopped after {verify_failures} verification failures."
                            ),
                            _ => reason.clone(),
                        };
                        review_failure = Some(message.clone());
                        self.broadcast_event(run, "verifying", &message, progress);
                        if self.budget_exceeded(run).await {
                            self.finish_budget_reached(
                                run,
                                "remaining agent steps after workspace review",
                                Some(&message),
                            )
                            .await;
                            return;
                        }
                        match action {
                            ReviewAction::StopUnchanged | ReviewAction::StopLimit => {
                                self.finish_truthfully(
                                    run, "Agent finished", review_failure.as_deref(),
                                )
                                .await;
                                return;
                            }
                            ReviewAction::Retry => {
                                context.add_user_message(
                                    format!("{reason} Use the last tool result to address the issue. Keep earlier work.")
                                );
                            }
                        }
                    }
                }
            }

            if cap_reached {
                // Budget exhaustion goes through the same truthful terminal
                // verdict as ordinary completion: produced files are retained,
                // skipped work is reported, and an unfulfilled requested edit
                // can never produce Completed or a success telemetry record.
                self.finish_truthfully(
                    run,
                    "Tool-call limit reached — run finished with the work produced so far",
                    review_failure.as_deref(),
                )
                .await;
                return;
            }

            if read_progress.stalled(&run.tool_calls[calls_before_turn..]) {
                self.finish_truthfully(
                    run,
                    "Agent finished",
                    Some("The agent stopped after three turns repeating unchanged file reads. Review the workspace and retry with the specific remaining task."),
                ).await;
                return;
            }

            tokio::task::yield_now().await;
        }

        if run.state == VibeRunState::Running {
            self.finish_truthfully(
                run, "Max steps reached — loop completed", review_failure.as_deref(),
            ).await;
        }
    }

}
