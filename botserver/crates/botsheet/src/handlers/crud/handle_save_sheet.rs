//! Split from `crud.rs` — 251 lines.

use super::*;
use crate::handlers::save_report::{save_reply, saved_count};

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
                    let outcome = match save_sheet_to_drive(&state, &user_id, &sheet).await {
                        Ok(outcome) => outcome,
                        Err(e) => {
                            return Err((
                                StatusCode::INTERNAL_SERVER_ERROR,
                                Json(
                                    serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::crud", None) }),
                                ),
                            ));
                        }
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
            let outcome = match session.persist_now(&state).await {
                Ok(outcome) => outcome,
                Err(e) => {
                    return Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(
                            serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::crud", None)}),
                        ),
                    ));
                }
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
        let outcome = match save_sheet_to_drive(&state, &user_id, &sheet).await {
            Ok(outcome) => outcome,
            Err(e) => {
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(
                        serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::crud", None)}),
                    ),
                ));
            }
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
    let mut sheet = match load_sheet_by_id(&state, &user_id, &sheet_id).await {
        Ok(existing) => {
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
            existing
        }
        // #3731 — only a workbook that does not exist may be created from the
        // client snapshot. A failed read used to fall into this arm as well,
        // which let a transient storage error persist a blank workbook under
        // the same id and destroy the stored one.
        Err(error) if !crate::handlers::sheet_is_missing(&error) => {
            return Err(crate::handlers::sheet_storage_unavailable(&error));
        }
        Err(_) => crate::storage::create_new_spreadsheet(&user_id),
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
    let outcome = match save_sheet_to_drive(&state, &storage_owner, &sheet).await {
        Ok(outcome) => outcome,
        Err(e) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::crud", None)}),
                ),
            ));
        }
    };

    // #2043 — name the file the save-back actually writes: the opened file
    // when it can be patched, the sibling when it cannot. #3265 names the cells
    // kept verbatim; #3272 names a write that failed or is pending retry.
    let target = crate::storage::save_back_target(&sheet);
    let message = crate::storage::save_outcome_message(target.as_ref(), &outcome);
    save_reply(&sheet.id, message, &outcome, worksheet_count, crate::handlers::save_update::calculation_json(&sheet.worksheets))
}

pub async fn handle_delete_sheet(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<LoadQuery>,
) -> crate::handlers::save_report::SaveReply {
    let user_id = resolve_user_id(user.as_deref())?;
    let requested = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "id is required" })),
            )
        })?;

    // #3052 — the grid can delete while bound to the `current` placeholder.
    // Deleting a literal `current.json` (which never exists) answered success
    // and left the workbook untouched, so resolve the id first.
    let id = botsheet_core::state::resolve_sheet_id(&state, &user_id, requested).await;
    if id.is_empty() || id == "current" {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": botsheet_core::state::SHEET_NOT_FOUND,
                "code": "sheet_not_found",
            })),
        ));
    }

    // #3052 — close the live session BEFORE deleting: `close` used to persist a
    // dirty snapshot after the delete, which recreated the workbook in Drive.
    state.sessions.close(&id).await;
    // #3208 — the cell register of a deleted workbook must not outlive it.
    crate::collaboration::forget_merge_state(&id).await;

    if let Err(e) = delete_sheet_from_drive(&state, &user_id, &id).await {
        if e == botsheet_core::state::SHEET_NOT_FOUND {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({
                    "error": botsheet_core::state::SHEET_NOT_FOUND,
                    "code": "sheet_not_found",
                })),
            ));
        }
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::crud", None)}),
            ),
        ));
    }

    crate::handlers::report_schedules::delete_for_sheet(&id);
    crate::handlers::save_report::saved(&id, "Sheet deleted")
}

pub async fn handle_get_sheet_by_id(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    headers: HeaderMap,
    Path(sheet_id): Path<String>,
) -> Result<Json<Spreadsheet>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &sheet_id)
        .await
        // #3731 — keep a failed read distinct from an absent workbook.
        .map_err(crate::handlers::sheet_load_error)?;
    let mut sheet = session.sheet.read().await.clone();
    #[cfg(feature = "xlsx")]
    crate::storage::xlsx_first_window::strip_preview_details(&mut sheet);
    botsheet_core::engine::formats::apply_formats_to_sheet_locale(
        &mut sheet,
        Lang::from_headers(&headers).number_locale(),
    );
    Ok(Json(sheet))
}

/// Typed refusal for a caller whose grant does not allow editing (#3053).
fn acl_denied() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "This share does not allow editing",
            "code": "sheet_acl_denied",
            "reason": "insufficient-role",
        })),
    )
}

pub async fn handle_share_sheet(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ShareRequest>,
) -> crate::handlers::save_report::SaveReply {
    let user_id = resolve_user_id(user.as_deref())?;

    // #3052 — the share dialog can post the placeholder id "current" before the
    // grid knows the saved id; anchor every grant to a real workbook.
    let resolved_id = botsheet_core::state::resolve_sheet_id(&state, &user_id, &req.sheet_id).await;
    if resolved_id.is_empty() {
        return Err((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "Save the workbook before sharing it",
                "code": "sheet_not_saved",
            })),
        ));
    }

    let session = match state
        .sessions
        .get_or_load(&state, &user_id, &resolved_id)
        .await
    {
        Ok(session) => session,
        // The catalogue named a workbook that no longer loads (a stale
        // sidecar, or the `current` placeholder pointing at a file another
        // owner removed). That is recoverable: ask for a save/retry instead
        // of the generic 404 "content not found" that hid the cause (#4130).
        Err(error) if crate::handlers::sheet_is_missing(&error) => {
            return Err((
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "The workbook could not be found for sharing. Save it again and retry.",
                    "code": "sheet_not_saved",
                })),
            ));
        }
        Err(error) => return Err(crate::handlers::sheet_load_error(error)),
    };

    let mut sheet = session.sheet.write().await;
    if sheet.owner_id != user_id {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Only the sheet owner can share it" })),
        ));
    }

    // #3197 — the external-share rule is enforced here. Whether a grant is
    // external is derived by the server from the request shape (an e-mail-only
    // grantee is external until it resolves to an account), never from a flag
    // the client can simply flip.
    let real_id = sheet.id.clone();
    let internal_domains = botsheet_core::types::enterprise_policy(&real_id).internal_domains;
    let external = crate::handlers::policy::is_external_grant(
        req.user_id.as_deref(),
        &req.email,
        &internal_domains,
    );
    if let Some(error) = crate::handlers::policy::deny_share(&real_id, external) {
        return Err(error);
    }

    // Share by explicit user id when provided, otherwise key the grant by the
    // email so a future email-to-id resolution can migrate it (#789).
    let grant_key = req.user_id.clone().unwrap_or_else(|| req.email.clone());
    sheet.acl.insert(grant_key, req.permission.clone());

    // #3051 — the shared loader reads `resource_permissions`, not the workbook
    // ACL, so sharing here alone left the grantee with 404. Persist the same
    // grant the Docs/Slides dialog writes, through the sheet-core helper that
    // owns the diesel dependency.
    {
        let sheet_id = real_id.clone();
        let grantee_id = req.user_id.clone().unwrap_or_else(|| req.email.clone());
        let role = req.permission.clone();
        let owner = user_id.clone();
        let _ = tokio::task::spawn_blocking(move || {
            botsheet_core::state::persist_share_grant(&sheet_id, &owner, &grantee_id, &role);
        })
        .await;
    }

    sheet.updated_at = Utc::now();
    state.sessions.record(&session, &state, &user_id, "share", serde_json::json!({ "sheet_id": real_id, "email": req.email, "permission": req.permission }));

    crate::handlers::save_report::saved(
        &real_id,
        &format!("Shared with {} as {}", req.email, req.permission),
    )
}
