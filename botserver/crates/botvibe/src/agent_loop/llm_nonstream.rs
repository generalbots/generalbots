//! Non-streaming completion fallback for the agent loop (#1443/#4515 split).

use super::*;

/// The provider call `call_llm_nonstream` issues: endpoint, credentials, model
/// and the composed conversation, grouped so the signature stays short.
pub(crate) struct LlmRequest<'a> {
    pub(crate) run: &'a VibeRun,
    pub(crate) api_url: &'a str,
    pub(crate) api_key: &'a str,
    pub(crate) model: &'a str,
    pub(crate) system: &'a str,
    pub(crate) prompt: &'a str,
    pub(crate) tools: &'a [serde_json::Value],
    pub(crate) tool_choice: &'a str,
}

impl AgentLoop {
    /// Non-streaming fallback: identical request (tools + system prompt) but
    /// `stream: false`, so the response is a single JSON document instead of
    /// an SSE stream — more robust against truncated/decoded bodies.
    pub(crate) async fn call_llm_nonstream(
        &self,
        request: LlmRequest<'_>,
    ) -> Result<LlmCompletion, LlmCallError> {
        if self.budget_exceeded(request.run).await {
            return Err(LlmCallError::BudgetReached);
        }
        let LlmRequest {
            api_url,
            api_key,
            model,
            system,
            prompt,
            tools,
            tool_choice,
            ..
        } = request;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(LLM_REQUEST_TIMEOUT_SECS))
            .user_agent(LLM_USER_AGENT)
            .build()
            .map_err(|e| LlmCallError::Failed(format!("http client: {e}")))?;
        let body = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": prompt}
            ],
            "temperature": 0.3,
            "max_tokens": 4096,
            "tools": tools,
            "tool_choice": tool_choice,
            "stream": false,
        });
        let resp = client
            .post(api_url)
            .header("Authorization", format!("Bearer {api_key}"))
            .header("Content-Type", "application/json")
            .header("x-opencode-session", uuid::Uuid::new_v4().to_string())
            .json(&body)
            .send()
            .await
            .map_err(|e| LlmCallError::Failed(format!("HTTP request failed: {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_else(|e| {
                log::warn!("LLM response body unreadable: {e}");
                String::new()
            });
            return Err(LlmCallError::Failed(format!(
                "LLM returned status {status}: {text}"
            )));
        }
        let payload = self
            .read_body(resp)
            .await
            .map_err(LlmCallError::Failed)?;
        let usage = usage_from_payload(&payload);
        let content = Self::content_from_payload(&payload).map_err(LlmCallError::Failed)?;
        Ok(LlmCompletion {
            content,
            usage,
            model: Some(model.to_string()),
        })
    }
}
