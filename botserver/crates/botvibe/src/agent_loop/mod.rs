//! Split from `agent_loop.rs` per #1443 (AGENTS.md 450-line rule).

mod core;
mod llm;
mod llm_accounting;
mod llm_nonstream;
mod llm_payload;
mod llm_plan;
mod llm_request;
mod llm_response;
mod llm_run;
mod llm_tool_calls;
mod metering;
mod parsing;
mod read_progress;
mod run_loop;
#[cfg(test)]
mod tests;
mod verification;

use crate::permissions::{PermissionEngine, PermissionEngineRef};
use crate::prompt_manager::VibePromptManager;
use crate::skills::SkillStore;
use crate::telemetry::{ToolCallRecord, VibeTelemetry};
use crate::tool_executor::VibeToolExecutor;
use crate::types::{
    VibeProgressEvent, VibeRun, VibeRunState, VibeState, VibeToolCall, VibeUseCase,
};
use log::{error, info, warn};
use std::sync::Arc;
use tokio::time::{timeout, Duration};

#[cfg(target_os = "windows")]
pub(crate) use core::preferred_source_path;
pub(crate) use core::{DEFAULT_TIMEOUT_SECS, MAX_TOOL_RESULT_CHARS, MAX_TOOL_RETRIES};
pub use llm::AgentLoop;
pub(crate) use llm::{LlmCallError, LlmCompletion};
pub(crate) use llm::{
    LLM_REQUEST_TIMEOUT_SECS, LLM_RETRY_BACKOFF_SECS, LLM_USER_AGENT, MAX_LLM_RETRIES,
};
pub(crate) use llm_nonstream::LlmRequest;
pub use llm_payload::LlmUsage;
pub(crate) use llm_payload::{
    estimate_llm_cost, native_tool_calls_from_value, parse_sse, restore_tool_name_from_llm,
    sanitize_tool_name_for_llm, usage_from_payload,
};
pub(crate) use llm_response::PlainLlmCall;
pub(crate) use llm_tool_calls::looks_like_tool_intent;
pub(crate) use parsing::{
    canonical_tool_calls_json, extract_json_array, extract_json_object, ExtractedToolCall,
    MAX_EMPTY_PARSE_RETRIES,
};
pub(crate) use run_loop::{truncate, DEFAULT_MAX_STEPS};
#[cfg(target_os = "windows")]
pub(crate) use verification::path_requires_repair;
pub(crate) use verification::{ToolStep, VerifyFailure, MAX_VERIFY_FAILURES};
