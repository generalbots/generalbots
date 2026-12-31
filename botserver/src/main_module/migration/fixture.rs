//! Deterministic, idempotent sample fixture for the Migration app (#4757).
//!
//! The fixture builds one synthetic export bundle and stores it under a
//! deterministic import id derived from the caller's org, branch, bot and mode.
//! A second call for the same scope returns the same import without writing a
//! second bundle, report or audit event. Direct imports and resumable ZIP jobs
//! use separate ids, so one flow never blocks the other.

use std::io::{Cursor, Write};
use std::sync::Arc;

use axum::extract::{Extension, Json, State};
use axum::http::{HeaderMap, StatusCode};
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

use super::engine_routes::{JobQuery, scope as resolve_scope};
use super::plan::DryRunPlan;
use super::{ApiError, api_error, api_error_internal, apply, bundle_worker, drive_write, parse, plan};
use super::scope::TenantScope;

pub(super) const FIXTURE_KIND: &str = "migration-sample";
pub(super) const MODE_EXPORT: &str = "export";
pub(super) const MODE_ZIP_JOB: &str = "zip-job";

const SAMPLE_MANIFEST: &str = r#"{
  "format": "gb-migration-bundle",
  "version": 1,
  "source": "sample assistant export",
  "exported_at": "2026-01-01T00:00:00Z",
  "skills": [{ "slug": "sample-digest" }],
  "files": [{ "path": "notes/welcome.txt", "mime": "text/plain" }]
}"#;
const SAMPLE_CONVERSATIONS: &str = concat!(
    "{\"id\":\"sample-welcome\",\"title\":\"Sample onboarding chat\",\"messages\":",
    "[{\"role\":1,\"content\":\"How do I test the migration sample?\"},",
    "{\"role\":2,\"content\":\"Upload the sample bundle and review the dry run before applying.\"}]}\n",
    "{\"id\":\"sample-followup\",\"title\":\"Sample follow-up chat\",\"messages\":",
    "[{\"role\":1,\"content\":\"What happens when I pause the ZIP job?\"},",
    "{\"role\":2,\"content\":\"The worker finishes the current item and stops at a saved checkpoint.\"}]}\n",
);
const SAMPLE_MEMORIES: &str = r#"{
  "items": [
    { "id": "sample-language", "key": "sample.language", "value": "Concise summaries", "kind": "preference" },
    { "id": "sample-format", "key": "sample.output_format", "value": "Plain text with short headings", "kind": "preference" }
  ]
}"#;
// A prior direct import must not leave the ZIP exercise with zero pending
// work. The empty value is intentionally rejected by the normal parser.
const ZIP_JOB_MEMORIES: &str = r#"{
  "items": [
    { "id": "zip-summary", "key": "sample.zip.summary", "value": "Brief", "kind": "preference" },
    { "id": "zip-layout", "key": "sample.zip.layout", "value": "List", "kind": "preference" },
    { "id": "zip-review", "key": "sample.zip.review", "value": "", "kind": "preference" }
  ]
}"#;
const ZIP_JOB_REVISION: &str = "zip-job-v2";

pub(super) fn sample_job_id(scope: &TenantScope) -> Uuid {
    fixture_import_id(scope.org_id, scope.branch_id, scope.bot_id, ZIP_JOB_REVISION)
}

const SAMPLE_SKILL: &str = r#"{
  "slug": "sample-digest",
  "name": "Sample Digest",
  "description": "Synthetic sample skill package from the migration fixture.",
  "tools": [
    { "name": "digest", "source": "TALK \"Sample digest ready\"" }
  ]
}"#;
const SAMPLE_FILE: &str = "General Bots migration sample attachment.\n";

#[derive(Debug, Default, Deserialize)]
pub(super) struct FixtureRequest {
    #[serde(default)]
    pub bot_id: Option<String>,
    #[serde(default)]
    pub resumable: bool,
    #[serde(default)]
    pub mode: Option<String>,
}

/// Deterministic import id: one fixture per org, branch, bot and mode.
pub(super) fn fixture_import_id(
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    mode: &str,
) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("migration-fixture:{org_id}:{branch_id}:{bot_id}:{mode}").as_bytes(),
    )
}

/// Synthetic export bundle bytes. Every entry, timestamp and compression method
/// is fixed, so the archive and its SHA-256 are identical on every build.
pub(super) fn sample_bundle_bytes() -> Result<Vec<u8>, String> {
    build_sample_bundle(SAMPLE_MEMORIES)
}

fn build_sample_bundle(memories: &str) -> Result<Vec<u8>, String> {
    let fixed = zip::DateTime::from_date_and_time(2026, 1, 1, 0, 0, 0)
        .map_err(|err| format!("invalid fixture timestamp: {err}"))?;
    let entries: [(&str, &[u8]); 5] = [
        ("manifest.json", SAMPLE_MANIFEST.as_bytes()),
        ("conversations.jsonl", SAMPLE_CONVERSATIONS.as_bytes()),
        ("memories.json", memories.as_bytes()),
        ("skills/sample-digest/skill.json", SAMPLE_SKILL.as_bytes()),
        ("files/notes/welcome.txt", SAMPLE_FILE.as_bytes()),
    ];
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in entries {
        let options = zip::write::FileOptions::<()>::default()
            .compression_method(zip::CompressionMethod::Stored)
            .last_modified_time(fixed);
        writer
            .start_file(name, options)
            .map_err(|error| format!("fixture zip entry: {error}"))?;
        writer
            .write_all(body)
            .map_err(|error| format!("fixture zip write: {error}"))?;
    }
    writer
        .finish()
        .map(|cursor| cursor.into_inner())
        .map_err(|error| format!("fixture zip finish: {error}"))
}

fn requested_bot(headers: &HeaderMap, raw: Option<&String>) -> Result<Option<Uuid>, ApiError> {
    let Some(value) = raw else {
        return Ok(None);
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Uuid::parse_str(trimmed).map(Some).map_err(|_| {
        api_error(
            &botcore::i18n::locale_from_headers(headers),
            StatusCode::BAD_REQUEST,
            "error-http-400",
        )
    })
}

async fn stored_plan(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> Option<DryRunPlan> {
    match drive_write::read_report(state, scope, import_id, "dry-run").await {
        Ok(body) => match serde_json::from_str::<DryRunPlan>(&body) {
            Ok(plan) => Some(plan),
            Err(error) => {
                log::warn!("migration fixture dry-run report is unreadable: {error}");
                None
            }
        },
        Err(_) => None,
    }
}

async fn stored_verification(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> Option<Value> {
    match drive_write::read_report(state, scope, import_id, "report").await {
        Ok(body) => serde_json::from_str::<Value>(&body).ok(),
        Err(_) => None,
    }
}

async fn job_summary(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: Uuid,
) -> Result<Option<Value>, ApiError> {
    if !bundle_worker::is_registered(state, scope, import_id)? {
        return Ok(None);
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_internal("migration fixture pool", error))?;
    let job = super::engine_store::MigrationStore::get_job(
        &mut conn,
        scope.org_id,
        scope.branch_id,
        import_id,
    )
    .map_err(|error| api_error_internal("migration fixture job", error))?;
    Ok(job.map(|job| {
        json!({
            "id": job.id,
            "state": job.state,
            "counters": job.counters,
        })
    }))
}

/// Admin action: seed (or read back) the deterministic sample export bundle in
/// the caller's org/branch/bot scope. Re-running never duplicates the fixture.
pub(super) async fn seed(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<FixtureRequest>,
) -> Result<Json<Value>, ApiError> {
    let bot_id = requested_bot(&headers, request.bot_id.as_ref())?;
    let scope = resolve_scope(
        &state,
        &headers,
        &user,
        &JobQuery {
            bot_id,
            limit: None,
            offset: None,
        },
    )?;
    let requested_mode = request
        .mode
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(if request.resumable {
            MODE_ZIP_JOB
        } else {
            MODE_EXPORT
        });
    let mode = match requested_mode {
        MODE_EXPORT | MODE_ZIP_JOB if !request.resumable || requested_mode == MODE_ZIP_JOB => {
            requested_mode
        }
        _ => {
            return Err(api_error(
                &botcore::i18n::locale_from_headers(&headers),
                StatusCode::BAD_REQUEST,
                "error-http-400",
            ));
        }
    };
    let resumable = request.resumable || mode == MODE_ZIP_JOB;
    let import_id = if resumable {
        sample_job_id(&scope)
    } else {
        fixture_import_id(scope.org_id, scope.branch_id, scope.bot_id, mode)
    };
    let key = import_id.to_string();
    let bytes = if resumable {
        build_sample_bundle(ZIP_JOB_MEMORIES)
    } else {
        sample_bundle_bytes()
    }.map_err(|error| api_error_internal("migration fixture bundle", error))?;
    let parsed = parse::parse_bundle(&bytes).map_err(|error| {
        log::warn!("migration fixture bundle refused: {error}");
        error.api_error()
    })?;
    let fresh_plan = plan::plan_bundle(&parsed, &scope, &state)?;
    let existing_plan = stored_plan(&state, &scope, &key).await;
    let verification = stored_verification(&state, &scope, &key).await;
    let mut created = false;

    if verification.is_none() && existing_plan.is_none() {
        drive_write::put_bundle(&state, &scope, &key, bytes)
            .await
            .map_err(|error| api_error_internal("migration fixture bundle store", error))?;
        drive_write::put_report(
            &state,
            &scope,
            &key,
            "dry-run",
            &fresh_plan.to_json().to_string(),
        )
        .await
        .map_err(|error| api_error_internal("migration fixture report store", error))?;
        apply::record_dry_run(&state, &scope, import_id, &fresh_plan).await;
        created = true;
    }

    let plan_for_response = match existing_plan.as_ref() {
        Some(plan) => plan,
        None => &fresh_plan,
    };
    if resumable && verification.is_none() {
        if !bundle_worker::is_registered(&state, &scope, import_id)? {
            bundle_worker::register(&state, &scope, import_id, plan_for_response)?;
        }
    }
    let job = job_summary(&state, &scope, import_id).await?;
    let phase = if verification.is_some() {
        "verification"
    } else {
        "dry-run"
    };
    Ok(Json(json!({
        "fixture": FIXTURE_KIND,
        "mode": mode,
        "import_id": import_id,
        "job_id": job.as_ref().and_then(|value| value.get("id")).cloned(),
        "resumable": resumable,
        "created": created,
        "phase": phase,
        "dry_run": plan_for_response.to_json(),
        "verification": verification,
        "job": job,
    })))
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
