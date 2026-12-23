use super::*;
use super::prompts::{
    build_generation_prompt_with_context, build_personalization_prompt_with_context,
};
use axum::http::HeaderMap;

#[derive(Debug, Clone)]
pub(super) struct ContactInfo {
    pub(super) first_name: Option<String>,
    pub(super) last_name: Option<String>,
    pub(super) email: Option<String>,
    pub(super) phone: Option<String>,
    pub(super) company: Option<String>,
}

pub(super) fn get_llm_config(
    state: &Arc<AppState>,
    bot_id: Uuid,
) -> Result<(String, String, String), String> {
    let llm_url = (state.get_config)(&bot_id, "llm-url", Some("")).unwrap_or_else(|e| { log::warn!("config read failed: {e}"); String::new() });
    let llm_model = (state.get_config)(&bot_id, "llm-model", None).unwrap_or_else(|e| { log::warn!("config read failed: {e}"); String::new() });
    let llm_key = (state.get_config)(&bot_id, "llm-key", None).unwrap_or_else(|e| { log::warn!("config read failed: {e}"); String::new() });
    Ok((llm_url, llm_model, llm_key))
}

/// #4539 — bounded bot prompt/skill context for campaign generation. A failed
/// lookup is logged and reported through `notes`; generation still proceeds.
fn campaign_context(
    state: &Arc<AppState>,
    bot_id: Uuid,
    query: &str,
    skill_ref: Option<&str>,
) -> botlib::bot_context::BotPromptContext {
    match state.conn.get() {
        Ok(mut conn) => botlib::bot_context::load_for_bot(
            &mut conn,
            bot_id,
            &botlib::work_path::get_work_path(),
            query,
            skill_ref,
        ),
        Err(error) => {
            let mut context = botlib::bot_context::BotPromptContext::default();
            context
                .notes
                .push(format!("bot context skipped: db pool unavailable: {error}"));
            context
        }
    }
}

pub async fn generate_campaign_content(
    state: &Arc<AppState>,
    bot_id: Uuid,
    req: ContentGenerationRequest,
) -> Result<ContentGenerationResult, String> {
    let (_llm_url, llm_model, llm_key) = get_llm_config(state, bot_id)?;
    let query = format!(
        "{} {} {}",
        req.channel, req.goal, req.audience_description
    );
    let context = campaign_context(state, bot_id, &query, req.skill_ref.as_deref());
    for note in &context.notes {
        log::warn!("Campaign AI context: {note}");
    }

    let prompt = build_generation_prompt_with_context(&req, &context.render_for_prompt());
    let config = serde_json::json!({
        "temperature": 0.7,
        "max_tokens": 2000,
    });

    let response = (state.llm_generate)(&prompt, &config, &llm_model, &llm_key)
        .map_err(|e| format!("LLM generation failed: {}", e))?;

    parse_llm_response(&response)
}

pub(super) fn parse_llm_response(response: &str) -> Result<ContentGenerationResult, String> {
    let json_start = response.find('{').or_else(|| response.find('['));
    let json_end = response.rfind('}').or_else(|| response.rfind(']'));

    if let (Some(start), Some(end)) = (json_start, json_end) {
        let json_str = &response[start..=end];
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json_str) {
            let subject = parsed
                .get("subject")
                .and_then(|s| s.as_str())
                .map(String::from);
            let body = parsed
                .get("body")
                .and_then(|b| b.as_str())
                .unwrap_or("")
                .to_string();
            let cta = parsed
                .get("cta")
                .and_then(|c| c.as_str())
                .map(String::from);

            let mut variations = Vec::new();
            if let Some(vars) = parsed.get("variations").and_then(|v| v.as_array()) {
                for v in vars {
                    variations.push(ContentVariation {
                        name: v
                            .get("name")
                            .and_then(|n| n.as_str())
                            .unwrap_or("")
                            .to_string(),
                        body: v
                            .get("body")
                            .and_then(|b| b.as_str())
                            .unwrap_or("")
                            .to_string(),
                        tone: v
                            .get("tone")
                            .and_then(|t| t.as_str())
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }

            return Ok(ContentGenerationResult {
                subject,
                body,
                headline: None,
                cta,
                suggested_images: vec![],
                variations,
            });
        }
    }

    Ok(ContentGenerationResult {
        subject: Some(response.lines().next().unwrap_or("").to_string()),
        body: response.to_string(),
        headline: None,
        cta: Some("Learn More".to_string()),
        suggested_images: vec![],
        variations: vec![],
    })
}

/// Resolve (org_id, branch_id) from verified caller claims (#2890); nil/missing
/// values fall back to the default bot scope. Pure, so it is unit-testable.
fn resolve_scope(
    caller_org: Option<Uuid>,
    caller_branch: Option<Uuid>,
    default_org: Uuid,
    default_branch: Uuid,
) -> (Uuid, Uuid) {
    let org_id = caller_org.filter(|id| !id.is_nil()).unwrap_or(default_org);
    let branch_id = caller_branch.filter(|id| !id.is_nil()).unwrap_or(default_branch);
    (org_id, branch_id)
}

pub async fn personalize_content(
    state: &Arc<AppState>,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    req: PersonalizationRequest,
) -> Result<PersonalizationResult, String> {
    let mut conn = state
        .conn
        .get()
        .map_err(|e| format!("DB error: {}", e))?;

    let contact = xrm_contacts::table
        .filter(xrm_contacts::id.eq(req.contact_id))
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .filter(xrm_contacts::org_id.eq(org_id))
        .select((
            xrm_contacts::first_name,
            xrm_contacts::last_name,
            xrm_contacts::email,
            xrm_contacts::phone,
            xrm_contacts::company,
        ))
        .first::<(
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        )>(&mut conn)
        .map_err(|_| "Contact not found".to_string())?;

    let contact_info = ContactInfo {
        first_name: contact.0,
        last_name: contact.1,
        email: contact.2,
        phone: contact.3,
        company: contact.4,
    };

    let context = req.context.unwrap_or(serde_json::Value::Null);
    let bot_context = campaign_context(state, bot_id, &req.template, None);
    for note in &bot_context.notes {
        log::warn!("Campaign personalization context: {note}");
    }
    let prompt = build_personalization_prompt_with_context(
        &contact_info,
        &req.template,
        &context,
        &bot_context.render_for_prompt(),
    );

    let (_llm_url, llm_model, llm_key) = get_llm_config(state, bot_id)?;

    let config = serde_json::json!({
        "temperature": 0.5,
        "max_tokens": 1000,
    });

    let response = (state.llm_generate)(&prompt, &config, &llm_model, &llm_key)
        .map_err(|e| format!("LLM personalization failed: {}", e))?;

    let variables = extract_variables(&req.template);

    Ok(PersonalizationResult {
        personalized_content: response,
        variables_used: variables,
    })
}

pub(super) fn extract_variables(template: &str) -> Vec<String> {
    let mut vars = Vec::new();
    let mut in_brace = false;
    let mut current = String::new();

    for c in template.chars() {
        match c {
            '{' => {
                in_brace = true;
                current.clear();
            }
            '}' if in_brace => {
                in_brace = false;
                if !current.is_empty() {
                    vars.push(current.clone());
                }
                current.clear();
            }
            _ if in_brace => current.push(c),
            _ => {}
        }
    }

    vars
}

pub async fn generate_ab_test_variations(
    state: &Arc<AppState>,
    bot_id: Uuid,
    req: ABTestRequest,
) -> Result<Vec<ABTestResult>, String> {
    let mut results = Vec::new();

    for (i, variation) in req.variations.iter().enumerate() {
        let prompt = format!(
            r#"Evaluate this marketing variation:

Name: {}
Subject: {}
Body: {}

Provide a JSON response:
{{
  "opens": <estimated opens 0-100>,
  "clicks": <estimated clicks 0-100>,
  "open_rate": <percentage>,
  "click_rate": <percentage>
}}"#,
            variation.name,
            variation.subject.as_deref().unwrap_or("N/A"),
            variation.body
        );

        let config = serde_json::json!({
            "temperature": 0.3,
            "max_tokens": 200,
        });

        let (_llm_url, llm_model, llm_key) = get_llm_config(state, bot_id)?;

        let response = (state.llm_generate)(&prompt, &config, &llm_model, &llm_key)
            .unwrap_or_else(|e| { log::warn!("LLM generation failed: {e}"); String::new() });

        let parsed: serde_json::Value = serde_json::from_str(&response).unwrap_or(
            serde_json::json!({
                "opens": 50,
                "clicks": 10,
                "open_rate": 50.0,
                "click_rate": 10.0
            }),
        );

        results.push(ABTestResult {
            variation_id: format!("variation_{}", i),
            opens: parsed.get("opens").and_then(|v| v.as_i64()).unwrap_or(50),
            clicks: parsed.get("clicks").and_then(|v| v.as_i64()).unwrap_or(10),
            open_rate: parsed
                .get("open_rate")
                .and_then(|v| v.as_f64())
                .unwrap_or(50.0),
            click_rate: parsed
                .get("click_rate")
                .and_then(|v| v.as_f64())
                .unwrap_or(10.0),
            winner: false,
        });
    }

    if let Some(winner) = results
        .iter()
        .max_by(|a, b| a.open_rate.partial_cmp(&b.open_rate).unwrap_or(std::cmp::Ordering::Equal))
    {
        let winner_id = winner.variation_id.clone();
        for r in &mut results {
            r.winner = r.variation_id == winner_id;
        }
    }

    Ok(results)
}

#[derive(Debug, Deserialize)]
pub struct GenerateContentRequest {
    pub channel: String,
    pub goal: String,
    pub audience_description: String,
    pub template_variables: Option<serde_json::Value>,
    pub tone: Option<String>,
    pub length: Option<String>,
    /// Optional installed skill id/name (also accepts `playbook`/`skill`).
    #[serde(default, alias = "playbook", alias = "skill")]
    pub skill_ref: Option<String>,
}

pub async fn generate_content_api(
    State(state): State<Arc<AppState>>,
    Json(req): Json<GenerateContentRequest>,
) -> Result<Json<ContentGenerationResult>, (StatusCode, String)> {
    // #4539 — use the resolved default bot so PROMPT.md and bot_skills are
    // loaded for the same bot the campaign belongs to, not the nil UUID.
    let (_, _, bot_id) = state.get_scope();

    let internal_req = ContentGenerationRequest {
        channel: req.channel,
        goal: req.goal,
        audience_description: req.audience_description,
        template_variables: req.template_variables,
        tone: req.tone,
        length: req.length,
        skill_ref: req.skill_ref,
    };

    generate_campaign_content(&state, bot_id, internal_req).await
        .map(Json).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

#[derive(Debug, Deserialize)]
pub struct PersonalizeRequest {
    pub template: String,
    pub contact_id: Uuid,
    pub context: Option<serde_json::Value>,
}

pub async fn personalize_api(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<PersonalizeRequest>,
) -> Result<Json<PersonalizationResult>, (StatusCode, String)> {
    // Scope from the verified caller (#2890): JWT claims win, default is the
    // fallback. `branch_from_jwt_pool` also resolves opaque suite tokens.
    let (default_org, default_branch, bot_id) = state.get_scope();
    let caller_branch = crate::scope::branch_from_jwt_pool(&headers, &state.conn);
    let caller_org = botsecurity_core::verified_jwt::bearer_token(&headers)
        .and_then(|token| botsecurity_core::verified_jwt::verify_saas_jwt(token).ok())
        .and_then(|claims| claims.org_id);
    let (org_id, branch_id) = resolve_scope(caller_org, caller_branch, default_org, default_branch);
    if branch_id.is_nil() {
        return Err((StatusCode::INTERNAL_SERVER_ERROR, "no tenant scope".to_string()));
    }

    let internal_req = PersonalizationRequest {
        template: req.template,
        contact_id: req.contact_id,
        context: req.context,
    };

    personalize_content(&state, org_id, branch_id, bot_id, internal_req).await
        .map(Json).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

/// Studio image generation via BotModels (aggregated image-gen APIs).
/// The browser never talks to BotModels directly: keys stay server-side.
#[derive(Debug, Deserialize)]
pub struct StudioImageRequest {
    pub prompt: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

struct StudioConfigAdapter<'a>(&'a crate::state::GetConfigFn);

impl botmultimodal::multimodal::ConfigProvider for StudioConfigAdapter<'_> {
    fn get_config(&self, bot_id: &uuid::Uuid, key: &str, default: Option<&str>) -> Option<String> {
        (self.0)(bot_id, key, default).ok()
    }
}

pub async fn generate_studio_image(
    State(state): State<Arc<AppState>>,
    Json(req): Json<StudioImageRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let bot_id = Uuid::nil();
    let adapter = StudioConfigAdapter(&state.get_config);
    let client = botmultimodal::multimodal::BotModelsClient::from_provider_all(&adapter, &bot_id);

    if !client.is_enabled() {
        return Err((
            StatusCode::BAD_REQUEST,
            "BotModels image generation is not enabled. Set botmodels-enabled=true and botmodels-host/port/api-key in the bot configuration."
                .to_string(),
        ));
    }

    match client.generate_image(&req.prompt).await {
        Ok(url) => Ok(Json(serde_json::json!({
            "success": true,
            "url": url,
        }))),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, format!("Image generation failed: {e}"))),
    }
}

#[cfg(test)]
#[path = "body_tests.rs"]
mod tests;
