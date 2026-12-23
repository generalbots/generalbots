//! Real provider token/cost usage extraction and turn estimates (#4647).
//!
//! Providers report usage in different payload shapes (OpenAI non-streaming
//! `usage`, OpenAI streaming final chunk with `choices: []`, Anthropic
//! `message_start`/`message_delta`). The pure helpers here normalize them into
//! one `LlmTokenUsage` and emit a small internal stream sentinel so the chat
//! pipeline can settle the budget with real numbers instead of zero rows.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const USAGE_SENTINEL_KEY: &str = "__llm_usage__";
/// Conservative output reservation used before the provider reports actuals.
pub const RESERVED_OUTPUT_TOKENS: u64 = 4_096;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmTokenUsage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    /// Provider-reported cost in micros of USD, when the provider supplies it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_cost_micros: Option<u64>,
    /// True when the values were estimated from text because no provider usage
    /// metadata was present. Metered providers normally report `false`.
    #[serde(default)]
    pub estimated: bool,
}

impl LlmTokenUsage {
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens.saturating_add(self.output_tokens)
    }

    /// Prefer provider-reported cost; otherwise price the model from the
    /// source-cited `llm-prices` table. Unknown models yield 0 rather than an
    /// invented price (token caps still bound them).
    pub fn cost_micros(&self, model: &str) -> u64 {
        self.provider_cost_micros
            .unwrap_or_else(|| estimate_cost_micros(model, self.input_tokens, self.output_tokens))
    }

    pub fn cost_usd(&self, model: &str) -> f64 {
        self.cost_micros(model) as f64 / 1_000_000.0
    }
}

pub fn estimate_cost_micros(model: &str, input_tokens: u64, output_tokens: u64) -> u64 {
    let Some(price) = llm_prices::lookup(model) else {
        return 0;
    };
    let input = price.input.unwrap_or(0.0);
    let output = price.output.unwrap_or(input);
    let micros = input_tokens as f64 * input + output_tokens as f64 * output;
    if micros.is_finite() && micros > 0.0 {
        micros.round().min(u64::MAX as f64) as u64
    } else {
        0
    }
}

fn number(value: &Value, keys: &[&str]) -> u64 {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_u64))
        .unwrap_or(0)
}

fn provider_cost_micros(usage: &Value) -> Option<u64> {
    for key in ["cost_micros", "total_cost_micros"] {
        if let Some(value) = usage.get(key).and_then(Value::as_u64) {
            return Some(value);
        }
    }
    for key in ["cost", "total_cost", "cost_usd"] {
        if let Some(value) = usage.get(key).and_then(Value::as_f64) {
            if value.is_finite() && value >= 0.0 {
                return Some((value * 1_000_000.0).round().min(u64::MAX as f64) as u64);
            }
        }
    }
    None
}

fn usage_object(value: &Value) -> Option<&Value> {
    value
        .get("usage")
        .filter(|usage| !usage.is_null())
        .or_else(|| {
            value
                .get("response")
                .and_then(|response| response.get("usage"))
                .filter(|usage| !usage.is_null())
        })
        .or_else(|| {
            value
                .get("message")
                .and_then(|message| message.get("usage"))
                .filter(|usage| !usage.is_null())
        })
}

/// Parse an OpenAI-compatible response or SSE chunk (including the final
/// streaming chunk whose `choices` array is empty but carries `usage`).
pub fn usage_from_openai_value(value: &Value) -> Option<LlmTokenUsage> {
    let usage = usage_object(value)?;
    let input_tokens = number(usage, &["prompt_tokens", "input_tokens"]);
    let output_tokens = number(usage, &["completion_tokens", "output_tokens"]);
    let total_tokens = number(usage, &["total_tokens"]);
    let output_tokens = if output_tokens == 0 && input_tokens == 0 && total_tokens > 0 {
        total_tokens
    } else {
        output_tokens
    };
    if input_tokens == 0 && output_tokens == 0 && provider_cost_micros(usage).is_none() {
        return None;
    }
    Some(LlmTokenUsage {
        input_tokens,
        output_tokens,
        provider_cost_micros: provider_cost_micros(usage),
        estimated: false,
    })
}

/// Parse an Anthropic response/event usage object. Cache tokens count as
/// input because the provider bills them as input capacity.
pub fn usage_from_claude_value(value: &Value) -> Option<LlmTokenUsage> {
    let usage = usage_object(value)?;
    let input_tokens = number(usage, &["input_tokens"])
        .saturating_add(number(usage, &["cache_creation_input_tokens"]))
        .saturating_add(number(usage, &["cache_read_input_tokens"]));
    let output_tokens = number(usage, &["output_tokens", "completion_tokens"]);
    if input_tokens == 0 && output_tokens == 0 && provider_cost_micros(usage).is_none() {
        return None;
    }
    Some(LlmTokenUsage {
        input_tokens,
        output_tokens,
        provider_cost_micros: provider_cost_micros(usage),
        estimated: false,
    })
}

/// Anthropic streaming splits input usage (`message_start`) and output usage
/// (`message_delta`), so merge the maximum observed values across events.
pub fn merge_claude_stream_usage(state: &mut Option<LlmTokenUsage>, value: &Value) {
    let Some(next) = usage_from_claude_value(value) else {
        return;
    };
    let entry = state.get_or_insert_with(LlmTokenUsage::default);
    entry.input_tokens = entry.input_tokens.max(next.input_tokens);
    entry.output_tokens = entry.output_tokens.max(next.output_tokens);
    entry.provider_cost_micros = match (entry.provider_cost_micros, next.provider_cost_micros) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (None, b) => b,
        (a, None) => a,
    };
    entry.estimated = false;
}

pub fn encode_usage_sentinel(usage: &LlmTokenUsage) -> String {
    serde_json::json!({ USAGE_SENTINEL_KEY: usage }).to_string()
}

pub fn decode_usage_sentinel(chunk: &str) -> Option<LlmTokenUsage> {
    if !chunk.contains(USAGE_SENTINEL_KEY) {
        return None;
    }
    let value: Value = serde_json::from_str(chunk.trim()).ok()?;
    let usage = value.get(USAGE_SENTINEL_KEY)?;
    let mut parsed: LlmTokenUsage = serde_json::from_value(usage.clone()).ok()?;
    if parsed.input_tokens == 0
        && parsed.output_tokens == 0
        && parsed.provider_cost_micros.is_none()
    {
        return None;
    }
    parsed.estimated = parsed.estimated || usage.get("estimated").and_then(Value::as_bool).unwrap_or(false);
    Some(parsed)
}

fn add_string_bytes(value: &Value, bytes: &mut usize) {
    match value {
        Value::String(text) => *bytes = bytes.saturating_add(text.len()),
        Value::Array(items) => {
            for item in items {
                add_string_bytes(item, bytes);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                // Binary media blobs are not prompt text; count a small marker
                // instead of a multi-megabyte base64 string.
                if matches!(key.as_str(), "data" | "image" | "media") && item.is_string() {
                    *bytes = bytes.saturating_add(16);
                } else {
                    add_string_bytes(item, bytes);
                }
            }
        }
        _ => {}
    }
}

pub fn estimate_tokens_from_bytes(bytes: usize) -> u64 {
    ((bytes as u64).saturating_add(3)) / 4
}

pub fn estimate_messages_tokens(messages: &Value) -> u64 {
    let mut bytes = 0usize;
    add_string_bytes(messages, &mut bytes);
    estimate_tokens_from_bytes(bytes).max(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnReservationEstimate {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub cost_micros: u64,
}

/// Conservative pre-call reservation: estimated prompt tokens plus the output
/// ceiling the turn may generate. The unused part is released at settlement.
pub fn estimate_turn_reservation(messages: &Value, model: &str) -> TurnReservationEstimate {
    let input_tokens = estimate_messages_tokens(messages);
    let output_tokens = RESERVED_OUTPUT_TOKENS;
    let total_tokens = input_tokens.saturating_add(output_tokens);
    let cost_micros = estimate_cost_micros(model, input_tokens, output_tokens);
    TurnReservationEstimate {
        input_tokens,
        output_tokens,
        total_tokens,
        cost_micros,
    }
}

/// Fallback when a provider omits usage metadata: estimate from the prompt
/// and completed answer, marking the record as estimated.
pub fn estimate_turn_usage(messages: &Value, response: &str) -> LlmTokenUsage {
    LlmTokenUsage {
        input_tokens: estimate_messages_tokens(messages),
        output_tokens: estimate_tokens_from_bytes(response.len()).max(1),
        provider_cost_micros: None,
        estimated: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn openai_streaming_final_usage_chunk_with_empty_choices_parses() {
        let chunk = json!({
            "id": "chatcmpl",
            "object": "chat.completion.chunk",
            "choices": [],
            "usage": {
                "prompt_tokens": 123,
                "completion_tokens": 45,
                "total_tokens": 168
            }
        });
        let usage = usage_from_openai_value(&chunk).expect("usage parsed");
        assert_eq!(usage.input_tokens, 123);
        assert_eq!(usage.output_tokens, 45);
        assert_eq!(usage.total_tokens(), 168);
        assert!(!usage.estimated);
        assert!(usage.provider_cost_micros.is_none());
    }

    #[test]
    fn openai_non_streaming_and_free_provider_usage_metadata_is_extracted() {
        let payload = json!({
            "choices": [{"message": {"content": "hi"}}],
            "usage": {
                "prompt_tokens": 17,
                "completion_tokens": 9,
                "total_tokens": 26,
                "cost": 0.000042
            }
        });
        let usage = usage_from_openai_value(&payload).expect("usage parsed");
        assert_eq!(usage.input_tokens, 17);
        assert_eq!(usage.output_tokens, 9);
        assert_eq!(usage.provider_cost_micros, Some(42));
        assert_eq!(usage.cost_micros("unknown-model"), 42);
    }

    #[test]
    fn openai_responses_shape_uses_input_output_tokens() {
        let payload = json!({
            "response": {"usage": {"input_tokens": 10, "output_tokens": 5}}
        });
        let usage = usage_from_openai_value(&payload).expect("usage parsed");
        assert_eq!(usage.input_tokens, 10);
        assert_eq!(usage.output_tokens, 5);
    }

    #[test]
    fn claude_message_start_and_delta_merge_to_real_totals() {
        let mut streamed = None;
        let start = json!({
            "type": "message_start",
            "message": {"usage": {
                "input_tokens": 200,
                "cache_creation_input_tokens": 10,
                "cache_read_input_tokens": 20,
                "output_tokens": 1
            }}
        });
        merge_claude_stream_usage(&mut streamed, &start);
        let delta = json!({
            "type": "message_delta",
            "usage": {"output_tokens": 77}
        });
        merge_claude_stream_usage(&mut streamed, &delta);
        let usage = streamed.expect("merged usage");
        assert_eq!(usage.input_tokens, 230);
        assert_eq!(usage.output_tokens, 77);
    }

    #[test]
    fn sentinel_round_trips_and_rejects_zero_usage() {
        let usage = LlmTokenUsage {
            input_tokens: 12,
            output_tokens: 34,
            provider_cost_micros: None,
            estimated: false,
        };
        let encoded = encode_usage_sentinel(&usage);
        assert_eq!(decode_usage_sentinel(&encoded), Some(usage));
        assert!(decode_usage_sentinel("ordinary text __llm_usage__ not json").is_none());
        assert!(decode_usage_sentinel(
            &json!({"__llm_usage__": {"input_tokens": 0, "output_tokens": 0}}).to_string()
        )
        .is_none());
    }

    #[test]
    fn configured_price_table_computes_cost_without_inventing_unknown_prices() {
        let usage = LlmTokenUsage {
            input_tokens: 1_000_000,
            output_tokens: 1_000_000,
            provider_cost_micros: None,
            estimated: false,
        };
        // gpt-4o-mini list price: $0.15/M input, $0.60/M output.
        assert_eq!(usage.cost_micros("gpt-4o-mini"), 750_000);
        assert_eq!(usage.cost_micros("not-a-real-model"), 0);
        assert_eq!(usage.cost_micros("gpt-4o-mini") as f64 / 1_000_000.0, 0.75);
    }

    #[test]
    fn turn_reservation_and_fallback_are_nonzero_and_bounded() {
        let messages = json!([
            {"role": "system", "content": "You are helpful."},
            {"role": "user", "content": "hello world"}
        ]);
        let estimate = estimate_turn_reservation(&messages, "gpt-4o-mini");
        assert!(estimate.input_tokens > 0);
        assert_eq!(estimate.output_tokens, RESERVED_OUTPUT_TOKENS);
        assert_eq!(
            estimate.total_tokens,
            estimate.input_tokens + RESERVED_OUTPUT_TOKENS
        );
        assert!(estimate.cost_micros > 0);

        let fallback = estimate_turn_usage(&messages, "a real answer");
        assert!(fallback.estimated);
        assert!(fallback.input_tokens > 0);
        assert!(fallback.output_tokens > 0);
    }
}
