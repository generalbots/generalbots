//! `agent_loop::run_loop` — split per #1443 (AGENTS.md 450-line rule).

use super::metering;
use super::*;

pub(crate) const DEFAULT_MAX_STEPS: u32 = 50;

impl AgentLoop {
    pub(crate) async fn active_run_cancelled(&self, run_id: uuid::Uuid) -> bool {
        let runs = self.state.active_runs().read().await;
        runs.get(&run_id)
            .is_some_and(|snapshot| snapshot.state == VibeRunState::Cancelled)
    }

    /// Mirrors a cancellation written to the shared live snapshot into the
    /// worker's own run copy. Terminal non-cancelled states are never
    /// regressed; once observed, the loop stops before its next turn/tool.
    pub(crate) async fn refresh_cancellation(&self, run: &mut VibeRun) -> bool {
        if run.state == VibeRunState::Cancelled {
            return true;
        }
        if run.state.is_terminal() || !self.active_run_cancelled(run.run_id).await {
            return false;
        }
        run.transition(VibeRunState::Cancelled);
        run.current_operation = None;
        run.waiting_condition = None;
        self.sync_active_run(run).await;
        self.broadcast_event(run, "cancelled", "Run cancelled", 100);
        info!("Vibe run {} cancelled", run.run_id);
        true
    }

    pub(crate) async fn sync_active_run(&self, run: &VibeRun) {
        let mut snapshot = run.clone();
        if snapshot.state.is_terminal() {
            snapshot.current_operation = None;
            snapshot.waiting_condition = None;
        }
        {
            let mut runs = self.state.active_runs().write().await;
            if let Some(existing) = runs.get(&snapshot.run_id) {
                if existing.state.is_terminal() && existing.state != snapshot.state {
                    return;
                }
            }
            runs.insert(snapshot.run_id, snapshot.clone());
        }
        // Keep the durable snapshot aligned with the live one so project
        // history and Properties never lag behind the dock.
        self.state.persist_run(&snapshot);
    }

    pub(crate) async fn finish_truthfully(
        &self,
        run: &mut VibeRun,
        completed_msg: &str,
        review_failure: Option<&str>,
    ) {
        if self.refresh_cancellation(run).await {
            return;
        }
        let requires_mutation = Self::intent_requires_mutation(&run.intent);
        let successful_mutation = run.tool_calls.iter().any(|call| {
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
        let unsuccessful_actions: Vec<String> = run
            .tool_calls
            .iter()
            .filter(|call| !call.handler_succeeded())
            .map(|call| {
                let reason = call.recorded_failure().unwrap_or_else(|| "no result".to_string());
                format!("{} ({})", call.tool_name, truncate(&reason, 160))
            })
            .collect();
        let skipped = !run.skipped_tool_calls.is_empty();
        let skipped_detail = run.skipped_tool_calls.join(", ");
        let failure = if run.tool_calls.is_empty() && !skipped {
            Some("Agent produced no tool calls — no work was executed".to_string())
        } else if skipped {
            let mut message = format!(
                "Tool-call limit ({}) reached — skipped requested tool call(s): {}",
                run.config.max_tool_calls.min(DEFAULT_MAX_STEPS), skipped_detail
            );
            if requires_mutation && !successful_mutation {
                message.push_str("; requested edit was not applied");
            }
            if !unsuccessful_actions.is_empty() {
                message.push_str("; failed or unverified action(s): ");
                message.push_str(&unsuccessful_actions.join(", "));
            }
            if let Some(reason) = review_failure {
                message.push_str(". ");
                message.push_str(reason);
            }
            Some(message)
        } else if let Some(reason) = review_failure {
            Some(format!("{reason} Produced files remain in the workspace."))
        } else if requires_mutation && !successful_mutation {
            let mut message =
                "Agent did not complete a successful mutation — requested edit was not applied"
                    .to_string();
            if !unsuccessful_actions.is_empty() {
                message.push_str("; failed or unverified action(s): ");
                message.push_str(&unsuccessful_actions.join(", "));
            }
            Some(message)
        } else if run.tool_calls.iter().all(|call| !call.handler_succeeded()) {
            Some(format!("No tool call succeeded. {}", unsuccessful_actions.join(", ")))
        } else {
            None
        };
        if let Some(error) = failure {
            run.transition(VibeRunState::Failed);
            run.error = Some(error.clone());
            run.final_response = None;
            run.current_operation = None;
            run.waiting_condition = None;
            self.sync_active_run(run).await;
            self.telemetry
                .record_run_completion(run, 0, None, 0.0)
                .await;
            self.broadcast_event(run, "failed", &error, 100);
        } else {
            run.transition(VibeRunState::Completed);
            run.current_operation = None;
            run.waiting_condition = None;
            self.sync_active_run(run).await;
            self.telemetry
                .record_run_completion(run, 0, None, 0.0)
                .await;
            self.broadcast_event(run, "completed", completed_msg, 100);
        }
    }

    pub(crate) fn local_deterministic_tool_response(
        api_url: &str,
        run: &VibeRun,
    ) -> Option<String> {
        match Self::local_forced_tool(api_url, run)? {
            "file/set-title" => {
                let title = Self::requested_title(&run.intent)?;
                Some(
                    serde_json::json!({
                        "tool_calls": [{
                            "tool_name": "file/set-title",
                            "arguments": {"title": title}
                        }]
                    })
                    .to_string(),
                )
            }
            "publish/project" => Some(
                serde_json::json!({
                    "tool_calls": [{
                        "tool_name": "publish/project",
                        "arguments": {"env": "production"}
                    }]
                })
                .to_string(),
            ),
            _ => None,
        }
    }

    pub(crate) async fn budget_exceeded(&self, run: &VibeRun) -> bool {
        let budget_cents = run.config.budget_cents;
        let spent = self
            .telemetry
            .get_run_metrics(run.run_id)
            .await
            .map(|m| m.total_cost)
            .unwrap_or(0.0);
        let decision = metering::budget_decision(spent, budget_cents);
        if decision.reached {
            warn!(
                "Vibe run {} exceeded budget: {} cents >= {} cents",
                run.run_id, decision.spent_cents, decision.budget_cents
            );
            true
        } else {
            false
        }
    }

    /// Stops the run when the configured budget is reached, keeping produced
    /// artifacts and naming the checks that were not performed (#4515).
    pub(crate) async fn finish_budget_reached(
        &self,
        run: &mut VibeRun,
        unperformed_checks: &str,
        review_detail: Option<&str>,
    ) {
        let mut message = format!(
            "Budget cap exceeded ({} cents). Unperformed check(s): {unperformed_checks}. Produced files remain in the workspace; no further model requests were sent.",
            run.config.budget_cents
        );
        if let Some(detail) = review_detail.filter(|detail| !detail.trim().is_empty()) {
            message.push_str(" Latest workspace review: ");
            message.push_str(detail);
        }
        warn!(
            "Vibe run {} budget cap reached; unperformed: {}",
            run.run_id, unperformed_checks
        );
        run.transition(VibeRunState::Failed);
        run.error = Some(message.clone());
        run.final_response = None;
        self.sync_active_run(run).await;
        self.telemetry
            .record_run_completion(run, 0, None, 0.0)
            .await;
        self.broadcast_event(run, "failed", &message, 100);
    }
}

/// Caps a string at `limit` characters, cutting on a char boundary and
/// marking the truncation so long tool results stay visible but bounded.
pub(crate) fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… (truncated)", &text[..end])
}
