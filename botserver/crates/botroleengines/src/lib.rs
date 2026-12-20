//! Concrete engine adapters for distributed role workers.
//!
//! Role binaries stay thin executables and install this dispatcher once at
//! startup. It connects each role's job contract to the real application
//! engine: botdocs conversions for Office, botllm providers for Inference,
//! the botemail mailbox engine for Mail, the botautomation executor for
//! Agents and the botintegrations provider plane for Integrations. Unknown
//! roles keep the compatibility validation fallback.
//!
//! Each concrete engine is behind a Cargo feature (`office`, `inference`,
//! `mail`, `agents`, `integrations`) so a role executable only compiles its own
//! engine and unrelated heavy crates stay out of that build (`all` enables the
//! complete dispatcher for tests/compatibility).

#[cfg(any(
    feature = "inference",
    feature = "mail",
    feature = "agents",
    feature = "integrations"
))]
use std::future::Future;
#[cfg(feature = "agents")]
use std::sync::Arc;

#[cfg(feature = "office")]
use base64::Engine as _;
use botcontracts::jobs::JobRecord;
use botcontracts::roles::ExecutionRole;
use serde_json::Value;
#[cfg(any(feature = "office", feature = "inference", feature = "integrations"))]
use sha2::{Digest, Sha256};

#[cfg(any(feature = "office", feature = "inference", feature = "integrations"))]
fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(any(
    feature = "inference",
    feature = "mail",
    feature = "agents",
    feature = "integrations"
))]
fn block_on<F: Future>(future: F) -> Result<F::Output, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("role engine runtime: {error}"))?;
    Ok(runtime.block_on(future))
}

#[cfg(any(feature = "office", feature = "agents", feature = "integrations"))]
fn required_str<'a>(payload: &'a Value, key: &str) -> Result<&'a str, String> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{key} is required"))
}

#[cfg(feature = "office")]
fn office(job: &JobRecord, payload: &Value) -> Result<String, String> {
    let title = payload
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Document");
    let format = payload
        .get("source_format")
        .or_else(|| payload.get("input_format"))
        .or_else(|| payload.get("format"))
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase())
        .or_else(|| {
            payload
                .get("input_ref")
                .and_then(Value::as_str)
                .and_then(|reference| reference.rsplit('.').next())
                .map(|suffix| {
                    suffix
                        .split('@')
                        .next()
                        .unwrap_or(suffix)
                        .to_ascii_lowercase()
                })
        })
        .unwrap_or_else(|| "docx".to_string());
    match format.as_str() {
        "html" | "htm" => {
            let html = match payload
                .get("content_html")
                .or_else(|| payload.get("html"))
                .or_else(|| payload.get("content"))
                .and_then(Value::as_str)
            {
                Some(html) => html.to_string(),
                None => {
                    let encoded = required_str(payload, "content_base64")
                        .or_else(|_| required_str(payload, "input_base64"))?;
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(encoded)
                        .map_err(|error| format!("office html input decode: {error}"))?;
                    String::from_utf8(bytes)
                        .map_err(|error| format!("office html input utf-8: {error}"))?
                }
            };
            let bytes = botdocs::storage::convert_html_to_docx(title, &html)?;
            Ok(format!(
                "office://docx/{}/{}/{}",
                job.tenant_id,
                job.job_id,
                sha256_hex(&bytes)
            ))
        }
        "docx" => {
            let encoded = required_str(payload, "input_base64")
                .or_else(|_| required_str(payload, "content_base64"))?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|error| format!("office docx input decode: {error}"))?;
            let html = botdocs::storage::convert_docx_to_html(&bytes)?;
            Ok(format!(
                "office://html/{}/{}/{}",
                job.tenant_id,
                job.job_id,
                sha256_hex(html.as_bytes())
            ))
        }
        other => Err(format!("office engine does not support source format '{other}'")),
    }
}

#[cfg(feature = "inference")]
fn inference(job: &JobRecord, payload: &Value) -> Result<String, String> {
    let prompt = payload
        .get("prompt")
        .or_else(|| payload.get("prompt_text"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            payload
                .get("prompt_ref")
                .and_then(Value::as_str)
                .and_then(|reference| {
                    reference
                        .strip_prefix("inline://")
                        .or_else(|| reference.strip_prefix("inline:"))
                        .map(str::to_string)
                })
        })
        .ok_or_else(|| "inference engine requires prompt or inline prompt_ref".to_string())?;
    let model_hint = payload
        .get("model")
        .or_else(|| payload.get("model_hint"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let contract = botcontracts::ai::InferenceRequest {
        operation_id: job.job_id.clone(),
        tenant_id: job.tenant_id.clone(),
        actor_id: payload
            .get("actor_id")
            .and_then(Value::as_str)
            .unwrap_or("scale-inference")
            .to_string(),
        model_hint: model_hint.to_string(),
        prompt_ref: payload
            .get("prompt_ref")
            .and_then(Value::as_str)
            .unwrap_or("inline://prompt")
            .to_string(),
        budget: botcontracts::ai::TokenBudget {
            max_input_tokens: 128_000,
            max_output_tokens: 4_096,
            deadline_ms: 120_000,
        },
        idempotency_key: job.idempotency_key.clone(),
        correlation_id: None,
    };
    contract.validate()?;
    let profiles = botllm::profiles::load_profiles();
    let profile = profiles
        .iter()
        .find(|profile| {
            profile.id.as_str() == model_hint
                || (!profile.model.is_empty() && profile.model.as_str() == model_hint)
        })
        .or_else(|| profiles.first())
        .cloned()
        .ok_or_else(|| "inference engine: no LLM provider profile configured".to_string())?;
    let provider = botllm::provider_factory::create_llm_provider_from_url(
        &profile.url,
        Some(profile.model.clone()),
        None,
        None,
    );
    let generated = block_on(async move {
        provider
            .generate(
                &prompt,
                &serde_json::Value::Null,
                &profile.model,
                &profile.key,
            )
            .await
    })
    .map_err(|error| format!("inference runtime: {error}"))?;
    let response = generated.map_err(|error| format!("inference engine: {error}"))?;
    Ok(format!(
        "inference://result/{}/{}/{}",
        job.tenant_id,
        job.job_id,
        sha256_hex(response.as_bytes())
    ))
}

#[cfg(feature = "mail")]
fn mail(job: &JobRecord, _payload: &Value, pool: &botscale_pg::PgPool) -> Result<String, String> {
    block_on(botemail::poller::sync_accounts_once(pool))
        .map_err(|error| format!("mail runtime: {error}"))?
        .map_err(|error| format!("mail engine: {error}"))?;
    Ok(format!("mail://sync/{}/{}", job.tenant_id, job.job_id))
}

#[cfg(feature = "agents")]
fn agents(job: &JobRecord, payload: &Value, pool: &botscale_pg::PgPool) -> Result<String, String> {
    let run_id = uuid::Uuid::parse_str(required_str(payload, "run_id")?)
        .map_err(|error| format!("agents invalid run_id: {error}"))?;
    let service = Arc::new(botautomation::AutomationService::new(pool.clone()));
    block_on(botautomation::engine::execute_run(service, run_id))
        .map_err(|error| format!("agents runtime: {error}"))?;
    Ok(format!("agent-run://{}/run/{}", job.tenant_id, run_id))
}

#[cfg(feature = "integrations")]
fn integrations(
    job: &JobRecord,
    payload: &Value,
    pool: &botscale_pg::PgPool,
) -> Result<String, String> {
    let provider = required_str(payload, "provider")?;
    let action = payload
        .get("action")
        .or_else(|| payload.get("action_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "integration job missing action".to_string())?;
    let parse_uuid = |key: &str| -> Result<uuid::Uuid, String> {
        uuid::Uuid::parse_str(required_str(payload, key)?)
            .map_err(|error| format!("integration invalid {key}: {error}"))
    };
    let scope = botintegrations::scope::ConnectionScope {
        user_id: parse_uuid("user_id")?,
        org_id: parse_uuid("org_id")?,
        branch_id: parse_uuid("branch_id")?,
        bot_id: parse_uuid("bot_id")?,
    };
    let manager = botcoresecrets::SecretsManager::from_env()
        .map_err(|error| format!("integration vault unavailable: {error}"))?;
    let state = botintegrations::IntegrationState::new(
        pool.clone(),
        botintegrations::secrets::ConnectionVault::new(manager),
    );
    let params = payload.get("params").cloned().unwrap_or(Value::Null);
    let outcome = block_on(async {
        botintegrations::providers::invoke_registered(
            &state, &scope, provider, action, &params,
        )
        .await
    })
    .map_err(|error| format!("integrations runtime: {error}"))?
    .map_err(|error| format!("integrations engine: {error}"))?;
    Ok(format!(
        "integration://{}/result/{}/{}",
        job.tenant_id,
        job.job_id,
        sha256_hex(outcome.summary.as_bytes())
    ))
}

pub fn execute(
    role: ExecutionRole,
    job: &JobRecord,
    payload: &Value,
    pool: &botscale_pg::PgPool,
) -> Result<String, String> {
    match role {
        #[cfg(feature = "office")]
        ExecutionRole::Office => office(job, payload),
        #[cfg(feature = "inference")]
        ExecutionRole::Inference => inference(job, payload),
        #[cfg(feature = "mail")]
        ExecutionRole::Mail => mail(job, payload, pool),
        #[cfg(feature = "agents")]
        ExecutionRole::Agents => agents(job, payload, pool),
        #[cfg(feature = "integrations")]
        ExecutionRole::Integrations => integrations(job, payload, pool),
        _ => botscale_pg::worker::execute_job(role, job, payload),
    }
}

/// Install the engine dispatcher into the role worker process. Idempotent so
/// process tests that print metadata or call the handler twice stay safe.
pub fn install() -> Result<(), String> {
    match botscale_pg::worker::install_job_executor(Box::new(execute)) {
        Ok(()) => Ok(()),
        Err(error) if error == "job executor already installed" => Ok(()),
        Err(error) => Err(error),
    }
}
