use super::*;

pub(super) fn default_status() -> String {
    "todo".to_string()
}
pub(super) fn default_priority() -> String {
    "medium".to_string()
}
/// AI planning assistant: takes the current plan context and a free-form
/// instruction and asks the configured LLM to propose tasks. The LLM call is
/// built from **Settings → Model** (#3243); when nothing is configured the
/// endpoint degrades gracefully instead of panicking.
///
/// The caller must present a verified credential (#2136): the endpoint spends
/// LLM tokens, so it is never reachable anonymously.
pub async fn handle_plan_ai_assist(
    headers: axum::http::HeaderMap,
    Json(req): Json<PlanAiRequest>,
) -> axum::response::Response {
    let caller = match crate::auth::Caller::from_headers(&headers) {
        Ok(caller) => caller,
        Err(refusal) => return refusal.into_response(),
    };
    // #4648 — scope the deployment fallback to the caller's organization.
    let settings = match super::POOL.get().cloned().flatten() {
        Some(pool) => botcore::config::ConfigManager::new(pool)
            .platform_model_settings_for_principal(caller.org_id, caller.org_id.is_none()),
        None if caller.org_id.is_none() => botcore::config::ModelSettings::load(),
        None => botcore::config::free_model_settings(),
    };
    let url = settings.url;
    if url.trim().is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "llm_not_configured" }))
            .into_response();
    }
    let key = settings.key;
    let model = settings.model;
    if model.trim().is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "llm_model_not_configured" }))
            .into_response();
    }

    let ptype: LLMProviderType = url.as_str().into();
    let provider = create_llm_provider(ptype, url, None, None);
    let config = Value::Null;

    let prompt = format!(
        "You are a project planning assistant. Given the project context and a user instruction, \
         propose concrete tasks as a JSON array. Each item must be an object with keys: \
         \"title\" (string), \"status\" (one of todo|inprogress|review|done), \
         \"priority\" (one of low|medium|high|urgent), \"assignee\" (string or null). \
         Respond with ONLY the JSON array, no markdown fences, no prose.\n\n\
         Project context:\n{}\n\nInstruction: {}",
        req.context, req.instruction
    );

    match provider.generate(&prompt, &config, &model, &key).await {
        Ok(text) => {
            let suggestions = parse_plan_suggestions(&text);
            Json(serde_json::json!({ "ok": true, "suggestions": suggestions })).into_response()
        }
        Err(e) => {
            log::error!("plan ai assist llm call failed: {e}");
            Json(serde_json::json!({ "ok": false, "error": "ai_assist_failed" })).into_response()
        }
    }
}
pub(super) fn parse_plan_suggestions(text: &str) -> Vec<PlanAiSuggestion> {
    let start = text.find('[');
    let end = text.rfind(']');
    if let (Some(s), Some(e)) = (start, end) {
        if e > s {
            if let Ok(v) = serde_json::from_str::<Vec<PlanAiSuggestion>>(&text[s..=e]) {
                return v;
            }
        }
    }
    Vec::new()
}

#[cfg(test)]
#[path = "default_status_tests.rs"]
mod default_status_tests;
