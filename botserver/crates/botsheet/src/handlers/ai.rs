//! AI assistant and cached prompt evaluation for the sheet editor.
//!
//! #2923 — `/api/sheet/ai` uses the LLM path already shipped in this crate
//! (`call_llm`) and never answers from a keyword table. An unconfigured or
//! failing provider produces an explicit `503 ai_unavailable` envelope.

use crate::state::SheetState;
use crate::types::{SheetAiRequest, SheetAiResponse};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::LazyLock;
use tokio::sync::Mutex;
use tokio::sync::Semaphore;

const SELECTION_POLICY_VERSION: &str = "sheet-visible-selection-v1";
const MAX_SELECTION_CELLS: usize = 500;
const MAX_BATCH_SIZE: usize = 100;
const MAX_CONCURRENT_LLM: usize = 10;

/// Typed verbs registered in the app command catalog
/// (`botserver/src/apps/commands/app_commands_extra/table/docs_and_sheet_crud.rs`).
const ALLOWED_ACTIONS: &[&str] = &[
    "sheet.cell.set",
    "sheet.cells.set",
    "sheet.range.set",
    "sheet.formula.set",
    "sheet.format.apply",
    "sheet.merge",
    "sheet.unmerge",
    "sheet.sort",
    "sheet.filter.apply",
    "sheet.chart.create",
    "sheet.pivot.create",
];

#[derive(Debug, Deserialize)]
pub struct EvaluateAiPromptRequest {
    pub prompt: String,
    #[serde(default)]
    pub sheet_id: Option<String>,
    #[serde(default)]
    pub cell_ref: Option<String>,
    #[serde(default)]
    pub worksheet_index: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct EvaluateAiPromptResponse {
    pub result: String,
    pub cached: bool,
}

#[derive(Debug, Deserialize)]
pub struct BatchEvaluateRequest {
    pub prompts: Vec<String>,
    #[serde(default)]
    pub sheet_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BatchEvaluateResponse {
    pub results: Vec<BatchItemResult>,
    pub cached_count: usize,
    pub fresh_count: usize,
}

#[derive(Debug, Serialize)]
pub struct BatchItemResult {
    pub index: usize,
    pub result: String,
    pub cached: bool,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LlmPayload {
    #[serde(default)]
    response: String,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unavailable {
    NotConfigured,
    Provider,
}

impl Unavailable {
    fn reason(self) -> &'static str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::Provider => "provider_error",
        }
    }
}

static AI_CACHE: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static LLM_SEMAPHORE: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(MAX_CONCURRENT_LLM));

fn compute_cache_key(prompt: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prompt.as_bytes());
    let hash = hasher.finalize();
    format!("ai_prompt:{}", hex::encode(hash))
}

fn llm_available() -> bool {
    match std::env::var("BOT_AI_PROMPT_URL") {
        Ok(url) => !url.trim().is_empty(),
        Err(_) => false,
    }
}

fn cell_address(address: &str) -> bool {
    let bytes = address.as_bytes();
    let letters = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_uppercase())
        .count();
    (1..=3).contains(&letters)
        && (1..=7).contains(&(bytes.len() - letters))
        && bytes[letters..].iter().all(u8::is_ascii_digit)
        && bytes[letters] != b'0'
}

fn selection_for_model(req: &SheetAiRequest) -> serde_json::Value {
    let Some(selection) = req.selection.as_ref() else {
        return serde_json::Value::Null;
    };
    let range = selection["range"]
        .as_str()
        .filter(|value| value.splitn(2, ':').all(cell_address));
    let cells: Vec<_> = selection["cells"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_SELECTION_CELLS)
        .filter_map(|cell| {
            let address = cell["address"]
                .as_str()
                .filter(|value| cell_address(value))?;
            let value = cell["value"].as_str()?;
            let mut fields = serde_json::json!({ "address": address, "value": value });
            if let Some(formula) = cell["formula"].as_str() {
                fields["formula"] = serde_json::json!(formula);
            }
            Some(fields)
        })
        .collect();
    let active = req
        .active_cell
        .as_ref()
        .and_then(|cell| cell["address"].as_str())
        .filter(|address| cells.iter().any(|cell| cell["address"].as_str() == Some(*address)));
    serde_json::json!({
        "range": range, "cells": cells, "active_cell": active,
        "truncated": selection["truncated"].as_bool().unwrap_or(false),
    })
}

fn build_prompt(req: &SheetAiRequest) -> String {
    format!(
        "You are an assistant embedded in a spreadsheet editor. Return ONLY a JSON object \
         with a string key \"response\" describing what you did or found. If the user asks for \
         a workbook change, also set \"action\" to exactly one of these typed verbs: {}. Put the \
         verb's arguments in the object \"data\". Never claim an edit you did not request.\n\
         Command: {}\nSelection: {}",
        ALLOWED_ACTIONS.join(", "),
        req.command,
        selection_for_model(req),
    )
}

/// Parses the LLM envelope into the typed sheet response. Unknown verbs are
/// stripped before the answer can be handed to a verb endpoint.
fn parse_llm_answer(content: &str, req: &SheetAiRequest) -> SheetAiResponse {
    let payload: LlmPayload = match serde_json::from_str(content) {
        Ok(payload) => payload,
        Err(_) => {
            return SheetAiResponse {
                response: content.trim().to_string(),
                action: None,
                data: None,
            }
        }
    };
    let mut data = match payload.data {
        Some(value @ serde_json::Value::Object(_)) => Some(value),
        _ => None,
    };
    let action = match payload.action {
        Some(action) if ALLOWED_ACTIONS.contains(&action.as_str()) => Some(action),
        _ => None,
    };
    if let (Some(action), Some(serde_json::Value::Object(fields))) = (&action, &mut data) {
        if let Some(id) = req.sheet_id.as_deref() {
            fields
                .entry("file_id".to_string())
                .or_insert_with(|| serde_json::Value::String(id.to_string()));
        }
        log::debug!("Sheet AI typed action: {action}");
    } else {
        data = None;
    }
    SheetAiResponse {
        response: payload.response,
        action,
        data,
    }
}

fn unavailable_body(reason: Unavailable) -> serde_json::Value {
    serde_json::json!({
        "error": "ai_unavailable",
        "reason": reason.reason()
    })
}

fn unavailable_response(reason: Unavailable) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(unavailable_body(reason)),
    )
        .into_response()
}

pub async fn handle_sheet_ai(
    State(_state): State<Arc<SheetState>>,
    Json(req): Json<SheetAiRequest>,
) -> Response {
    let result = if llm_available() {
        call_llm(&build_prompt(&req))
            .await
            .map_err(|_| Unavailable::Provider)
    } else {
        Err(Unavailable::NotConfigured)
    };
    let outcome = match &result {
        Ok(_) => "completed",
        Err(reason) => reason.reason(),
    };
    log::info!("office_ai app=sheet policy={SELECTION_POLICY_VERSION} outcome={outcome}");
    match result {
        Ok(content) => Json(parse_llm_answer(&content, &req)).into_response(),
        Err(reason) => unavailable_response(reason),
    }
}

pub async fn handle_evaluate_ai_prompt(
    State(_state): State<Arc<SheetState>>,
    Json(req): Json<EvaluateAiPromptRequest>,
) -> Result<Json<EvaluateAiPromptResponse>, (StatusCode, String)> {
    let cache_key = compute_cache_key(&req.prompt);
    {
        let cache = AI_CACHE.lock().await;
        if let Some(cached) = cache.get(&cache_key) {
            return Ok(Json(EvaluateAiPromptResponse {
                result: cached.clone(),
                cached: true,
            }));
        }
    }
    let _permit = LLM_SEMAPHORE.acquire().await.map_err(|e| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            format!("Rate limited: {}", e),
        )
    })?;
    let result = call_llm(&req.prompt).await.map_err(|e| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            format!("LLM call failed: {}", e),
        )
    })?;
    {
        let mut cache = AI_CACHE.lock().await;
        cache.insert(cache_key, result.clone());
    }
    Ok(Json(EvaluateAiPromptResponse {
        result,
        cached: false,
    }))
}

pub async fn handle_batch_evaluate_ai(
    State(_state): State<Arc<SheetState>>,
    Json(req): Json<BatchEvaluateRequest>,
) -> Result<Json<BatchEvaluateResponse>, (StatusCode, String)> {
    if req.prompts.len() > MAX_BATCH_SIZE {
        return Err((
            StatusCode::BAD_REQUEST,
            format!(
                "Batch size {} exceeds maximum of {}",
                req.prompts.len(),
                MAX_BATCH_SIZE
            ),
        ));
    }
    let mut results = Vec::with_capacity(req.prompts.len().min(MAX_BATCH_SIZE));
    let mut cached_count = 0usize;
    let mut fresh_count = 0usize;

    for (index, prompt) in req.prompts.iter().enumerate() {
        let cache_key = compute_cache_key(prompt);
        let cached_result = {
            let cache = AI_CACHE.lock().await;
            cache.get(&cache_key).cloned()
        };
        if let Some(cached) = cached_result {
            results.push(BatchItemResult {
                index,
                result: cached,
                cached: true,
                error: None,
            });
            cached_count += 1;
            continue;
        }
        let _permit = match LLM_SEMAPHORE.acquire().await {
            Ok(p) => p,
            Err(e) => {
                results.push(BatchItemResult {
                    index,
                    result: String::new(),
                    cached: false,
                    error: Some(format!("Rate limited: {}", e)),
                });
                continue;
            }
        };
        match call_llm(prompt).await {
            Ok(value) => {
                {
                    let mut cache = AI_CACHE.lock().await;
                    cache.insert(cache_key, value.clone());
                }
                results.push(BatchItemResult {
                    index,
                    result: value,
                    cached: false,
                    error: None,
                });
                fresh_count += 1;
            }
            Err(e) => {
                results.push(BatchItemResult {
                    index,
                    result: String::new(),
                    cached: false,
                    error: Some(e),
                });
            }
        }
    }
    Ok(Json(BatchEvaluateResponse {
        results,
        cached_count,
        fresh_count,
    }))
}

async fn call_llm(prompt: &str) -> Result<String, String> {
    perform_llm_request(prompt).await
}

async fn perform_llm_request(prompt: &str) -> Result<String, String> {
    let llm_url = match std::env::var("BOT_AI_PROMPT_URL") {
        Ok(url) if !url.is_empty() => url,
        _ => {
            // Never fabricate an answer: an unconfigured LLM is a hard error
            // the caller surfaces as 503, not a canned "analysis".
            return Err("AI not configured: BOT_AI_PROMPT_URL is not set".to_string());
        }
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .build()
        .map_err(|_| "Could not initialize the model connection".to_string())?;
    let body = serde_json::json!({
        "model": std::env::var("BOT_AI_PROMPT_MODEL").unwrap_or_else(|_| "default".to_string()),
        "messages": [{"role": "user", "content": prompt}]
    });
    let resp = client
        .post(&llm_url)
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|_| "Model request failed".to_string())?;
    if !resp.status().is_success() {
        return Err("Model request failed".to_string());
    }
    let text = resp
        .text()
        .await
        .map_err(|_| "Could not read the model response".to_string())?;
    Ok(text)
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod ai_tests;
