//! Split from `crud.rs` — 251 lines.

use super::*;
use super::handle_sheet_access::acl_denied;
use crate::handlers::save_report::{save_reply, saved_count};
use botsheet_core::state::{
    load_sheet_by_id_versioned, save_sheet_to_drive_guarded, SheetWriteError,
    SheetWritePrecondition,
};

fn sheet_save_error(error: SheetWriteError) -> (StatusCode, Json<serde_json::Value>) {
    match error {
        SheetWriteError::Conflict { .. } => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "This workbook changed after it was loaded. Reload it and retry.",
                "code": "sheet_revision_conflict",
                "retryable": true,
            })),
        ),
        other => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &other.to_string(),
                    "botsheet::handlers::crud",
                    None,
                ),
            })),
        ),
    }
}

pub async fn handle_save_sheet(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<SaveRequest>,
) -> crate::handlers::save_report::SaveReply {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = user
        .as_deref()
        .map(|value| value.name.clone())
        .unwrap_or_else(Default::default);
    // #2530 — every JSON save is gated as `OfficeJsonSave`: a full snapshot
    // carries the whole worksheet set, a rename/flush almost nothing. The
    // typed refusal (413/507/429) is returned verbatim, so no save is silently
    // lost and the process stays up. The permit covers the persist below.
    let payload_bytes = save_payload_bytes(&req);
    let permit = admit(WorkClass::OfficeJsonSave, payload_bytes, Some(&user_id)).await?;
    log::debug!(
        "sheet save admitted: class={} bytes={}",
        permit.class().as_str(),
        payload_bytes
    );
    let action = req.action.as_deref().unwrap_or("save");

    // #3701 — a first-viewport preview is not the whole workbook. Refuse any
    // save against it instead of persisting a truncated snapshot; the retained
    // source stays untouched until the full import completes.
    #[cfg(feature = "xlsx")]
    if let Some(requested_id) = req.id.as_deref() {
        if let Ok(session) = state
            .sessions
            .get_or_load(&state, &user_id, requested_id)
            .await
        {
            let is_preview = {
                let sheet = session.sheet.read().await;
                crate::storage::xlsx_first_window::is_preview_sheet(&sheet)
            };
            if is_preview {
                return Err((
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "error": "This sheet is still a first-viewport preview; wait for the full workbook before saving.",
                        "code": "sheet_preview_incomplete",
                    })),
                ));
            }
        }
    }

    if action == "rename" {
        let sheet_id = req.id.as_deref().ok_or_else(|| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({ "error": "rename requires a sheet id" })),
            )
        })?;
        let name = req.name.as_deref().ok_or_else(|| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({ "error": "rename requires a name" })),
            )
        })?;
        let session = state
            .sessions
            .get_or_load(&state, &user_id, sheet_id)
            .await
            .map_err(|e| {
                (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "error": e })),
                )
            })?;
        {
            let mut sheet = session.sheet.write().await;
            if !crate::auth::acl_allows_edit(&sheet.owner_id, &sheet.acl, &user_id, &user_name) {
                return Err(acl_denied());
            }
            sheet.name = name.to_string();
            sheet.updated_at = Utc::now();
            state.sessions.record(
                &session,
                &state,
                &user_id,
                "rename",
                serde_json::json!({ "sheet_id": sheet_id, "name": name }),
            );
            return saved_count(sheet_id, "Sheet renamed", sheet.worksheets.len());
        }
    }

    if req.worksheets.is_empty() {
        // No full snapshot: flush the live session (authoritative), or create
        // a blank document — the client never sends a viewport-only dump.
        if let Some(sheet_id) = req.id.as_deref() {
            // #3052 — the app creates a draft locally and its first Save carries
            // that id with no snapshot; get_or_load answered 404 because the
            // workbook was never written, so "+ New" could never be saved.
            // Persist the draft under the id the client already holds.
            let session = match state.sessions.get_or_load(&state, &user_id, sheet_id).await {
                Ok(session) => session,
                // #3731 — only an absent workbook may be materialised from
                // this draft. A read that failed must not write a blank
                // document over the one already in storage.
                Err(error) if !crate::handlers::sheet_is_missing(&error) => {
                    return Err(crate::handlers::sheet_storage_unavailable(&error));
                }
                Err(_) => {
                    let mut sheet = create_new_spreadsheet(&user_id);
                    sheet.id = sheet_id.to_string();
                    if let Some(name) = req.name.as_deref() {
                        sheet.name = name.to_string();
                    }
                    sheet.updated_at = Utc::now();
                    let worksheet_count = sheet.worksheets.len();
                    let outcome = match save_sheet_to_drive_guarded(
                        &state,
                        &user_id,
                        &sheet,
                        SheetWritePrecondition::CreateOnly,
                    )
                    .await
                    {
                        Ok((outcome, _)) => outcome,
                        Err(e) => return Err(sheet_save_error(e)),
                    };
                    let message = crate::storage::save_outcome_message(None, &outcome);
                    let calculation = crate::handlers::save_update::calculation_json(&sheet.worksheets);
                    return save_reply(sheet_id, message, &outcome, worksheet_count, calculation);
                }
            };
            let (worksheet_count, calculation) = {
                let mut sheet = session.sheet.write().await;
                if !crate::auth::acl_allows_edit(&sheet.owner_id, &sheet.acl, &user_id, &user_name)
                {
                    return Err(acl_denied());
                }
                if let Some(name) = req.name.as_deref() {
                    sheet.name = name.to_string();
                }
                sheet.updated_at = Utc::now();
                (sheet.worksheets.len(), crate::handlers::save_update::calculation_json(&sheet.worksheets))
            };
            let outcome = match session.persist_now_typed(&state).await {
                Ok(outcome) => outcome,
                Err(e) => return Err(sheet_save_error(e)),
            };
            // #3265 — the plain (session flush) save names the passthrough
            // counters exactly like the full-snapshot save does. Without a Drive
            // target the hook has no report, so it is computed from the retained
            // package.
            let message = crate::storage::save_outcome_message(None, &outcome);
            return save_reply(sheet_id, message, &outcome, worksheet_count, calculation);
        }

        let mut sheet = create_new_spreadsheet(&user_id);
        sheet.name = req
            .name
            .unwrap_or_else(|| "Untitled Spreadsheet".to_string());
        sheet.updated_at = Utc::now();
        let worksheet_count = sheet.worksheets.len();
        let sheet_id = sheet.id.clone();
        let outcome = match save_sheet_to_drive_guarded(
            &state,
            &user_id,
            &sheet,
            SheetWritePrecondition::CreateOnly,
        )
        .await
        {
            Ok((outcome, _)) => outcome,
            Err(e) => return Err(sheet_save_error(e)),
        };
        let message = crate::storage::save_outcome_message(None, &outcome);
        return save_reply(&sheet_id, message, &outcome, worksheet_count, crate::handlers::save_update::calculation_json(&sheet.worksheets));
    }

    let sheet_id = req.id.unwrap_or_else(|| Uuid::new_v4().to_string());

    // #2043 — a full-snapshot save must not erase the import identity: the
    // source bucket/path/bytes are what lets the save-back patch the opened
    // workbook instead of regenerating one.
    // #4130 — a collaborator with an edit grant must save the owner's workbook,
    // not fork a private copy. `load_sheet_by_id` is the same read the open
    // endpoint uses: it resolves both the caller's namespace and a shared
    // grant. The write below is anchored to the owner that read named.
    let (mut sheet, loaded_version) =
        match load_sheet_by_id_versioned(&state, &user_id, &sheet_id).await {
            Ok((existing, version)) => {
                // A view-only or comment-only grant must not become a write just
                // because the save body is a full snapshot (#3053).
                if !crate::auth::acl_allows_edit(
                    &existing.owner_id,
                    &existing.acl,
                    &user_id,
                    &user_name,
                ) {
                    return Err(acl_denied());
                }
                (existing, Some(version))
            }
            // #3731 — only a workbook that does not exist may be created from the
            // client snapshot. A failed read used to fall into this arm as well,
            // which let a transient storage error persist a blank workbook under
            // the same id and destroy the stored one.
            Err(error) if !crate::handlers::sheet_is_missing(&error) => {
                return Err(crate::handlers::sheet_storage_unavailable(&error));
            }
            Err(_) => (crate::storage::create_new_spreadsheet(&user_id), None),
        };
    let precondition = match loaded_version {
        None => SheetWritePrecondition::CreateOnly,
        Some(loaded) => {
            // A live editor opened this workbook at a known revision; its full
            // snapshot must be refused when another save has advanced storage
            // since that base, not silently rebased onto the newer document.
            let base = match state
                .sessions
                .persisted_version_for(&user_id, &sheet_id)
                .await
            {
                Some(version) if version.is_known() => version,
                _ => loaded,
            };
            if base.is_known() {
                SheetWritePrecondition::Match(base)
            } else {
                SheetWritePrecondition::Any
            }
        }
    };
    sheet.id = sheet_id.clone();
    if let Some(name) = req.name {
        sheet.name = name;
    } else if sheet.name.trim().is_empty() {
        sheet.name = "Untitled Spreadsheet".to_string();
    }
    sheet.worksheets = req.worksheets;
    sheet.updated_at = Utc::now();
    let worksheet_count = sheet.worksheets.len();

    // The workbook lives in its owner's namespace. Saving under the caller
    // would create a second private copy and the owner would never see the
    // collaborator's edit.
    let storage_owner = if sheet.owner_id == user_id
        || sheet.owner_id.trim().is_empty()
        || sheet.owner_id == "default-user"
    {
        user_id.clone()
    } else if crate::state::can_write_sheet(&user_id, &sheet) {
        sheet.owner_id.clone()
    } else {
        return Err(acl_denied());
    };
    let outcome = match save_sheet_to_drive_guarded(
        &state,
        &storage_owner,
        &sheet,
        precondition,
    )
    .await
    {
        Ok((outcome, _)) => outcome,
        Err(e) => return Err(sheet_save_error(e)),
    };
    // The full snapshot is now authoritative on Drive; drop any cached live
    // snapshot so the next open/read reloads this revision instead of keeping
    // an older one that could later persist over it.
    state.sessions.forget(&sheet.id).await;

    // #2043 — name the file the save-back actually writes: the opened file
    // when it can be patched, the sibling when it cannot. #3265 names the cells
    // kept verbatim; #3272 names a write that failed or is pending retry.
    let target = crate::storage::save_back_target(&sheet);
    let message = crate::storage::save_outcome_message(target.as_ref(), &outcome);
    save_reply(&sheet.id, message, &outcome, worksheet_count, crate::handlers::save_update::calculation_json(&sheet.worksheets))
}
