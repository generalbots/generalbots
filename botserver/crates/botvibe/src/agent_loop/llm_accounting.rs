//! Records one `llm/chat` telemetry event per provider response (#4515).

use super::metering;
use super::*;

impl AgentLoop {
    pub(crate) async fn record_llm_usage(
        &self,
        run: &VibeRun,
        model: &str,
        purpose: &str,
        usage: Option<LlmUsage>,
        cost_fallback_per_1m: f64,
        latency_ms: u64,
        success: bool,
        error: Option<String>,
        extra: &[(&str, &str)],
    ) {
        let (prompt_tokens, completion_tokens) = match usage {
            Some(usage) => (Some(usage.prompt_tokens), Some(usage.completion_tokens)),
            None => (None, None),
        };
        let entry = metering::LlmUsageEntry::from_usage(
            model,
            purpose,
            prompt_tokens,
            completion_tokens,
            cost_fallback_per_1m,
            success,
        );
        let metadata = entry.metadata(extra);
        self.telemetry
            .record_tool_call(ToolCallRecord {
                run_id: run.run_id,
                use_case: run.use_case,
                tool_name: metering::LLM_CHAT_TOOL_NAME.to_string(),
                latency_ms,
                tokens: entry.total_tokens,
                cost: entry.estimated_cost,
                success: entry.success,
                error,
                metadata,
            })
            .await;
    }
}
