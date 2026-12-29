//! `api::core` — split per #1443 (AGENTS.md 450-line rule).

use super::*;

#[derive(Debug, Serialize)]
pub struct ActionResponse {
    pub success: bool,
    pub message: Option<String>,
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_kind: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CapabilitiesResponse {
    pub success: bool,
    pub capabilities: Vec<crate::capability_registry::Capability>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CancelRunRequest {
    /// Optional selection guard in addition to authenticated run ownership.
    pub project_id: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PipelineQuery {
    pub mode: Option<String>,
}

pub(crate) fn parse_use_case(s: &str) -> Option<VibeUseCase> {
    match s {
        "software_development" => Some(VibeUseCase::SoftwareDevelopment),
        "customer_support" => Some(VibeUseCase::CustomerSupport),
        "financial_analysis" => Some(VibeUseCase::FinancialAnalysis),
        _ => None,
    }
}

/// Classifies a failed executor dispatch into the stable `failure_kind`
/// values shared by direct REST, run execution and MCP responses. Dispatch
/// errors happen before a handler records a result, so they must stay
/// distinguishable from handler failures and missing results.
pub(crate) fn dispatch_failure_kind(error: &str) -> &'static str {
    let lower = error.to_ascii_lowercase();
    if error.contains("não registrada")
        || error.contains("não encontrada")
        || lower.contains("unknown tool")
        || lower.contains("not registered")
        || lower.contains("not found")
    {
        "unknown_tool"
    } else if error.contains("não disponível para caso de uso")
        || lower.contains("not available for use case")
    {
        "unavailable_capability"
    } else if error.contains("Parâmetro obrigatório")
        || error.contains("Parâmetro desconhecido")
        || error.contains("Argument '")
        || error.contains("Required argument")
        || error.contains("Missing required argument")
        || error.contains("Unknown argument")
        || error.contains("must be a string")
        || error.contains("must be a boolean")
        || error.contains("must be an integer")
        || error.contains("must be an array")
        || error.contains("must be an object")
        || error.contains("must not be empty")
        || error.contains("is not an allowed value")
        || error.contains("is outside the allowed range")
        || error.contains("must contain only strings")
    {
        "invalid_arguments"
    } else {
        "execution_failed"
    }
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct SiteEnvQuery {
    #[serde(default)]
    pub(crate) env: Option<String>,
}

/// Resolve the site environment from `?env=` (query wins over body).
pub(crate) fn parse_site_env_param(
    query: &Option<String>,
    body: Option<&str>,
) -> Option<crate::site_env::SiteEnv> {
    let raw = query.as_deref().or(body)?;
    crate::site_env::SiteEnv::parse(raw)
}
