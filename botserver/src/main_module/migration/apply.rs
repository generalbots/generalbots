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
use super::bundle::{ItemStatus, ReasonCode};
use super::drive_write;
use super::parse;
use super::plan::{self, DryRunPlan, ItemReport};
use super::report::{self, TenantSummary, VerificationReport};
use super::scope::TenantScope;
use super::spot_checks;
use super::ApiError;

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
    reason_code: Option<ReasonCode>,
}

/// One item's failure: the stable code the report carries, the sentence the
/// operator reads, and the detail that stays in the server log. A driver or a
/// store error is never copied into the report.
#[derive(Debug, Clone)]
struct Why {
    code: ReasonCode,
    reason: &'static str,
    detail: String,
}

impl Why {
    fn store(detail: String) -> Self {
        Self {
            code: ReasonCode::StoreFailed,
            reason: "the target database refused this item",
            detail,
        }
    }

    fn drive(detail: String) -> Self {
        Self {
            code: ReasonCode::DriveFailed,
            reason: "the target Drive refused this item",
            detail,
        }
    }

    fn missing(detail: String) -> Self {
        Self {
            code: ReasonCode::MissingPart,
            reason: "the item's bytes are missing from the stored bundle",
            detail,
        }
    }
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

    let spot_checks = spot_checks::spot_checks_for(state, scope, &parsed).await;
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
        &report.to_json().unwrap_or_else(|_| String::new()),
    )
    .await
    .unwrap_or_else(|_| String::new());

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
                reason_code: None,
            },
            ItemStatus::Duplicate => ItemUpdate {
                status: ItemStatus::Skipped,
                target: item.target.clone(),
                reason: Some("already present in this workspace".to_string()),
                reason_code: Some(ReasonCode::AlreadyPresent),
            },
            ItemStatus::Rejected => ItemUpdate {
                status: ItemStatus::Rejected,
                target: None,
                reason: item.reason.clone(),
                reason_code: item.reason_code.or(Some(ReasonCode::InvalidItem)),
            },
            ItemStatus::Imported | ItemStatus::Skipped | ItemStatus::Failed => ItemUpdate {
                status: ItemStatus::Skipped,
                target: item.target.clone(),
                reason: Some("nothing to do".to_string()),
                reason_code: Some(ReasonCode::AlreadyPresent),
            },
        };
        updates.insert(item.source_key.clone(), update);
    }
    updates
}

pub(super) enum BundleWork<'a> {
    Conversation(&'a super::bundle::ConversationSource),
    Memory(&'a super::bundle::MemorySource),
    Skill(&'a super::bundle::SkillSource),
    File(&'a super::bundle::FileSource),
}

impl BundleWork<'_> {
    pub(super) fn key(&self) -> String {
        match self {
            Self::Conversation(value) => value.source_key(),
            Self::Memory(value) => value.source_key(),
            Self::Skill(value) => value.source_key(),
            Self::File(value) => value.source_key(),
        }
    }
}

pub(super) fn bundle_work(parsed: &parse::ParsedBundle) -> impl Iterator<Item = BundleWork<'_>> {
    parsed.bundle.conversations.iter().map(BundleWork::Conversation)
        .chain(parsed.bundle.memories.iter().map(BundleWork::Memory))
        .chain(parsed.bundle.skills.iter().map(BundleWork::Skill))
        .chain(parsed.bundle.files.iter().map(BundleWork::File))
}

async fn write_work(
    state: &Arc<AppState>,
    scope: &TenantScope,
    parsed: &parse::ParsedBundle,
    bytes: &[u8],
    key: &str,
    work: &BundleWork<'_>,
) -> Result<String, Why> {
    match work {
        BundleWork::Conversation(value) => {
            super::store::write_conversation(state, scope, key, &parsed.bundle.source, value)
                .map(|session| session.to_string())
                .map_err(Why::store)
        }
        BundleWork::Memory(value) => super::store::write_memory(state, scope, value).map_err(Why::store),
        BundleWork::Skill(value) => {
            for tool in &value.tools {
                drive_write::put_skill_tool(state, scope, value, tool).await.map_err(Why::drive)?;
            }
            super::store::write_skill(state, scope, value)
                .map(|names| names.join(","))
                .map_err(Why::store)
        }
        BundleWork::File(value) => {
            let file_bytes = parse::read_file_bytes(bytes, &value.path)
                .map_err(|error| Why::missing(error.code().to_string()))?;
            drive_write::put_file(state, scope, value, file_bytes).await.map_err(Why::drive)?;
            super::store::write_file_index(state, scope, value).map_err(Why::store)
        }
    }
}

pub(super) async fn write_work_checkpointed(
    state: &Arc<AppState>,
    scope: &TenantScope,
    parsed: &parse::ParsedBundle,
    bytes: &[u8],
    key: &str,
    work: &BundleWork<'_>,
) -> Result<String, ReasonCode> {
    write_work(state, scope, parsed, bytes, key, work).await.map_err(|why| why.code)
}

async fn apply_items(
    state: &Arc<AppState>,
    scope: &TenantScope,
    parsed: &parse::ParsedBundle,
    bytes: &[u8],
    updates: &mut HashMap<String, ItemUpdate>,
) {
    for work in bundle_work(parsed) {
        let key = work.key();
        if updates.get(&key).map(|update| update.status) == Some(ItemStatus::New) {
            let outcome = write_work(state, scope, parsed, bytes, &key, &work).await;
            record(updates, key, outcome, |written| written);
        }
    }
}

/// Records one item's outcome. A failure never propagates: it becomes the
/// item's status and its typed reason.
fn record<T, F>(
    updates: &mut HashMap<String, ItemUpdate>,
    key: String,
    outcome: Result<T, Why>,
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
                update.reason_code = None;
            }
            None => log::warn!("import item {key} disappeared from the plan"),
        },
        Err(why) => record_failure(updates, key, why),
    }
}

fn record_failure(updates: &mut HashMap<String, ItemUpdate>, key: String, why: Why) {
    log::warn!(
        "import item {key} failed ({}): {}",
        why.code.as_str(),
        why.detail
    );
    if let Some(update) = updates.get_mut(&key) {
        update.status = ItemStatus::Failed;
        update.reason = Some(why.reason.to_string());
        update.reason_code = Some(why.code);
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
                reason_code: update
                    .and_then(|update| update.reason_code)
                    .or(item.reason_code),
                target: update
                    .and_then(|update| update.target.clone())
                    .or_else(|| item.target.clone()),
            }
        })
        .collect()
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

fn api_error_storage(context: &str, error: super::refusal::BundleRefusal) -> ApiError {
    log::warn!("{context}: {}", error.code());
    error.api_error()
}

#[cfg(test)]
#[path = "apply_tests.rs"]
mod tests;
