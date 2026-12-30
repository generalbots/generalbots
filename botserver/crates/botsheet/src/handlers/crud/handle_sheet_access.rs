//! Sheet delete/read-by-id/share handlers split from `handle_save_sheet.rs`.

use super::*;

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
pub(super) fn acl_denied() -> (StatusCode, Json<serde_json::Value>) {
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
