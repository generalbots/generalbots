//! Server-enforced enterprise policy routes and guard helpers (#3197).
//!
//! Every rule the browser used to preview is decided here, in the handler that
//! mutates state, and a refusal is a `403`/`422` with a stable `code` the
//! client can branch on:
//!
//! | Rule | Entry point | Code |
//! |------|-------------|------|
//! | protected range / sheet | cell, bulk, paste, format | `policy_range_protected` |
//! | worksheet protection (bulk path) | cells set, paste | `worksheet_protected` |
//! | classification export policy | export, print | `policy_export_denied`, `policy_export_approval_required` |
//! | watermark | export | `policy_watermark_text_required` |
//! | external share | share | `policy_external_share_denied` |
//! | audit on export | export, print | `policy_audit_full` |
//! | retention window | policy write, audit append | `policy_retention_out_of_range`, `policy_audit_entry_expired` |
//! | who may change the policy | policy write | `policy_admin_required` |

use crate::auth::{resolve_user_id, resolve_user_name, SheetError, SheetUser};
use crate::state::SheetState;
use axum::{
    extract::{Extension, Query, State},
    http::StatusCode,
    Json,
};
use botsheet_core::sessions::SheetSession;
use botsheet_core::types::{
    enterprise_policy, set_enterprise_policy, update_enterprise_policy, EnterprisePolicy,
    PolicyAction, PolicyAuditRequest, PolicyError, PolicyQuery, PolicyStatus, PolicyUpdateRequest,
    PolicyView,
};
use chrono::Utc;
use std::sync::Arc;

/// Maps a pure policy refusal onto the HTTP error the handlers return.
pub fn refusal(error: PolicyError) -> SheetError {
    let status = match error.status {
        PolicyStatus::Forbidden => StatusCode::FORBIDDEN,
        PolicyStatus::Unprocessable => StatusCode::UNPROCESSABLE_ENTITY,
    };
    (
        status,
        Json(serde_json::json!({ "error": error.message, "code": error.code })),
    )
}

fn not_found(message: &str) -> SheetError {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": message, "code": "sheet_not_found" })),
    )
}

fn internal(error: &str) -> SheetError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({
            "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(error, "botsheet::handlers::policy", None),
            "code": "sheet_policy_not_persisted",
        })),
    )
}

/// Resolves the request's sheet id (the grid posts `current` before the first
/// save) and loads the session, enforcing read access.
pub(super) async fn load_session(
    state: &Arc<SheetState>,
    user_id: &str,
    requested: &str,
) -> Result<std::sync::Arc<SheetSession>, SheetError> {
    let sheet_id = botsheet_core::state::resolve_sheet_id(state, user_id, requested).await;
    if sheet_id.is_empty() {
        return Err(not_found(
            "Save the workbook before setting its enterprise policy",
        ));
    }
    state
        .sessions
        .get_or_load(state, user_id, &sheet_id)
        .await
        .map_err(|error| {
            log::warn!("policy route could not load sheet {sheet_id}: {error}");
            not_found("Sheet not found")
        })
}

/// Re-writes the workbook document with the current policy from the registry.
///
/// The caller must not hold the sheet lock: this takes a fresh read guard, so a
/// concurrent save is serialised instead of racing the policy write.
pub async fn persist_policy(
    state: &Arc<SheetState>,
    user_id: &str,
    session: &SheetSession,
) -> Result<(), SheetError> {
    let sheet = session.sheet.read().await;
    botsheet_core::state::persist_sheet_to_drive(state, user_id, &sheet)
        .await
        .map_err(|error| internal(&error))
}

/// `GET /api/sheet/policy` — the read-only review surface.
pub async fn handle_get_policy(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Query(query): Query<PolicyQuery>,
) -> Result<Json<PolicyView>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let requested = query.sheet_id.unwrap_or_default();
    let session = load_session(&state, &user_id, &requested).await?;
    let sheet = session.sheet.read().await;
    let policy = enterprise_policy(&sheet.id).effective(Utc::now());
    let view = PolicyView::new(&sheet.id, policy, sheet.owner_id == user_id);
    Ok(Json(view))
}

/// `POST /api/sheet/policy` — the workbook owner is the policy administrator.
pub async fn handle_update_policy(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PolicyUpdateRequest>,
) -> Result<Json<PolicyView>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = resolve_user_name(user.as_deref())?;
    let session = load_session(&state, &user_id, &req.sheet_id).await?;

    let incoming: EnterprisePolicy =
        serde_json::from_value(req.policy.clone()).map_err(|error| {
            log::warn!("policy update rejected an unreadable payload: {error}");
            refusal(PolicyError {
                code: botsheet_core::types::policy_codes::INVALID,
                message: "The policy payload is not a valid enterprise policy",
                status: PolicyStatus::Unprocessable,
            })
        })?;
    // Validate what the client sent, before clamping: a retention window of 0
    // is a refused request (`policy_retention_out_of_range`), not a silent 1.
    incoming.validate().map_err(refusal)?;
    let incoming = incoming.normalized();

    let sheet = session.sheet.read().await;
    if let Err(error) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        log::warn!("policy update refused for {user_id}: {error}");
        return Err(refusal(PolicyError {
            code: botsheet_core::types::policy_codes::ADMIN_REQUIRED,
            message: "Only the workbook owner can change its enterprise policy",
            status: PolicyStatus::Forbidden,
        }));
    }
    if sheet.owner_id != user_id {
        return Err(refusal(PolicyError {
            code: botsheet_core::types::policy_codes::ADMIN_REQUIRED,
            message: "Only the workbook owner can change its enterprise policy",
            status: PolicyStatus::Forbidden,
        }));
    }
    let sheet_id = sheet.id.clone();
    drop(sheet);

    let current = enterprise_policy(&sheet_id);
    let mut next = incoming;
    // The audit trail and the provenance are server-owned: an incoming payload
    // can never rewrite history, only request a rule change.
    next.audit.entries = current.audit.entries.clone();
    next.history = current.history.clone();
    // #3198 — the snapshot is signed by the server; a policy write keeps it,
    // which is exactly what makes the next verification answer "modified".
    next.snapshot = current.snapshot.clone();
    // #3198 — trimming is the server's job: an entry outside the (possibly
    // shortened) retention window is dropped from the document, not merely
    // hidden by the review surface.
    let now = Utc::now();
    let cutoff = now - chrono::Duration::days(i64::from(next.audit.retention_days));
    next.audit.entries.retain(|entry| entry.at >= cutoff);
    let summary = current.change_summary(&next);
    let note = req
        .note
        .map(|note| note.trim().to_string())
        .filter(|note| !note.is_empty());
    let summary = match note {
        Some(note) => format!("{summary} ({note})"),
        None => summary,
    };
    next.record_change(&user_name, &summary, now);
    set_enterprise_policy(&sheet_id, next.clone());
    persist_policy(&state, &user_id, &session).await?;

    let view = PolicyView::new(&sheet_id, next.effective(now), true);
    Ok(Json(view))
}

/// `POST /api/sheet/policy/audit` — appends an entry inside the retention
/// window. Identity and wall-clock are server-derived.
pub async fn handle_append_audit(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PolicyAuditRequest>,
) -> Result<Json<PolicyView>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = resolve_user_name(user.as_deref())?;
    let session = load_session(&state, &user_id, &req.sheet_id).await?;
    let sheet = session.sheet.read().await;
    if let Err(error) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        log::warn!("audit append refused for {user_id}: {error}");
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": error, "code": "sheet_read_only" })),
        ));
    }
    let sheet_id = sheet.id.clone();
    let can_edit = sheet.owner_id == user_id;
    drop(sheet);

    let at = req.at.unwrap_or_else(Utc::now);
    let now = Utc::now();
    let appended = update_enterprise_policy(&sheet_id, |policy| {
        policy.append_audit(&req.kind, &user_name, &req.detail, at, now)
    });
    appended.map_err(refusal)?;
    persist_policy(&state, &user_id, &session).await?;

    let policy = enterprise_policy(&sheet_id).effective(Utc::now());
    Ok(Json(PolicyView::new(&sheet_id, policy, can_edit)))
}

/// Refuses a bulk write that touches a protected worksheet cell or a
/// policy-protected rectangle. Both checks run before the caller mutates
/// anything, so a refused block leaves no half-written range behind.
///
/// `rows`/`cols` are the block extent, not the last index: a paste over a whole
/// column must be priced in O(1) by the policy and in O(cells) only by the
/// worksheet's explicit `locked_cells` list.
pub fn guard_block(
    sheet: &botsheet_core::types::Spreadsheet,
    user_id: &str,
    worksheet_index: usize,
    start_row: u32,
    start_col: u32,
    rows: u32,
    cols: u32,
    formatting: bool,
) -> Result<(), SheetError> {
    if rows == 0 || cols == 0 {
        return Ok(());
    }
    let Some(worksheet) = sheet.worksheets.get(worksheet_index) else {
        return Ok(());
    };
    if let Some(protection) = worksheet.protection.as_ref() {
        for row_offset in 0..rows {
            for col_offset in 0..cols {
                if crate::handlers::cell_ops::cell_edit_blocked(
                    Some(protection),
                    start_row.saturating_add(row_offset),
                    start_col.saturating_add(col_offset),
                ) {
                    return Err((
                        StatusCode::FORBIDDEN,
                        Json(serde_json::json!({
                            "error": "Worksheet is protected; unprotect it before editing cells",
                            "code": botsheet_core::types::policy_codes::WORKSHEET_PROTECTED,
                        })),
                    ));
                }
            }
        }
    }
    let last_row = start_row.saturating_add(rows.saturating_sub(1));
    let last_col = start_col.saturating_add(cols.saturating_sub(1));
    // #3303 — the range-access rules name a share role, and the server derives
    // that role from the workbook's grant table. The block is priced as a
    // rectangle, so a paste over a whole column stays O(1) per rule.
    if let Some(error) = deny_role_block(sheet, user_id, start_row, start_col, last_row, last_col) {
        return Err(error);
    }
    match deny_block(
        &sheet.id, start_row, start_col, last_row, last_col, formatting,
    ) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Refuses a cell write that the workbook policy protects. `formatting` marks a
/// presentation-only change, which the `format` allowance may permit.
pub fn deny_write(sheet_id: &str, row: u32, col: u32, formatting: bool) -> Option<SheetError> {
    let policy = enterprise_policy(sheet_id);
    policy
        .evaluate(
            PolicyAction::WriteCell {
                row,
                col,
                formatting,
            },
            Utc::now(),
        )
        .err()
        .map(refusal)
}

/// Refuses a block write when the request rectangle intersects the protected
/// rectangle. Both are A1 rectangles, so the check is O(1) instead of one call
/// per cell — a whole-column paste must not scan a million rows.
pub fn deny_block(
    sheet_id: &str,
    start_row: u32,
    start_col: u32,
    end_row: u32,
    end_col: u32,
    formatting: bool,
) -> Option<SheetError> {
    let policy = enterprise_policy(sheet_id);
    if !policy.protection.locked {
        return None;
    }
    if formatting && policy.allowance("format") {
        return None;
    }
    let intersects = match policy.protection.scope {
        botsheet_core::types::ProtectionScope::Workbook
        | botsheet_core::types::ProtectionScope::Sheet => true,
        botsheet_core::types::ProtectionScope::Range => {
            match botsheet_core::types::parse_policy_range(&policy.protection.target) {
                Some(((row_a, col_a), (row_b, col_b))) => {
                    start_row <= row_b && end_row >= row_a && start_col <= col_b && end_col >= col_a
                }
                None => false,
            }
        }
    };
    if intersects {
        Some(refusal(PolicyError {
            code: botsheet_core::types::policy_codes::RANGE_PROTECTED,
            message: "The range is protected by the workbook policy",
            status: PolicyStatus::Forbidden,
        }))
    } else {
        None
    }
}

/// Refuses a write the range-access rules deny for the caller's share role
/// (#3303). The role is derived from the workbook grant table
/// ([`botsheet_core::state::shared_role`]); the request never supplies it, so a
/// client cannot claim to be the owner.
///
/// Only the workbook owner administers the policy, and only the owner is exempt:
/// an `editor` the policy hides from a range still cannot write that range.
pub fn deny_role_write(
    sheet: &botsheet_core::types::Spreadsheet,
    user_id: &str,
    row: u32,
    col: u32,
) -> Option<SheetError> {
    deny_role_block(sheet, user_id, row, col, row, col)
}

/// Rectangle form of [`deny_role_write`], used by the bulk and paste paths so
/// an intersecting range is refused before the first cell is written.
pub fn deny_role_block(
    sheet: &botsheet_core::types::Spreadsheet,
    user_id: &str,
    start_row: u32,
    start_col: u32,
    end_row: u32,
    end_col: u32,
) -> Option<SheetError> {
    let role = botsheet_core::state::shared_role(user_id, sheet);
    enterprise_policy(&sheet.id)
        .range_access_denial(role, start_row, start_col, end_row, end_col)
        .map(refusal)
}

/// Refuses an export the classification/watermark rule forbids.
pub fn deny_export(sheet_id: &str, format: &str) -> Option<SheetError> {
    let policy = enterprise_policy(sheet_id);
    policy
        .evaluate(PolicyAction::Export { format }, Utc::now())
        .err()
        .map(refusal)
}

pub use super::policy_watermark::{audits_exports, export_watermark, record_export, stamp_text_export};

#[path = "policy_artifact.rs"]
mod policy_artifact;
pub use policy_artifact::{artifact_metadata, insert_headers as insert_artifact_headers};

/// Refuses a share grant the external-share rule forbids. `external` is derived
/// by the server from the request shape: an e-mail-only grantee is external
/// until the platform resolves it to an account id.
pub fn deny_share(sheet_id: &str, external: bool) -> Option<SheetError> {
    let policy = enterprise_policy(sheet_id);
    policy
        .evaluate(PolicyAction::Share { external }, Utc::now())
        .err()
        .map(refusal)
}

/// True when the grantee is addressed by e-mail only (no resolved user id):
/// the share dialog supports this for people without an account yet.
#[must_use]
pub fn is_external_grant(user_id: Option<&str>, email: &str, internal_domains: &[String]) -> bool {
    if let Some(id) = user_id {
        if !id.trim().is_empty() {
            return false;
        }
    }
    let domain = email
        .rsplit('@')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if domain.is_empty() {
        return true;
    }
    !internal_domains
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(&domain))
}

#[cfg(test)]
#[path = "policy_test_support.rs"]
pub(crate) mod policy_test_support;

#[cfg(test)]
#[path = "policy_tests.rs"]
mod policy_tests;

#[cfg(test)]
#[path = "policy_export_tests.rs"]
mod policy_export_tests;

#[cfg(test)]
#[path = "policy_audit_tests.rs"]
mod policy_audit_tests;

#[cfg(test)]
#[path = "share_resolution_tests.rs"]
mod share_resolution_tests;
