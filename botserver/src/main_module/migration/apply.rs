//! Running a plan: item by item, failure by failure.
//!
//! The dry run is not a promise, it is the *same* plan the apply walks — the
//! apply re-reads the stored bundle, re-parses it and re-plans it, so what it
//! executes is exactly what the operator approved. Each item then runs on its
//! own: a conversation that fails to encrypt, a file the store refuses, a tool
//! whose name collides — each becomes one failed item with its own reason, and
//! every other item in the bundle still imports.

use std::collections::HashMap;

use botcore::shared::state::AppState;
use chrono::Utc;
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

use super::audit::{self, AuditRecord, EVENT_APPLIED, EVENT_DRY_RUN};
use super::bundle::ItemStatus;
use super::drive_write;
use super::parse;
use super::plan::{self, DryRunPlan, ItemReport};
use super::report::{self, SpotCheck, TenantSummary, VerificationReport};
use super::scope::TenantScope;
use super::spot_checks;
use super::{api_error, ApiError};

/// What one import run produced.
#[derive(Debug, Clone, Serialize)]
pub struct ApplyOutcome {
    pub import_id: Uuid,
    pub plan: DryRunPlan,
    pub report: VerificationReport,
    /// Drive key of the written report object.
    pub report_key: String,
    /// Drive key of the audit record.
    pub audit_key: String,
}

/// The final state of one item, after the apply walked it.
#[derive(Debug, Clone)]
struct ItemUpdate {
    status: ItemStatus,
    target: Option<String>,
    reason: Option<String>,
}

/// Applies a stored bundle, and writes both the verification report and the
/// audit record.
pub async fn apply_bundle(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: Uuid,
) -> Result<ApplyOutcome, ApiError> {
    let bytes = drive_write::read_bundle(state, scope, &import_id.to_string())
        .await
        .map_err(|error| api_error_internal("migration apply: bundle read", error))?;
    let parsed = parse::parse_bundle(&bytes)
        .map_err(|error| api_error_storage("migration apply: bundle", error))?;
    let plan = plan::plan_bundle(&parsed, scope, state)?;

    if let Err(error) = drive_write::put_report(
        state,
        scope,
        &import_id.to_string(),
        "dry-run",
        &plan.to_json().to_string(),
    )
    .await
    {
        log::warn!("dry-run report could not be stored: {error}");
    }

    let started_at = Utc::now();
    let mut updates = seed_updates(&plan);
    apply_items(state, scope, &parsed, &bytes, &mut updates).await;
    let items = rebuild(&plan, &updates);

    let spot_checks = spot_checks_for(state, scope, &parsed).await;
    let conversation_keys = parsed
        .bundle
        .conversations
        .iter()
        .map(|conversation| conversation.source_key())
        .collect::<Vec<_>>();
    let isolation = report::isolation_check(
        state,
        scope,
        &conversation_keys,
        &plan::memory_keys(&parsed.bundle),
        &plan::tool_names(&parsed.bundle),
        &plan::file_paths(&parsed.bundle, scope),
    )?;
    let finished_at = Utc::now();

    let report = VerificationReport {
        phase: "verification".to_string(),
        import_id,
        source: parsed.bundle.source.clone(),
        bundle_sha256: parsed.bundle_sha256.clone(),
        bundle_bytes: parsed.bundle_bytes,
        started_at,
        finished_at,
        tenant: TenantSummary::of(scope),
        counts: report::counts(&items),
        totals: report::totals(&items),
        items,
        spot_checks,
        isolation,
    };

    let report_key = drive_write::put_report(
        state,
        scope,
        &import_id.to_string(),
        "report",
        &report.to_json().unwrap_or_else(Default::default),
    )
    .await
    .unwrap_or_else(Default::default);

    let audit_key = write_audit(state, scope, import_id, EVENT_APPLIED, &report).await;

    Ok(ApplyOutcome {
        import_id,
        plan,
        report,
        report_key,
        audit_key,
    })
}

/// The starting point of every item: what the plan said, with an already
/// present item already reported as skipped.
fn seed_updates(plan: &DryRunPlan) -> HashMap<String, ItemUpdate> {
    let mut updates: HashMap<String, ItemUpdate> = HashMap::new();
    for item in &plan.items {
        let update = match item.status {
            ItemStatus::New => ItemUpdate {
                status: ItemStatus::New,
                target: None,
                reason: None,
            },
            ItemStatus::Duplicate => ItemUpdate {
                status: ItemStatus::Skipped,
                target: item.target.clone(),
                reason: Some("already imported by an earlier run".to_string()),
            },
            ItemStatus::Rejected => ItemUpdate {
                status: ItemStatus::Rejected,
                target: None,
                reason: item.reason.clone(),
            },
            ItemStatus::Imported | ItemStatus::Skipped | ItemStatus::Failed => ItemUpdate {
                status: ItemStatus::Skipped,
                target: item.target.clone(),
                reason: Some("nothing to do".to_string()),
            },
        };
        updates.insert(item.source_key.clone(), update);
    }
    updates
}

/// Walks every item. Each item is isolated: nothing here returns early.
async fn apply_items(
    state: &Arc<AppState>,
    scope: &TenantScope,
    parsed: &super::parse::ParsedBundle,
    bytes: &[u8],
    updates: &mut HashMap<String, ItemUpdate>,
) {
    for conversation in &parsed.bundle.conversations {
        let key = conversation.source_key();
        if updates.get(&key).map(|update| update.status) != Some(ItemStatus::New) {
            continue;
        }
        let outcome = super::store::write_conversation(
            state,
            scope,
            &key,
            &parsed.bundle.source,
            conversation,
        );
        record(updates, key, outcome, |session| session.to_string());
    }
    for memory in &parsed.bundle.memories {
        let key = memory.source_key();
        if updates.get(&key).map(|update| update.status) != Some(ItemStatus::New) {
            continue;
        }
        let outcome = super::store::write_memory(state, scope, memory);
        record(updates, key, outcome, |written| written);
    }
    for skill in &parsed.bundle.skills {
        let key = skill.source_key();
        if updates.get(&key).map(|update| update.status) != Some(ItemStatus::New) {
            continue;
        }
        let mut drive_error: Option<String> = None;
        for tool in &skill.tools {
            if let Err(error) = drive_write::put_skill_tool(state, scope, skill, tool).await {
                drive_error = Some(error);
                break;
            }
        }
        let outcome = match drive_error {
            Some(error) => Err(error),
            None => super::store::write_skill(state, scope, skill).map(|names| names.join(",")),
        };
        record(updates, key, outcome, |written| written);
    }
    for file in &parsed.bundle.files {
        let key = file.source_key();
        if updates.get(&key).map(|update| update.status) != Some(ItemStatus::New) {
            continue;
        }
        // The file's bytes are read out of the stored archive, item by item, so
        // a bundle of large files never materialises in memory at once.
        let file_bytes = match parse::read_file_bytes(bytes, &file.path) {
            Ok(file_bytes) => file_bytes,
            Err(error) => {
                record_failure(updates, key, error.code().to_string());
                continue;
            }
        };
        if let Err(error) = drive_write::put_file(state, scope, file, file_bytes).await {
            record_failure(updates, key, error);
            continue;
        }
        let outcome = super::store::write_file_index(state, scope, file);
        record(updates, key, outcome, |written| written);
    }
}

/// Records one item's outcome. A failure never propagates: it becomes the
/// item's status and its reason.
fn record<T, F>(
    updates: &mut HashMap<String, ItemUpdate>,
    key: String,
    outcome: Result<T, String>,
    target: F,
) where
    F: FnOnce(T) -> String,
{
    match outcome {
        Ok(written) => match updates.get_mut(&key) {
            Some(update) => {
                update.status = ItemStatus::Imported;
                update.target = Some(target(written));
                update.reason = None;
            }
            None => log::warn!("import item {key} disappeared from the plan"),
        },
        Err(error) => record_failure(updates, key, error),
    }
}

fn record_failure(updates: &mut HashMap<String, ItemUpdate>, key: String, reason: String) {
    log::warn!("import item {key} failed: {reason}");
    if let Some(update) = updates.get_mut(&key) {
        update.status = ItemStatus::Failed;
        update.reason = Some(reason);
        update.target = None;
    }
}

/// Rebuilds the item list with the applied statuses, in the plan's own order.
fn rebuild(plan: &DryRunPlan, updates: &HashMap<String, ItemUpdate>) -> Vec<ItemReport> {
    plan.items
        .iter()
        .map(|item| {
            let update = updates.get(&item.source_key);
            ItemReport {
                kind: item.kind,
                source_key: item.source_key.clone(),
                label: item.label.clone(),
                status: update
                    .map(|update| update.status)
                    .unwrap_or(ItemStatus::Failed),
                fingerprint: item.fingerprint.clone(),
                bytes: item.bytes,
                reason: update
                    .and_then(|update| update.reason.clone())
                    .or_else(|| item.reason.clone()),
                target: update
                    .and_then(|update| update.target.clone())
                    .or_else(|| item.target.clone()),
            }
        })
        .collect()
}

/// A bounded read-back sample: the first item of every kind, so the report
/// always shows one comparison per object type without reading a thousand
/// objects.
async fn spot_checks_for(
    state: &Arc<AppState>,
    scope: &TenantScope,
    parsed: &super::parse::ParsedBundle,
) -> Vec<SpotCheck> {
    let mut out: Vec<SpotCheck> = Vec::new();
    if let Some(conversation) = parsed.bundle.conversations.first() {
        out.push(
            spot_checks::conversation(
                state,
                scope,
                &conversation.source_key(),
                &conversation.title,
                conversation.bytes(),
            )
            .await
            .unwrap_or_else(|_| missing(conversation.source_key(), "conversation")),
        );
    }
    if let Some(memory) = parsed.bundle.memories.first() {
        out.push(
            spot_checks::memory(
                state,
                scope,
                &memory.source_key(),
                &memory.key,
                memory.bytes(),
            )
            .await
            .unwrap_or_else(|_| missing(memory.source_key(), "memory")),
        );
    }
    if let Some(skill) = parsed.bundle.skills.first() {
        if let Some(tool) = skill.tools.first() {
            out.push(
                spot_checks::skill(
                    state,
                    scope,
                    &skill.slug,
                    &tool.name,
                    &skill.name,
                    skill.bytes(),
                )
                .await
                .unwrap_or_else(|_| missing(skill.source_key(), "skill")),
            );
        }
    }
    if let Some(file) = parsed.bundle.files.first() {
        out.push(
            spot_checks::file(
                state,
                scope,
                &file.source_key(),
                &file.fingerprint(),
                &super::identity::file_name(&file.path),
                &file.path,
                file.bytes,
            )
            .await
            .unwrap_or_else(|_| missing(file.source_key(), "file")),
        );
    }
    out
}

fn missing(source_key: String, kind: &str) -> SpotCheck {
    SpotCheck {
        kind: super::bundle::ItemKind::parse(kind).unwrap_or(super::bundle::ItemKind::File),
        source_key,
        label: String::new(),
        source_bytes: 0,
        target_bytes: 0,
        owner: String::new(),
        matches: false,
        detail: "the read-back could not be performed".to_string(),
    }
}

/// Writes the audit record of one event.
async fn write_audit(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: Uuid,
    event: &str,
    report: &VerificationReport,
) -> String {
    let record = AuditRecord {
        import_id,
        event: event.to_string(),
        requested_by: scope.user_id,
        org_id: scope.org_id,
        branch_id: scope.branch_id,
        bot_id: scope.bot_id,
        bot_name: scope.bot_name.clone(),
        bundle_sha256: report.bundle_sha256.clone(),
        bundle_bytes: report.bundle_bytes,
        source: report.source.clone(),
        totals: report.totals,
        items: report.items.clone(),
        recorded_at: Utc::now(),
    };
    match audit::write_record(state, scope, &record).await {
        Ok(key) => key,
        Err(error) => {
            log::error!("import audit record could not be written: {error}");
            String::new()
        }
    }
}

/// Records the dry run in the audit trail, so an operator who never applied
/// still leaves a trace of what they looked at.
pub async fn record_dry_run(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: Uuid,
    plan: &DryRunPlan,
) {
    let record = AuditRecord {
        import_id,
        event: EVENT_DRY_RUN.to_string(),
        requested_by: scope.user_id,
        org_id: scope.org_id,
        branch_id: scope.branch_id,
        bot_id: scope.bot_id,
        bot_name: scope.bot_name.clone(),
        bundle_sha256: plan.bundle_sha256.clone(),
        bundle_bytes: plan.bundle_bytes,
        source: plan.source.clone(),
        totals: report::totals(&plan.items),
        items: plan.items.clone(),
        recorded_at: Utc::now(),
    };
    if let Err(error) = audit::write_record(state, scope, &record).await {
        log::error!("import audit record could not be written: {error}");
    }
}

fn api_error_internal<E: std::fmt::Display>(context: &str, error: E) -> ApiError {
    let sanitized = botsecurity_core::error_sanitizer::log_and_sanitize_json(&error, context, None);
    let body = serde_json::json!({ "code": "error-http-500", "error": sanitized });
    (
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(body),
    )
}

fn api_error_storage(
    context: &str,
    error: botsecurity_core::upload_policy::UploadError,
) -> ApiError {
    log::warn!("{context}: {}", error.code());
    api_error(
        &botcore::i18n::Locale::default(),
        axum::http::StatusCode::BAD_REQUEST,
        "error-http-400",
    )
}
