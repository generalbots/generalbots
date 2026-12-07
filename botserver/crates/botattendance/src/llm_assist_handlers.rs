//! Attendant LLM assist: tips, polish, smart replies, summary and sentiment.
//!
//! Each feature is a small core function — `tips_for`, `polished`,
//! `smart_replies_for`, `summary_for`, `sentiment_for` — that takes the
//! [`AttendanceConfig`] and returns the DTO from [`crate::llm_assist_types`].
//! The axum handlers below only translate between HTTP and those cores, so the
//! attendant commands (`/tips`, `/polish`, …) call the same code without going
//! through a router. Every answer shape is the one the Suite panel renders.

use crate::llm_assist_helpers::{
    analyze_sentiment_keywords, execute_llm_with_context, generate_fallback_replies,
    generate_fallback_tips, get_session, load_conversation_history,
};
use crate::llm_assist_parse;
use crate::llm_assist_prompts;
use crate::llm_assist_types::*;
use crate::prompt::{prompt_for_bot, ATTENDANT_CHANNEL};
use crate::AttendanceConfig;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use log::{error, info};
use std::sync::Arc;
use uuid::Uuid;

/// Encode a conversation turn list as prompt text.
fn history_text(history: &[ConversationMessage], limit: usize) -> String {
    history
        .iter()
        .take(limit)
        .map(|message| format!("{}: {}", message.role, message.content))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Tips about the customer's latest message.
pub async fn tips_for(
    config: &Arc<AttendanceConfig>,
    request: TipRequest,
) -> Result<TipResponse, String> {
    info!("Generating tips for session {}", request.session_id);
    let session = get_session(config, request.session_id).await?;
    let settings = LlmAssistConfig::from_settings(config.pool.clone(), session.bot_id).await;
    if !settings.tips_enabled {
        return Ok(TipResponse {
            success: true,
            tips: Vec::new(),
            error: Some("Tips feature is disabled".to_string()),
        });
    }
    let bot_prompt = prompt_for_bot(config.pool.clone(), session.bot_id, ATTENDANT_CHANNEL).await;
    let system_prompt = llm_assist_prompts::tips(&bot_prompt);
    let user_prompt = format!(
        "Conversation history:\n{}\n\nLatest customer message: \"{}\"\n\nGive the attendant tips.",
        history_text(&request.history, usize::MAX),
        request.customer_message
    );
    match execute_llm_with_context(config, session.bot_id, &system_prompt, &user_prompt).await {
        Ok(response) => Ok(TipResponse {
            success: true,
            tips: llm_assist_parse::parse_tips(&response),
            error: None,
        }),
        Err(e) => {
            error!("LLM error generating tips: {e}");
            Ok(TipResponse {
                success: true,
                tips: generate_fallback_tips(&request.customer_message),
                error: Some(format!("LLM unavailable, using fallback: {e}")),
            })
        }
    }
}

/// Rewrite of the attendant's draft message.
pub async fn polished(
    config: &Arc<AttendanceConfig>,
    request: PolishRequest,
) -> Result<PolishResponse, String> {
    info!("Polishing message for session {}", request.session_id);
    let session = get_session(config, request.session_id).await?;
    let settings = LlmAssistConfig::from_settings(config.pool.clone(), session.bot_id).await;
    let original = request.message.clone();
    if !settings.polish_enabled {
        return Ok(PolishResponse {
            success: true,
            original: original.clone(),
            polished: original,
            changes: Vec::new(),
            error: Some("Polish feature is disabled".to_string()),
        });
    }
    let bot_prompt = prompt_for_bot(config.pool.clone(), session.bot_id, ATTENDANT_CHANNEL).await;
    let system_prompt = llm_assist_prompts::polish(&bot_prompt, &request.tone);
    let user_prompt = format!(
        "Rewrite this message with a {} tone:\n\n\"{}\"",
        request.tone, request.message
    );
    match execute_llm_with_context(config, session.bot_id, &system_prompt, &user_prompt).await {
        Ok(response) => {
            let (polished, changes) = llm_assist_parse::parse_polish(&response, &original);
            Ok(PolishResponse {
                success: true,
                original,
                polished,
                changes,
                error: None,
            })
        }
        Err(e) => {
            error!("LLM error polishing message: {e}");
            Ok(PolishResponse {
                success: false,
                original,
                polished: request.message,
                changes: Vec::new(),
                error: Some(format!("LLM error: {e}")),
            })
        }
    }
}

/// Three reply suggestions for the attendant.
pub async fn smart_replies_for(
    config: &Arc<AttendanceConfig>,
    request: SmartRepliesRequest,
) -> Result<SmartRepliesResponse, String> {
    info!(
        "Generating smart replies for session {}",
        request.session_id
    );
    let session = get_session(config, request.session_id).await?;
    let settings = LlmAssistConfig::from_settings(config.pool.clone(), session.bot_id).await;
    if !settings.smart_replies_enabled {
        return Ok(SmartRepliesResponse {
            success: true,
            replies: Vec::new(),
            error: Some("Smart replies feature is disabled".to_string()),
        });
    }
    let bot_prompt = prompt_for_bot(config.pool.clone(), session.bot_id, ATTENDANT_CHANNEL).await;
    let system_prompt = llm_assist_prompts::smart_replies(&bot_prompt);
    let user_prompt = format!(
        "Conversation:\n{}\n\nWrite 3 reply options for the attendant.",
        history_text(&request.history, usize::MAX)
    );
    match execute_llm_with_context(config, session.bot_id, &system_prompt, &user_prompt).await {
        Ok(response) => {
            let replies = llm_assist_parse::parse_smart_replies(&response);
            if replies.is_empty() {
                return Ok(SmartRepliesResponse {
                    success: true,
                    replies: generate_fallback_replies(),
                    error: Some("The model returned no readable replies".to_string()),
                });
            }
            Ok(SmartRepliesResponse {
                success: true,
                replies,
                error: None,
            })
        }
        Err(e) => {
            error!("LLM error generating smart replies: {e}");
            Ok(SmartRepliesResponse {
                success: true,
                replies: generate_fallback_replies(),
                error: Some(format!("LLM unavailable, using fallback: {e}")),
            })
        }
    }
}

/// Summary of a whole conversation.
pub async fn summary_for(
    config: &Arc<AttendanceConfig>,
    session_id: Uuid,
) -> Result<SummaryResponse, String> {
    info!("Generating summary for session {session_id}");
    let session = get_session(config, session_id).await?;
    let settings = LlmAssistConfig::from_settings(config.pool.clone(), session.bot_id).await;
    if !settings.auto_summary_enabled {
        return Ok(SummaryResponse {
            success: true,
            summary: ConversationSummary::default(),
            error: Some("Auto-summary feature is disabled".to_string()),
        });
    }
    let history = load_conversation_history(config, session_id).await;
    if history.is_empty() {
        return Ok(SummaryResponse {
            success: true,
            summary: ConversationSummary {
                brief: "No messages in conversation yet".to_string(),
                ..Default::default()
            },
            error: None,
        });
    }
    let bot_prompt = prompt_for_bot(config.pool.clone(), session.bot_id, ATTENDANT_CHANNEL).await;
    let system_prompt = llm_assist_prompts::summary(&bot_prompt);
    let user_prompt = format!(
        "Summarise this conversation:\n\n{}",
        history_text(&history, usize::MAX)
    );
    let mut summary = match execute_llm_with_context(
        config,
        session.bot_id,
        &system_prompt,
        &user_prompt,
    )
    .await
    {
        Ok(response) => llm_assist_parse::parse_summary(&response),
        Err(e) => {
            error!("LLM error generating summary: {e}");
            ConversationSummary {
                brief: format!("Conversation with {} messages", history.len()),
                ..Default::default()
            }
        }
    };
    summary.message_count = history.len() as i32;
    if let (Some(first), Some(last)) = (
        history.first().and_then(|m| m.timestamp.as_deref()),
        history.last().and_then(|m| m.timestamp.as_deref()),
    ) {
        if let (Ok(first), Ok(last)) = (
            chrono::DateTime::parse_from_rfc3339(first),
            chrono::DateTime::parse_from_rfc3339(last),
        ) {
            summary.duration_minutes = (last - first).num_minutes().max(0) as i32;
        }
    }
    Ok(SummaryResponse {
        success: true,
        summary,
        error: None,
    })
}

/// Emotional read of the customer's current message.
pub async fn sentiment_for(
    config: &Arc<AttendanceConfig>,
    request: SentimentRequest,
) -> Result<SentimentResponse, String> {
    info!("Analyzing sentiment for session {}", request.session_id);
    let session = get_session(config, request.session_id).await?;
    let settings = LlmAssistConfig::from_settings(config.pool.clone(), session.bot_id).await;
    if !settings.sentiment_enabled {
        return Ok(SentimentResponse {
            success: true,
            sentiment: analyze_sentiment_keywords(&request.message),
            error: Some("LLM sentiment disabled, using keyword analysis".to_string()),
        });
    }
    let user_prompt = format!(
        "Recent conversation:\n{}\n\nCurrent message: \"{}\"\n\nRead the customer's sentiment.",
        history_text(&request.history, 5),
        request.message
    );
    match execute_llm_with_context(
        config,
        session.bot_id,
        &llm_assist_prompts::sentiment(),
        &user_prompt,
    )
    .await
    {
        Ok(response) => Ok(SentimentResponse {
            success: true,
            sentiment: llm_assist_parse::parse_sentiment(&response),
            error: None,
        }),
        Err(e) => {
            error!("LLM error analyzing sentiment: {e}");
            Ok(SentimentResponse {
                success: true,
                sentiment: analyze_sentiment_keywords(&request.message),
                error: Some(format!("LLM unavailable, using fallback: {e}")),
            })
        }
    }
}

/// The five switches for the bot the panel asked about.
pub async fn config_for(config: &Arc<AttendanceConfig>, bot_reference: &str) -> LlmAssistConfig {
    let bot_id = crate::llm_assist_config::resolve_bot_reference(config, bot_reference).await;
    LlmAssistConfig::from_settings(config.pool.clone(), bot_id).await
}

// ---------------------------------------------------------------------------
// HTTP handlers: thin shells over the cores above.
// ---------------------------------------------------------------------------

pub async fn generate_tips(
    State(config): State<Arc<AttendanceConfig>>,
    Json(request): Json<TipRequest>,
) -> (StatusCode, Json<TipResponse>) {
    match tips_for(&config, request).await {
        Ok(response) => (StatusCode::OK, Json(response)),
        Err(error) => (
            StatusCode::NOT_FOUND,
            Json(TipResponse {
                success: false,
                tips: Vec::new(),
                error: Some(error),
            }),
        ),
    }
}

pub async fn polish_message(
    State(config): State<Arc<AttendanceConfig>>,
    Json(request): Json<PolishRequest>,
) -> (StatusCode, Json<PolishResponse>) {
    let original = request.message.clone();
    match polished(&config, request).await {
        Ok(response) => (StatusCode::OK, Json(response)),
        Err(error) => (
            StatusCode::NOT_FOUND,
            Json(PolishResponse {
                success: false,
                original: original.clone(),
                polished: original,
                changes: Vec::new(),
                error: Some(error),
            }),
        ),
    }
}

pub async fn generate_smart_replies(
    State(config): State<Arc<AttendanceConfig>>,
    Json(request): Json<SmartRepliesRequest>,
) -> (StatusCode, Json<SmartRepliesResponse>) {
    match smart_replies_for(&config, request).await {
        Ok(response) => (StatusCode::OK, Json(response)),
        Err(error) => (
            StatusCode::NOT_FOUND,
            Json(SmartRepliesResponse {
                success: false,
                replies: Vec::new(),
                error: Some(error),
            }),
        ),
    }
}

pub async fn generate_summary(
    State(config): State<Arc<AttendanceConfig>>,
    Path(session_id): Path<Uuid>,
) -> (StatusCode, Json<SummaryResponse>) {
    match summary_for(&config, session_id).await {
        Ok(response) => (StatusCode::OK, Json(response)),
        Err(error) => (
            StatusCode::NOT_FOUND,
            Json(SummaryResponse {
                success: false,
                summary: ConversationSummary::default(),
                error: Some(error),
            }),
        ),
    }
}

pub async fn analyze_sentiment(
    State(config): State<Arc<AttendanceConfig>>,
    Json(request): Json<SentimentRequest>,
) -> (StatusCode, Json<SentimentResponse>) {
    match sentiment_for(&config, request).await {
        Ok(response) => (StatusCode::OK, Json(response)),
        Err(error) => (
            StatusCode::NOT_FOUND,
            Json(SentimentResponse {
                success: false,
                sentiment: SentimentAnalysis::default(),
                error: Some(error),
            }),
        ),
    }
}

pub async fn get_llm_config(
    State(config): State<Arc<AttendanceConfig>>,
    Path(bot_reference): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    let settings = config_for(&config, &bot_reference).await;
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "tips_enabled": settings.tips_enabled,
            "polish_enabled": settings.polish_enabled,
            "smart_replies_enabled": settings.smart_replies_enabled,
            "auto_summary_enabled": settings.auto_summary_enabled,
            "sentiment_enabled": settings.sentiment_enabled,
            "any_enabled": settings.any_enabled()
        })),
    )
}
