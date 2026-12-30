//! #3092 — migration import from an external assistant export bundle.
//!
//! GB7 marks "Migration import from other assistants" at parity, but had no
//! importer at all, so the comparison step could not be exercised. This module
//! adds a **guided** importer: a tenant uploads an *export bundle* produced by
//! another assistant, inspects a dry-run report, applies it, and downloads a
//! verification report. Every step is tenant-scoped and appends an audit
//! record; nothing already present is modified.
//!
//! ## The bundle
//!
//! A single `.zip` produced by the other assistant. The layout is fixed and
//! declared by its manifest, so the importer never guesses where an item lives:
//!
//! ```text
//! manifest.json                  format, version, source label, exported_at,
//!                               plus the declared skills and files
//! conversations.jsonl            one conversation object per line
//! memories.json                  { "items": [ … ] }
//! skills/<slug>/skill.json       one skill package
//! files/<path>                   raw bytes of an attached file
//! ```
//!
//! ## The flow
//!
//! ```text
//! upload → dry-run report (counts + per-item status, nothing written)
//!       → apply (idempotent, per-item failures isolated)
//!       → verification report (JSON, downloadable)
//!       → append-only audit record (one immutable object per event)
//! ```
//!
//! * `bundle` — the bundle document types; `bundle_keys` their deterministic
//!   identity and content fingerprint.
//! * `parse` — reads the archive through the shared hostile-upload gate;
//!   `parse_skills` the skill packages. A malformed item becomes a defect,
//!   never an aborted import.
//! * `scope` — resolves the caller, the bot it may address and the Drive
//!   location of that bot: the tenant boundary every write crosses.
//! * `identity` — where an imported item lands, derived from its identity and
//!   the tenant. `plan` and `store` share it, so they cannot disagree.
//! * `plan` — the dry run: mapping, counts, per-item status.
//! * `store` — the idempotent writes; `drive_write` the Drive objects.
//! * `apply` — runs the plan, isolating each item's failure.
//! * `report` — the verification report and the cross-tenant check;
//!   `spot_checks` the read-back comparison of each object type.
//! * `audit` — the append-only audit records.
//! * `path` — the single definition of a safe path and a bounded string.
//! * `refusal` — why a bundle cannot be imported at all, as a typed code.
//! * `contract` — the inventory of what an import accepts (documented shape).
//! * `handlers` — the HTTP surface.

mod apply;
// Source metadata fixtures for the migration contract tests. The live
// worker consumes bundles and does not use provider metadata directly.
#[cfg(test)]
mod adapters;
mod audit;
mod bundle;
mod bundle_keys;
mod bundle_upload;
mod bundle_worker;
mod bundle_worker_store;
mod contract;
#[cfg(feature = "docs")]
mod documents;
mod drive_write;
mod engine;
mod engine_store;
mod engine_routes;
mod events;
mod fixture;
mod handlers;
mod identity;
mod mailbox_adapters;
mod parse;
mod parse_skills;
mod path;
mod plan;
mod refusal;
mod report;
mod scope;
mod spot_checks;
mod store;
mod xrm;

pub use apply::{apply_bundle, record_dry_run, ApplyOutcome};
pub use audit::{audit_key, list_audit_records, read_audit_record, write_record, AuditRecord};
pub use bundle::{
    BundleDefect, ConversationSource, FileSource, ImportBundle, ImportItem, ItemKind, ItemStatus,
    MemorySource, MessageSource, ReasonCode, SkillSource, SkillToolSource, BUNDLE_FORMAT,
    BUNDLE_VERSION,
};
pub use contract::inventory;
#[cfg(feature = "docs")]
pub use documents::reindex_persisted_kb_documents;
pub use handlers::{router, ImportUploadRequest};
pub use engine::{
    Checkpoint, Conflict, IdentityMapping, Job, JobCounters, JobState, MigrationItem,
    MigrationItemStatus, MigrationReport, ProviderRateLimiter, SourceKind, Surface,
};
pub use identity::{file_index_path, file_name, file_path, memory_key, tool_name};
pub use mailbox_adapters::{
    DeltaPage, FolderDescriptor, GraphMailboxAdapter, MailboxDescriptor, MailboxKind, MailMessage,
};
#[cfg(feature = "mail")]
pub use mailbox_adapters::ImapMailboxAdapter;
pub use parse::{is_safe_path, parse_bundle, read_file_bytes, ParsedBundle};
pub use path::{clipped, is_safe_segment};
pub use plan::{plan_bundle, DryRunPlan, ItemReport, KindCounts, Totals};
pub use refusal::{BundleRefusal, CODE_UNREADABLE, CODE_UNSUPPORTED};
pub use report::{counts, isolation_check, totals, SpotCheck, VerificationReport};
pub use scope::TenantScope;

use axum::http::StatusCode;
use axum::Json;
use serde_json::Value;

/// Shared error shape of the importer endpoints: a localized body plus a stable
/// machine-readable `code`, matching the rest of the API (#2094).
pub type ApiError = (StatusCode, Json<Value>);

/// Localized refusal for a known, expected condition.
pub fn api_error(locale: &botcore::i18n::Locale, status: StatusCode, key: &str) -> ApiError {
    (status, Json(botcore::i18n::error_body(locale, key)))
}

/// Localized refusal that carries Fluent arguments (a field name, a limit…).
pub fn api_error_with_args(
    locale: &botcore::i18n::Locale,
    status: StatusCode,
    key: &str,
    args: &botcore::i18n::MessageArgs,
) -> ApiError {
    (
        status,
        Json(botcore::i18n::error_body_with_args(locale, key, args)),
    )
}

/// Internal failure: the cause is logged and sanitized, the caller receives a
/// generic localized message — no internal error string leaks to the client.
pub fn api_error_internal<E: std::fmt::Display>(context: &str, error: E) -> ApiError {
    let sanitized = botsecurity_core::error_sanitizer::log_and_sanitize_json(&error, context, None);
    let body = serde_json::json!({ "code": "error-http-500", "error": sanitized });
    (StatusCode::INTERNAL_SERVER_ERROR, Json(body))
}

/// Declarative entry for the API command catalog (see
/// [`automation_instructions`]), so the LLM can drive the importer without a
/// giant system prompt. Wired by the API setup module; kept here, next to the
/// endpoints it describes.
pub fn command_catalog() -> Vec<Value> {
    vec![
        serde_json::json!({
            "name": "migration_import_inventory",
            "method": "GET",
            "path": "/api/migration/inventory",
            "params": [],
            "returns": "the accepted bundle format/version, the four sections with their target and limit, the item statuses and the refusal codes",
            "description": "List what a migration import can carry before preparing an export.",
        }),
        serde_json::json!({
            "name": "migration_import_upload",
            "method": "POST",
            "path": "/api/migration/import",
            "params": ["bot_id", "bundle_base64", "filename", "resumable"],
            "returns": "import id, dry-run report, and a job id for an administrator-managed resumable import",
            "description": "Upload an external assistant export bundle and receive its dry-run import plan. Nothing is written.",
        }),
        serde_json::json!({
            "name": "migration_import_apply",
            "method": "POST",
            "path": "/api/migration/import/{import_id}/apply",
            "params": ["import_id"],
            "returns": "the verification report (counts, per-item status, spot checks)",
            "description": "Apply a dry-run import. Idempotent: re-applying creates no duplicates.",
        }),
        serde_json::json!({
            "name": "migration_import_report",
            "method": "GET",
            "path": "/api/migration/import/{import_id}/report",
            "params": ["import_id"],
            "returns": "the verification report as downloadable JSON",
            "description": "Download the verification report of an applied import.",
        }),
        serde_json::json!({
            "name": "migration_import_history",
            "method": "GET",
            "path": "/api/migration/imports",
            "params": [],
            "returns": "the append-only audit records of this tenant, newest first",
            "description": "List the import runs already recorded for this workspace.",
        }),
        serde_json::json!({
            "name": "migration_document_inventory",
            "method": "GET",
            "path": "/api/migration/documents/inventory",
            "params": ["bot_id", "prefix"],
            "returns": "destination counts, PII/secret/duplicate flags and per-file classification for a Drive prefix",
            "description": "Inventory legacy docx/xlsx/ods/md documents and route them to Docs/KB/Research/app/Vault/archive.",
        }),
        serde_json::json!({
            "name": "migration_document_dry_run",
            "method": "POST",
            "path": "/api/migration/documents/dry-run",
            "params": ["bot_id", "source_prefix", "files[{path,content_base64,text}]"],
            "returns": "import id and dry-run report with destination counts, redaction audit and structured FAQ entries",
            "description": "Classify legacy documents without writing to shared indexes.",
        }),
        serde_json::json!({
            "name": "migration_document_apply",
            "method": "POST",
            "path": "/api/migration/documents/{import_id}/apply",
            "params": ["import_id", "bot_id"],
            "returns": "verification report with applied/updated/skipped counts and citations",
            "description": "Apply a legacy document dry run idempotently; unchanged hashes are skipped, changes version.",
        }),
        serde_json::json!({
            "name": "migration_document_resume",
            "method": "POST",
            "path": "/api/migration/documents/{import_id}/resume",
            "params": ["import_id", "bot_id"],
            "returns": "verification report continuing remaining items",
            "description": "Resume an interrupted legacy document apply without duplicating applied items.",
        }),
        serde_json::json!({
            "name": "migration_document_report",
            "method": "GET",
            "path": "/api/migration/documents/{import_id}/report",
            "params": ["import_id", "bot_id"],
            "returns": "the verification report with redaction audit and citations",
            "description": "Download the verification report of a legacy document apply.",
        }),
    ]
}

/// Lines added to `ui_automation_instructions()` (web channel only), so
/// `__ui_plan__` can drive the importer through the desktop app.
pub fn automation_instructions() -> Vec<String> {
    vec![
        "Migration import (web): GET /api/migration/inventory lists the accepted bundle \
         shape first; then POST /api/migration/import with the base64 bundle, read the \
         dry-run report, then POST /api/migration/import/{id}/apply and \
         GET /api/migration/import/{id}/report for the verification JSON."
            .to_string(),
    ]
}
