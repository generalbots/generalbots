//! Pure LLM usage accounting and budget decisions (#4515).
//!
//! Kept free of crate/network dependencies so the botcheck regression can
//! compile and exercise the same arithmetic used by the agent loop.

use std::collections::HashMap;

/// Telemetry tool name used for model usage events. Never counted as an
/// executed workspace tool.
pub(crate) const LLM_CHAT_TOOL_NAME: &str = "llm/chat";

/// Budget state derived from the same telemetry cost the Run Dock and project
/// history read. `budget_cents == 0` disables the cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BudgetDecision {
    pub budget_cents: u64,
    pub spent_cents: u64,
    pub reached: bool,
}

pub(crate) fn budget_decision(total_cost: f64, budget_cents: u64) -> BudgetDecision {
    let spent_cents = if total_cost.is_finite() && total_cost > 0.0 {
        (total_cost * 100.0).round() as u64
    } else {
        0
    };
    BudgetDecision {
        budget_cents,
        spent_cents,
        reached: budget_cents > 0 && spent_cents >= budget_cents,
    }
}

/// One billable model response. Unknown provider usage is preserved explicitly
/// instead of being confused with a zero-cost known call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LlmUsageEntry {
    pub model: String,
    pub purpose: String,
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    pub total_tokens: Option<u32>,
    pub estimated_cost: f64,
    pub usage_known: bool,
    pub success: bool,
}

impl LlmUsageEntry {
    pub(crate) fn from_usage(
        model: &str,
        purpose: &str,
        prompt_tokens: Option<u32>,
        completion_tokens: Option<u32>,
        fallback_per_1m: f64,
        success: bool,
    ) -> Self {
        match (prompt_tokens, completion_tokens) {
            (Some(prompt), Some(completion)) => Self {
                model: model.to_string(),
                purpose: purpose.to_string(),
                input_tokens: Some(prompt),
                output_tokens: Some(completion),
                total_tokens: Some(prompt.saturating_add(completion)),
                estimated_cost: estimate_cost_usd(model, prompt, completion, fallback_per_1m),
                usage_known: true,
                success,
            },
            _ => Self {
                model: model.to_string(),
                purpose: purpose.to_string(),
                input_tokens: None,
                output_tokens: None,
                total_tokens: None,
                estimated_cost: 0.0,
                usage_known: false,
                success,
            },
        }
    }

    pub(crate) fn metadata(&self, extra: &[(&str, &str)]) -> HashMap<String, String> {
        let mut metadata = HashMap::new();
        metadata.insert("model".to_string(), self.model.clone());
        metadata.insert("purpose".to_string(), self.purpose.clone());
        metadata.insert("usage_known".to_string(), self.usage_known.to_string());
        metadata.insert(
            "usage_status".to_string(),
            if self.usage_known {
                "reported".to_string()
            } else {
                "unknown".to_string()
            },
        );
        if let Some(prompt_tokens) = self.input_tokens {
            metadata.insert("input_tokens".to_string(), prompt_tokens.to_string());
        }
        if let Some(completion_tokens) = self.output_tokens {
            metadata.insert(
                "output_tokens".to_string(),
                completion_tokens.to_string(),
            );
        }
        for (key, value) in extra {
            metadata.insert((*key).to_string(), (*value).to_string());
        }
        metadata
    }
}

/// USD cost estimate for a model from a small built-in price table (per 1M
/// tokens). Unknown models fall back to the caller-supplied rate rather than
/// fabricating a price.
pub(crate) fn estimate_cost_usd(
    model: &str,
    prompt_tokens: u32,
    completion_tokens: u32,
    fallback_per_1m: f64,
) -> f64 {
    let m = model.to_ascii_lowercase();
    let (input, output): (f64, f64) = if m.contains("gpt-5.6") || m.contains("gpt-5.") {
        (1.25, 10.0)
    } else if m.contains("claude-sonnet-5") || m.contains("claude-opus-5") {
        (4.0, 20.0)
    } else if m.contains("gpt-4o-mini") {
        (0.15, 0.60)
    } else if m.contains("gpt-4o") {
        (2.50, 10.0)
    } else if m.contains("gpt-3.5") {
        (0.50, 1.50)
    } else if m.contains("claude-3-5")
        || m.contains("claude-3-7")
        || m.contains("claude-3.5")
        || m.contains("claude-3.7")
    {
        (3.0, 15.0)
    } else if m.contains("claude") {
        (15.0, 75.0)
    } else if m.contains("llama-3.3") || m.contains("llama-3.1-70b") {
        (0.59, 0.79)
    } else if m.contains("llama") {
        (0.10, 0.30)
    } else {
        return (prompt_tokens as f64 + completion_tokens as f64) / 1_000_000.0 * fallback_per_1m;
    };
    (prompt_tokens as f64) / 1_000_000.0 * input
        + (completion_tokens as f64) / 1_000_000.0 * output
}
