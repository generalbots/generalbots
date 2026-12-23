//! Per-turn LLM budget gate and usage settlement (#4647).
//!
//! Platform-funded calls (operator key or keyless free endpoint) reserve an
//! estimated token/spend window before the provider request and settle real
//! provider usage afterwards. BYOK and user-linked subscription calls are
//! recorded but never consume the platform allowance. When the tenancy,
//! contract or budget table is unknown for a platform-paid call, the guard
//! fails closed with an actionable refusal instead of making an uncapped call.

use std::sync::Arc;

use botcore::config::ConfigManager;
use botcore::shared::state::AppState;
use uuid::Uuid;

use super::llm::refusal::{self, RefusalError};

pub(crate) struct TurnBudget {
    operation_id: Option<String>,
    mode: &'static str,
    platform_charged: bool,
}

fn is_subscription_provider_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "claude-code" | "chatgpt-plan" | "codex-cli" | "antigravity"
    )
}

/// Start one attempt's budget reservation. Returns a refusal when a
/// platform-funded call is over plan cap or the budget cannot be verified.
pub(crate) async fn begin_turn(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    session_id: Uuid,
    model: &str,
    provider_hint: &str,
    api_key: &str,
    model_preference: &str,
    messages: &serde_json::Value,
) -> Result<TurnBudget, RefusalError> {
    #[cfg(feature = "billing")]
    {
        let cfg = ConfigManager::new(state.conn.clone());
        let platform_entitled = cfg.platform_llm_entitled(&bot_uuid);
        let central_key = if platform_entitled {
            cfg.platform_model_settings(&bot_uuid).key
        } else {
            String::new()
        };
        let configured_provider = cfg
            .get_config(&bot_uuid, "llm-provider", Some(""))
            .unwrap_or_default();
        let effective_provider = if provider_hint.trim().is_empty() {
            configured_provider.trim()
        } else {
            provider_hint.trim()
        };
        let subscription_choice = model_preference
            .trim()
            .to_ascii_lowercase()
            .starts_with("sub:");
        let is_subscription = subscription_choice
            || is_subscription_provider_name(&configured_provider)
            || is_subscription_provider_name(&effective_provider);
        let has_byok_key = !api_key.trim().is_empty()
            && !(platform_entitled
                && !central_key.is_empty()
                && api_key == central_key);
        let mode = botbilling::llm_budget::classify_llm_billing_mode(
            has_byok_key,
            is_subscription,
        );
        let operation_id = format!("chat:{session_id}:{}", Uuid::new_v4());
        if !mode.consumes_platform_allowance() {
            botlog::safe_info!(
                "LLM budget: bot={} source={} (platform allowance not consumed)",
                bot_uuid,
                mode.as_str()
            );
            return Ok(TurnBudget {
                operation_id: Some(operation_id),
                mode: mode.as_str(),
                platform_charged: false,
            });
        }
        let estimate = botllm::usage::estimate_turn_reservation(messages, model);
        let pool = state.conn.clone();
        let op = operation_id.clone();
        let model_owned = model.to_string();
        let provider_owned = effective_provider.to_string();
        let reserved = tokio::task::spawn_blocking(move || {
            botbilling::llm_budget::reserve_llm_turn(
                &pool,
                bot_uuid,
                &op,
                &model_owned,
                &provider_owned,
                estimate.total_tokens,
                estimate.cost_micros,
            )
        })
        .await
        .map_err(|error| {
            RefusalError::new(
                refusal::LLM_BUDGET_UNAVAILABLE,
                format!("LLM usage budget check failed: {error}"),
            )
        })?;
        match reserved {
            Ok(reservation) => {
                botlog::safe_info!(
                    "LLM budget: bot={} plan={} reserved_tokens={} estimated_cost_micros={}",
                    bot_uuid,
                    reservation.plan_id,
                    reservation.reserved_tokens,
                    reservation.reserved_micros
                );
                Ok(TurnBudget {
                    operation_id: Some(operation_id),
                    mode: mode.as_str(),
                    platform_charged: true,
                })
            }
            Err(botbilling::llm_budget::LlmBudgetError::Exceeded {
                plan_id,
                window,
                metric,
                used,
                requested,
                limit,
            }) => {
                botlog::safe_warn!(
                    "LLM budget exceeded: bot={} plan={} window={} metric={} used={} requested={} limit={}",
                    bot_uuid,
                    plan_id,
                    window.as_str(),
                    metric.as_str(),
                    used,
                    requested,
                    limit
                );
                let metric_label = match metric {
                    botbilling::llm_budget::LlmBudgetMetric::Tokens => "token",
                    botbilling::llm_budget::LlmBudgetMetric::SpendMicros => "spend",
                };
                let message = format!(
                    "Your {plan_id} plan reached its daily/monthly LLM {metric_label} limit ({used} used, {requested} requested, limit {limit}). Upgrade your plan in Cloud Plans or add your own API key in Settings."
                );
                Err(RefusalError::new(refusal::LLM_BUDGET_EXCEEDED, message)
                    .param("plan", plan_id)
                    .param("window", window.as_str())
                    .param("metric", metric.as_str())
                    .param("used", used.to_string())
                    .param("requested", requested.to_string())
                    .param("limit", limit.to_string())
                    .param("upgrade_url", "/cloud/plans?plan=shared"))
            }
            Err(error) => {
                botlog::safe_warn!("LLM budget refused (fail closed): bot={} error={error}", bot_uuid);
                Err(RefusalError::new(
                    refusal::LLM_BUDGET_UNAVAILABLE,
                    "The LLM usage budget is unavailable. The platform-paid model call was refused to prevent uncapped spend.",
                ))
            }
        }
    }
    #[cfg(not(feature = "billing"))]
    {
        let _ = (
            state,
            bot_uuid,
            session_id,
            model,
            provider_hint,
            api_key,
            model_preference,
            messages,
        );
        Ok(TurnBudget {
            operation_id: None,
            mode: "unmetered",
            platform_charged: false,
        })
    }
}

impl TurnBudget {
    /// Release a reservation when the attempt did not produce a settled turn.
    pub(crate) async fn release(&self, state: &Arc<AppState>) {
        #[cfg(feature = "billing")]
        if self.platform_charged {
            let Some(operation_id) = self.operation_id.clone() else {
                return;
            };
            let pool = state.conn.clone();
            let outcome = tokio::task::spawn_blocking(move || {
                botbilling::llm_budget::release_llm_turn(&pool, &operation_id)
            })
            .await;
            match outcome {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    botlog::safe_warn!("LLM budget reservation release failed: {error}")
                }
                Err(error) => {
                    botlog::safe_warn!("LLM budget reservation release join failed: {error}")
                }
            }
        }
        #[cfg(not(feature = "billing"))]
        let _ = state;
    }

    /// Settle a completed turn with real provider usage and persist the
    /// `llm_metrics` row (single row keyed by the attempt's metric id).
    pub(crate) async fn settle(
        &self,
        state: &Arc<AppState>,
        metrics_id: Uuid,
        session_id: Uuid,
        bot_uuid: Uuid,
        model: &str,
        provider: &str,
        usage: botllm::usage::LlmTokenUsage,
    ) {
        let cost_micros = usage.cost_micros(model);
        let cost_usd = cost_micros as f64 / 1_000_000.0;
        botlog::safe_info!(
            "LLM usage: bot={} model={} tokens_in={} tokens_out={} cost_micros={} estimated={} source={}",
            bot_uuid,
            model,
            usage.input_tokens,
            usage.output_tokens,
            cost_micros,
            usage.estimated,
            self.mode
        );
        crate::core::bot::runs::ttft::record_turn_usage(
            &state.conn,
            crate::core::bot::runs::ttft::TurnUsageRecord {
                metrics_id,
                session_id,
                bot_uuid,
                model,
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                cost_usd,
                billable_source: self.mode,
                estimated: usage.estimated,
            },
        );
        #[cfg(feature = "billing")]
        if let Some(operation_id) = self.operation_id.clone() {
            let pool = state.conn.clone();
            let provider_owned = provider.to_string();
            let model_owned = model.to_string();
            let mode = self.mode;
            let input_tokens = usage.input_tokens;
            let output_tokens = usage.output_tokens;
            let estimated = usage.estimated;
            let platform_charged = self.platform_charged;
            let outcome = tokio::task::spawn_blocking(move || {
                if platform_charged {
                    botbilling::llm_budget::settle_llm_turn(
                        &pool,
                        &operation_id,
                        input_tokens,
                        output_tokens,
                        cost_micros,
                        estimated,
                    )
                    .map(|_| ())
                } else {
                    let billing_mode = match mode {
                        "byok" => botbilling::llm_budget::LlmBillingMode::Byok,
                        _ => botbilling::llm_budget::LlmBillingMode::UserSubscription,
                    };
                    botbilling::llm_budget::record_non_platform_llm_turn(
                        &pool,
                        bot_uuid,
                        &operation_id,
                        &model_owned,
                        &provider_owned,
                        billing_mode,
                        input_tokens,
                        output_tokens,
                        cost_micros,
                        estimated,
                    )
                }
            })
            .await;
            match outcome {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    botlog::safe_warn!("LLM usage settlement failed: bot={} error={error}", bot_uuid)
                }
                Err(error) => {
                    botlog::safe_warn!("LLM usage settlement join failed: bot={} error={error}", bot_uuid)
                }
            }
        }
        #[cfg(not(feature = "billing"))]
        {
            let _ = (
                &self.operation_id,
                self.platform_charged,
                provider,
                cost_micros,
            );
        }
    }
}
