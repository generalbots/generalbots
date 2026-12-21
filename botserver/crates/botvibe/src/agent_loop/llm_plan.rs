//! LLM resolution and pre-loop planner guidance (#4515 split).

use super::*;

impl AgentLoop {
    /// Resolves (model, api_key, api_url) for a run: explicit run overrides >
    /// the run's agent slot provider (Settings → Vibe, per-agent type) >
    /// per-bot config (Vault for secrets, Drive config.csv for the rest) >
    /// environment > built-in defaults.
    pub(crate) fn resolve_llm(&self, run: &VibeRun) -> (String, String, String) {
        // #1654 — a subscription slot is served by the local bridge so the
        // loop still sees one OpenAI-compatible endpoint. It never falls back
        // to another user's bot/global key. `agentic` is the default slot.
        let agent = run.config.agent.as_deref().unwrap_or("agentic");
        if let Some(llm) =
            self.state
                .subscription_llm(&run.bot_id, agent, run.user_id, run.session_id)
        {
            let model = run.config.model.clone().unwrap_or(llm.model);
            return (model, llm.key, llm.url);
        }
        let llm = run
            .config
            .agent
            .as_deref()
            .and_then(|agent| self.state.llm_config_for(&run.bot_id, agent))
            .or_else(|| self.state.llm_config(&run.bot_id));
        // #4648 — the deployment default is scoped to this run's bot/org:
        // platform-entitled orgs inherit Settings → Model; other tenants use
        // their own tenant configuration or the keyless free endpoint.
        let fallback = botcore::config::ConfigManager::new(self.state.db_pool().clone())
            .platform_model_settings(&run.bot_id);
        let model = run
            .config
            .model
            .clone()
            .or_else(|| llm.as_ref().map(|l| l.model.clone()))
            .or_else(|| Some(fallback.model.clone()).filter(|model| !model.trim().is_empty()))
            .unwrap_or_else(|| "gpt-5.6-sol".to_string());
        let api_key = run
            .config
            .llm_key
            .clone()
            .or_else(|| llm.as_ref().map(|l| l.key.clone()))
            .or_else(|| Some(fallback.key.clone()).filter(|key| !key.trim().is_empty()))
            .unwrap_or_else(String::new);
        let api_url = run
            .config
            .llm_url
            .clone()
            .or_else(|| llm.as_ref().map(|l| l.url.clone()))
            .or_else(|| Some(fallback.url.clone()).filter(|url| !url.trim().is_empty()))
            .unwrap_or_else(|| "https://api.openai.com/v1/chat/completions".to_string());
        (model, api_key, api_url)
    }

    /// #1446 G8 — planner decomposition before the loop: decomposes the
    /// intent into a short numbered plan with the run's own LLM and injects
    /// the steps as guidance into the system prompt. Resilient by design:
    /// any failure (no LLM, timeout, unparsable JSON) is logged and the
    /// normal loop path continues unchanged. A reached budget cap returns
    /// `BudgetReached` before any provider request is sent.
    pub(crate) async fn inject_planner_guidance(
        &self,
        run: &VibeRun,
        context: &mut crate::types::VibeContext,
        cost_fallback_per_1m: f64,
    ) -> Result<(), LlmCallError> {
        #[cfg(test)]
        if self.has_scripted_completions() {
            return Ok(());
        }
        if self.budget_exceeded(run).await {
            return Err(LlmCallError::BudgetReached);
        }
        let (model, api_key, api_url) = self.resolve_llm(run);
        let settings = crate::llm_client::LlmSettings {
            url: api_url,
            model: model.clone(),
            key: api_key,
        };
        let decompose = crate::llm_client::chat_completion_with_usage(
            &settings,
            "You decompose an intent into a short numbered execution plan. Reply with ONLY a JSON \
             array of step strings, no prose, no markdown fences.",
            &run.intent,
        );
        let started = std::time::Instant::now();
        let parsed = match timeout(Duration::from_secs(20), decompose).await {
            Ok(Ok(completion)) => {
                let usage = completion.usage.map(|(prompt_tokens, completion_tokens)| LlmUsage {
                    prompt_tokens,
                    completion_tokens,
                });
                self.record_llm_usage(
                    run,
                    &model,
                    "planning",
                    usage,
                    cost_fallback_per_1m,
                    started.elapsed().as_millis() as u64,
                    true,
                    None,
                    &[],
                )
                .await;
                let json = crate::llm_client::extract_json(&completion.content);
                serde_json::from_str::<Vec<String>>(&json).ok()
            }
            Ok(Err(e)) => {
                log::debug!(
                    "Vibe run {}: planner decomposition skipped: {e}",
                    run.run_id
                );
                None
            }
            Err(_) => {
                log::debug!("Vibe run {}: planner decomposition timed out", run.run_id);
                None
            }
        };
        let Some(plan) = parsed else {
            return Ok(());
        };
        if plan.is_empty() {
            return Ok(());
        }
        let mut guidance =
            String::from("\n\nPLANNED STEPS (follow in order; adapt when verification fails):\n");
        for (i, step) in plan.iter().enumerate().take(10) {
            guidance.push_str(&format!("{}. {step}\n", i + 1));
        }
        context.system_prompt.push_str(&guidance);
        self.broadcast_event(run, "planning", &format!("Plan: {} steps", plan.len()), 15);
        Ok(())
    }
}
