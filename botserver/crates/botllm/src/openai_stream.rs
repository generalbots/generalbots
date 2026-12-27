//! OpenAI streaming implementation.
//! Split from openai_client.rs for file-size limits.

use async_trait::async_trait;
use log::{info, trace, warn};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::openai_client::OpenAIClient;
use crate::provider_catalog::LLMProviderType;

use crate::retry;
use crate::traits::LLMProvider;

#[async_trait]
impl LLMProvider for OpenAIClient {
    async fn generate_stream(
        &self,
        prompt: &str,
        messages: &Value,
        tx: mpsc::Sender<String>,
        model: &str,
        key: &str,
        tools: Option<&Vec<Value>>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        log::info!("OpenAIClient::generate_stream ENTERED: model={}, key_len={}, url={}{}",
            model, key.len(), self.base_url, self.endpoint_path);
        let default_messages = serde_json::json!([{"role": "user", "content": prompt}]);

        let raw_messages =
            if messages.is_array() && !messages.as_array().unwrap_or(&vec![]).is_empty() {
                info!(
                    "Using provided messages: {} messages ({} bytes)",
                    messages.as_array().map(|a| a.len()).unwrap_or(0),
                    messages.to_string().len()
                );
                messages
            } else {
                &default_messages
            };

        let context_limit = if model.contains("glm-4") || model.contains("GLM-4") {
            202750
        } else if model.contains("gemini") {
            1000000
        } else if model.contains("gpt-oss") || model.contains("gpt-4") {
            128000
        } else if model.contains("gpt-3.5") {
            16385
        } else if model.starts_with("http://localhost:808") || model == "local" {
            768
        } else {
            32768
        };

        let mut messages = OpenAIClient::ensure_token_limit(raw_messages, context_limit);
        if OpenAIClient::is_loopback_endpoint(&self.base_url) {
            messages = OpenAIClient::lead_with_one_system_message(&messages);
            messages = self.fit_local_context(&messages, tools).await;
        }

        let estimated_tokens = OpenAIClient::estimate_messages_tokens(&messages);
        if let Err(e) = self.rate_limiter.acquire(estimated_tokens).await {
            log::error!("Rate limit exceeded: {}", e);
            return Err(Box::new(e) as Box<dyn std::error::Error + Send + Sync>);
        }

        let full_url = format!("{}{}", self.base_url, self.endpoint_path);
        let auth_header = crate::retry::bearer_header(key);

        trace!("LLM Request Details:");
        trace!(" URL: {}", full_url);
        trace!(" Authorization: Bearer <{} chars>", key.len());
        trace!(" Model: {}", model);
        if let Some(msg_array) = messages.as_array() {
            trace!(" Messages: {} messages", msg_array.len());
        }
        if let Some(tools) = tools {
            trace!(" Tools: {} tools provided", tools.len());
        }

        let token_key = if model.contains("gpt-5") {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        // gpt-oss weights lose SSE frames to the streaming decoder on the
        // hosts below. Cerebras now comes from the catalog identity (#1467);
        // NVIDIA has no dedicated variant, so its host is still matched.
        let host_forces_no_stream = model.contains("gpt-oss")
            && (self.provider_type() == LLMProviderType::Cerebras
                || self.base_url.contains("nvidia"));
        let use_stream = !host_forces_no_stream
            // #1202 — the tokenrouter free GLM tier intermittently fails SSE
            // decoding ('Stream read error: error decoding response body');
            // its non-streaming path is reliable, so disable streaming for it.
            && !(model.contains("glm") && self.base_url.contains("tokenrouter"));
        if !use_stream {
            info!("Setting stream=false for model: {}", model);
        }
        let messages = crate::media_parts::openai_messages(
            &messages,
            crate::media_parts::sees_images(&self.base_url),
        );
        let mut request_body = serde_json::json!({
            "model": model,
            "messages": messages,
            "stream": use_stream,
            // Serving cap for this host, from the provider catalog rather than
            // an inline hostname check (#1467).
            token_key: self.max_output_tokens,
            "temperature": 1.0,
            "top_p": 1.0
        });
        if use_stream {
            // #4647 — OpenAI-compatible hosts send the final usage chunk only
            // when the stream explicitly opts in.
            request_body["stream_options"] = serde_json::json!({"include_usage": true});
        }

        // Only add chat_template_kwargs for native z.ai/GLM API, not for opencode.ai proxy
        if (model.contains("kimi") || model.contains("glm")) && self.base_url.contains("z.ai") {
            let kwargs = if model.contains("glm") {
                serde_json::json!({"enable_thinking": true, "clear_thinking": false})
            } else {
                serde_json::json!({"thinking": true})
            };
            request_body["chat_template_kwargs"] = kwargs;
            info!("Model factory: enabled thinking mode for {} (chat_template_kwargs)", model);
        }

        if let Some(tools_value) = tools {
            if !tools_value.is_empty() {
                request_body["tools"] = serde_json::json!(tools_value);
                request_body["tool_choice"] = serde_json::json!("auto");
                info!("Added {} tools to LLM request (tool_choice=auto)", tools_value.len());

                if let Some(first_tool) = tools_value.first().and_then(|t| t.get("function")) {
                    info!("First tool: name={:?}", first_tool.get("name"));
                }

                if model.contains("deepseek") && !self.base_url.contains("opencode.ai") {
                    let legacy_functions: Vec<Value> = tools_value
                        .iter()
                        .filter_map(|t| t.get("function").cloned())
                        .collect();
                    if !legacy_functions.is_empty() {
                        request_body["functions"] = serde_json::json!(legacy_functions);
                        trace!("Added {} legacy functions for DeepSeek compatibility", legacy_functions.len());
                    }
                }
            }
        }

        // #3279 — the engine on this machine has its own bounded, class-aware
        // admission. Its refusal is typed (`local_llm_busy`) so the turn can
        // tell the person it is waiting instead of retrying into a longer
        // queue. Remote providers keep the process-wide gate (#1393).
        //
        // The gate is asked *before* the readiness probe. The probe is a
        // bounded loopback HTTP call (10 s by default, `GB_LLM_PROBE_TIMEOUT_MS`);
        // on a CPU-shared host it can still time out while the process is
        // merely busy, and a probe-first order then refused a healthy engine as
        // `unreachable` without ever making the bounded queue decision this gate
        // exists for. Waiting first means the person sees queued/admitted status
        // and a deadline; only the request that actually holds a slot probes the
        // engine.
        let local_permit = if OpenAIClient::is_loopback_endpoint(&self.base_url) {
            Some(crate::admission::acquire().await?)
        } else {
            None
        };

        // #3165 — a `llama-server` that is still mapping its weights answers
        // `/health` with 503 and then *queues* the completion instead of
        // refusing it, so the turn would hang behind a model that cannot answer
        // yet. Now that this request holds a slot, ask for the engine's
        // contract and refuse with a typed error the person can read. The
        // permit is released on the early return.
        if OpenAIClient::is_loopback_endpoint(&self.base_url) {
            let expectation = crate::local::readiness::Expectation::for_request(
                model,
                Some(crate::admission::local_gate().policy().slots()),
            );
            crate::local::readiness::ensure_ready(&self.base_url, &expectation)
                .await
                .map_err(|refusal| {
                    Box::new(refusal) as Box<dyn std::error::Error + Send + Sync>
                })?;
        }
        let _remote_gate = if local_permit.is_none() {
            Some(retry::call_gate().acquire().await)
        } else {
            None
        };
        // Interactive chat: keep total 5xx wait under ~15s.
        // Inner retries: 2 attempts (1 retry) x ~2s backoff = ~2s.
        // Outer retries: 3 attempts x (2s + 2s delay) = ~12s total.
        // Auth errors (401/403) are not retried (is_retryable_status false).
        let max_retries = 1;
        info!("LLM request URL: {}, body size: {} bytes, stream={}", full_url, request_body.to_string().len(), use_stream);
        let mut response_ok = None;
        for attempt in 0..=max_retries {
            let response = match self.client
                .post(&full_url)
                .header("Authorization", &auth_header)
                .header("Content-Type", "application/json")
                // OpenCode Go routes requests by session; without this header
                // the gateway answers 400 MissingSessionID.
                .header("x-opencode-session", uuid::Uuid::new_v4().to_string())
                .json(&request_body)
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    let err_msg = format!("HTTP error: {:#}", e);
                    if attempt < max_retries {
                        let wait = retry::backoff_ms(attempt);
                        warn!("LLM generate_stream attempt {} failed (connection): {} — retrying in {:?}", attempt + 1, err_msg, wait);
                        tokio::time::sleep(wait).await;
                        continue;
                    }
                    log::error!("LLM generate_stream failed after {} attempts: {}", attempt + 1, err_msg);
                    return Err("LLM stream request failed after retries".into());
                }
            };

            crate::rate_limits::record(&full_url, response.headers());
            let status = response.status();
            info!("LLM HTTP response status: {} for model {} (attempt {})", status, model, attempt + 1);
            if !status.is_success() {
                let retry_after_hdr = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok().map(str::to_string));
                let error_text = response.text().await.unwrap_or_else(|e| { log::warn!("LLM error body read failed: {e}"); String::new() });
                warn!("LLM HTTP error body: {}", error_text);
                if attempt < max_retries && retry::is_retryable_status(status.as_u16()) {
                    let wait = retry::wait_for(status.as_u16(), &error_text, retry_after_hdr.as_deref(), attempt)
                        .min(std::time::Duration::from_secs(8));
                    warn!("LLM generate_stream attempt {} failed (status {}): {} — retrying in {:?}", attempt + 1, status, error_text, wait);
                    tokio::time::sleep(wait).await;
                    continue;
                }
                log::error!("LLM generate_stream failed after {} attempts (status {}): {}", attempt + 1, status, error_text);
                return Err(format!("LLM request failed with status: {}: {}", status, error_text).into());
            }

            response_ok = Some(response);
            break;
        }

        let response = response_ok.ok_or("LLM stream request failed to start")?;

        if !use_stream {
            let body = response.text().await.map_err(|e| format!("Failed: {}", e))?;
            if let Ok(val) = serde_json::from_str::<Value>(&body) {
                let choice = &val["choices"][0];
                if let Some(reasoning) = choice["message"]["reasoning_content"].as_str().or(choice["message"]["reasoning"].as_str()) {
                    if let Err(e) = tx.send(serde_json::json!({"__reasoning__": reasoning}).to_string()).await {
                        log::warn!("openai_stream: reasoning send failed: {e}");
                    }
                }
                if let Some(content) = choice["message"]["content"].as_str() {
                    if !content.is_empty() {
                        if let Err(e) = tx.send(content.to_string()).await {
                            log::warn!("openai_stream: content chunk send failed: {e}");
                        }
                    }
                }
                if let Some(tcs) = choice["message"]["tool_calls"].as_array() {
                    for tc in tcs {
                        if let Some(func) = tc.get("function") {
                            let args = func["arguments"].as_str().unwrap_or("{}");
                            let msg = serde_json::json!({"__tool_call__": true, "name": func["name"], "arguments": args});
                            if let Err(e) = tx.send(msg.to_string()).await {
                                log::warn!("openai_stream: tool call send failed: {e}");
                            }
                        }
                    }
                }
                if let Some(usage) = crate::usage::usage_from_openai_value(&val) {
                    if let Err(e) = tx
                        .send(crate::usage::encode_usage_sentinel(&usage))
                        .await
                    {
                        log::warn!("openai_stream: usage send failed: {e}");
                    }
                }
            }
            return Ok(());
        }

        // The byte reader and the SSE consumer run concurrently in this task:
        // deltas reach the caller while the body is still arriving instead of
        // after the whole response has been buffered. The bounded channel
        // applies back-pressure to the socket, and dropping this future (turn
        // timeout, user Stop) tears down both halves and releases the
        // admission permit (or the remote gate).
        let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, String>>(32);
        // Per-chunk read timeout: a provider that returns 200 and then stalls
        // the body used to hang the read forever while holding the
        // process-wide gate, blocking every other LLM call. Prefill on a
        // CPU-only model can leave the socket silent for minutes before the
        // first chunk arrives; `LLM_READ_TIMEOUT_SECS` (default 120) is the
        // operator knob for that case.
        let read_timeout = std::time::Duration::from_secs(
            std::env::var("LLM_READ_TIMEOUT_SECS")
                .ok()
                .and_then(|value| value.trim().parse::<u64>().ok())
                .filter(|secs| *secs > 0)
                .unwrap_or(120),
        );

        let reader = async {
            use futures_util::StreamExt;
            let mut stream = response.bytes_stream();
            let outcome: Result<(), Box<dyn std::error::Error + Send + Sync>> = loop {
                let next = match tokio::time::timeout(read_timeout, stream.next()).await {
                    Ok(item) => item,
                    Err(_) => {
                        let err_msg = format!("Stream read stalled: no bytes for {read_timeout:?}");
                        log::error!("LLM generate_stream {err_msg}");
                        break Err(err_msg.into());
                    }
                };
                match next {
                    Some(Ok(bytes)) => {
                        if chunk_tx.send(Ok(bytes.to_vec())).await.is_err() {
                            break Ok(());
                        }
                    }
                    Some(Err(e)) => {
                        let err_msg = format!("Stream read error: {e}");
                        if let Err(e) = chunk_tx.send(Err(err_msg.clone())).await {
                            log::warn!("openai_stream: error chunk send failed: {e}");
                        }
                        log::error!("LLM generate_stream stream error: {err_msg}");
                        break Err(err_msg.into());
                    }
                    None => break Ok(()),
                }
            };
            // Closing the channel is what lets the consumer finish, on every
            // path out of the loop.
            drop(chunk_tx);
            outcome
        };

        let consumer = crate::openai_stream_sse::consume_sse_stream(
            chunk_rx,
            tx,
            model,
            local_permit.as_ref(),
        );

        let (reader_result, consumer_result) = tokio::join!(reader, consumer);
        reader_result?;
        consumer_result
    }

    async fn generate(
        &self,
        prompt: &str,
        messages: &Value,
        model: &str,
        key: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        crate::openai_stream_generate::generate(self, prompt, messages, model, key).await
    }

    async fn cancel_job(
        &self,
        _session_id: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }
}
