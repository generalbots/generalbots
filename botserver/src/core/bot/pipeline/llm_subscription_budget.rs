//! Hosted inference adapter boundary for AI subscriptions (#4240).
//!
//! Keeps `llm_budget.rs` focused on the platform budget while this module
//! translates provider attempts to the `ai_subscription` ledger. The pipeline
//! only enters here when the bot has an active provider-sold subscription;
//! otherwise `llm_budget` keeps its existing platform behavior.

use std::sync::Arc;

use botcore::shared::state::AppState;
use uuid::Uuid;

use super::llm::refusal::{self, RefusalError};

#[derive(Clone)]
pub(crate) struct HostedReservation {
    operation_id: String,
    customer_org_id: Uuid,
    reserved_units: i64,
}

fn hosted_error_refusal(error: botcloud::ai_subscription::AiSubscriptionError) -> RefusalError {
    use botcloud::ai_subscription::{AiQuotaError, AiSubscriptionError};
    match error {
        AiSubscriptionError::Quota(quota) => {
            let reason = quota.code();
            let message = match &quota {
                AiQuotaError::SubscriptionInactive => {
                    "The AI subscription is not active. Renew it in Cloud to continue.".to_string()
                }
                AiQuotaError::InsufficientAllowance {
                    requested,
                    available,
                } => format!(
                    "The AI subscription has no available allowance for this turn ({requested} requested, {available} available). Add credits or update the plan in Cloud."
                ),
                AiQuotaError::OverageNotConsented {
                    requested,
                    available,
                } => format!(
                    "This turn needs {requested} units but only {available} are included and overage is not enabled. Enable overage consent or add credits in Cloud."
                ),
                AiQuotaError::HardCapExceeded {
                    requested,
                    remaining_cap,
                } => format!(
                    "This turn needs {requested} units above the subscription hard cap ({remaining_cap} remaining). Raise the cap or add credits in Cloud."
                ),
                AiQuotaError::ReservationExceeded { reserved, actual } => format!(
                    "Reported AI usage ({actual}) exceeded the reserved allowance ({reserved})."
                ),
                AiQuotaError::PeriodClosed => {
                    "The AI subscription billing period is closed.".to_string()
                }
                AiQuotaError::InvalidAmount { .. } => {
                    "The AI subscription usage amount is invalid for this turn.".to_string()
                }
            };
            let mut refusal_error = RefusalError::new(refusal::LLM_BUDGET_EXCEEDED, message)
                .param("source", "ai_subscription")
                .param("reason", reason);
            if let AiQuotaError::HardCapExceeded {
                requested,
                remaining_cap,
            } = quota
            {
                refusal_error = refusal_error
                    .param("requested", requested.to_string())
                    .param("limit", remaining_cap.to_string());
            }
            refusal_error
        }
        other => {
            botlog::safe_warn!("AI subscription ledger error: code={}", other.code());
            RefusalError::new(
                refusal::LLM_BUDGET_UNAVAILABLE,
                "The AI subscription usage ledger is unavailable. The hosted model call was refused to prevent uncapped spend.",
            )
        }
    }
}

pub(crate) async fn reserve_hosted_turn(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    model: &str,
    provider: &str,
    mode: botbilling::llm_budget::LlmBillingMode,
    operation_id: &str,
    requested_units: i64,
) -> Result<Option<HostedReservation>, RefusalError> {
    if mode == botbilling::llm_budget::LlmBillingMode::UserSubscription {
        return Ok(None);
    }
    let pool = state.conn.clone();
    let operation_owned = operation_id.to_string();
    let model_owned = model.to_string();
    let provider_owned = provider.to_string();
    let key_ownership = match mode {
        botbilling::llm_budget::LlmBillingMode::Byok => {
            botcloud::ai_subscription::KeyOwnership::Byok
        }
        _ => botcloud::ai_subscription::KeyOwnership::ProviderPaid,
    };
    let now = chrono::Utc::now();
    let outcome = tokio::task::spawn_blocking(move || {
        botcloud::ai_subscription::hosted_inference::reserve_hosted_inference(
            &pool,
            bot_uuid,
            &operation_owned,
            &model_owned,
            &provider_owned,
            requested_units,
            key_ownership,
            now,
        )
    })
    .await
    .map_err(|error| {
        RefusalError::new(
            refusal::LLM_BUDGET_UNAVAILABLE,
            format!("Hosted AI subscription check failed: {error}"),
        )
    })?;
    match outcome {
        Ok(botcloud::ai_subscription::hosted_inference::HostedInferenceReserveOutcome::Reserved(
            reservation,
        )) => {
            botlog::safe_info!(
                "AI subscription usage reserved: bot={} ledger={} source={} reserved_units={}",
                bot_uuid,
                reservation.result.ledger_id,
                reservation.result.billable_source_type.as_str(),
                reservation.result.reserved_units
            );
            Ok(Some(HostedReservation {
                operation_id: reservation.result.operation_id,
                customer_org_id: reservation.customer_org_id,
                reserved_units: reservation.result.reserved_units,
            }))
        }
        Ok(
            botcloud::ai_subscription::hosted_inference::HostedInferenceReserveOutcome::NoSubscription,
        ) => Ok(None),
        Err(error) => {
            botlog::safe_warn!(
                "AI subscription usage refused: bot={} code={}",
                bot_uuid,
                error.code()
            );
            Err(hosted_error_refusal(error))
        }
    }
}

pub(crate) async fn release_hosted_turn(
    state: &Arc<AppState>,
    hosted: &HostedReservation,
) {
    let pool = state.conn.clone();
    let operation_id = hosted.operation_id.clone();
    let authorized_org_id = hosted.customer_org_id;
    let outcome = tokio::task::spawn_blocking(move || {
        botcloud::ai_subscription::hosted_inference::release_hosted_inference(
            &pool,
            &operation_id,
            authorized_org_id,
        )
        .map(|_| ())
    })
    .await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            botlog::safe_warn!("AI subscription usage release failed: code={}", error.code())
        }
        Err(error) => {
            botlog::safe_warn!("AI subscription usage release join failed: error={error}")
        }
    }
}

pub(crate) async fn settle_hosted_turn(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    hosted: &HostedReservation,
    usage: botllm::usage::LlmTokenUsage,
) {
    // Unknown final provider usage stays pending review instead of charging an
    // estimate. Real usage is bounded to the hold by the adapter.
    let accepted_units = if usage.estimated {
        None
    } else {
        Some(usage.total_tokens().min(i64::MAX as u64) as i64)
    };
    let pool = state.conn.clone();
    let operation_id = hosted.operation_id.clone();
    let reserved_units = hosted.reserved_units;
    let authorized_org_id = hosted.customer_org_id;
    let outcome = tokio::task::spawn_blocking(move || {
        botcloud::ai_subscription::hosted_inference::settle_hosted_inference(
            &pool,
            &operation_id,
            accepted_units,
            reserved_units,
            authorized_org_id,
        )
        .map(|_| ())
    })
    .await;
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            botlog::safe_warn!(
                "AI subscription usage settlement failed: bot={} code={}",
                bot_uuid,
                error.code()
            )
        }
        Err(error) => {
            botlog::safe_warn!(
                "AI subscription usage settlement join failed: bot={} error={error}",
                bot_uuid
            )
        }
    }
}
