use super::*;
use crate::types::{
    embed_policy_in_workbook_json, embed_scenarios_in_workbook_json,
    embed_settings_in_workbook_json, enterprise_policy, policy_from_workbook_bytes,
    scenarios_from_workbook_bytes, set_enterprise_policy, set_workbook_scenarios,
    set_workbook_settings, settings_from_workbook_bytes, workbook_scenarios,
    workbook_settings,
};

pub async fn save_sheet_to_drive(
    state: &SheetState,
    user_id: &str,
    sheet: &crate::types::Spreadsheet,
) -> Result<crate::types::SheetSaveOutcome, String> {
    let (outcome, version) =
        save_sheet_to_drive_guarded(state, user_id, sheet, SheetWritePrecondition::Any)
            .await
            .map_err(|error| error.to_string())?;
    state
        .sessions
        .note_persisted_version(&sheet.id, version)
        .await;
    Ok(outcome)
}

/// Writes a workbook under an explicit revision precondition and runs the
/// on-save hook only after the guarded JSON write succeeded.
pub async fn save_sheet_to_drive_guarded(
    state: &SheetState,
    user_id: &str,
    sheet: &crate::types::Spreadsheet,
    precondition: SheetWritePrecondition,
) -> Result<(crate::types::SheetSaveOutcome, SheetObjectVersion), SheetWriteError> {
    let version = persist_sheet_to_drive_guarded(state, user_id, sheet, precondition).await?;

    // Post-save hook (xlsx export back to original bucket/path) (#3272).
    //
    // The model is durable at this point, so the write-back can never turn the
    // save into a lost edit. It is awaited with a bounded timeout and its typed
    // outcome (`ok` / `pending_retry` / `failed`) travels in the result: the
    // caller must not report a clean save when the file was not written.
    let outcome = match state.on_save {
        Some(ref hook) => hook.write_back(sheet).await,
        None => crate::types::SheetSaveOutcome::default(),
    };
    Ok((outcome, version))
}

/// Persists a sheet's JSON + listing sidecar WITHOUT firing the on-save xlsx
/// export hook. Used by the load-from-drive path: merely opening a file must
/// not rewrite the source .xlsx (which would drop charts via the umya
/// round-trip), even though the load persists a working copy of the JSON.
pub async fn persist_sheet_to_drive(
    state: &SheetState,
    user_id: &str,
    sheet: &crate::types::Spreadsheet,
) -> Result<(), String> {
    let version =
        persist_sheet_to_drive_guarded(state, user_id, sheet, SheetWritePrecondition::Any)
            .await
            .map_err(|error| error.to_string())?;
    state
        .sessions
        .note_persisted_version(&sheet.id, version)
        .await;
    Ok(())
}

/// Version-guarded workbook JSON + metadata sidecar writer.
///
/// The preflight read refuses a stale snapshot before any PUT is attempted;
/// the conditional write then rejects a racing writer atomically on adapters
/// with storage-native preconditions (the production Drive adapter uses S3
/// `If-Match`/`If-None-Match`). Legacy adapters fall back to the preflight
/// compare followed by a plain PUT, which leaves only the race between that
/// read and PUT unprotected — documented residual for non-CAS backends.
pub async fn persist_sheet_to_drive_guarded(
    state: &SheetState,
    user_id: &str,
    sheet: &crate::types::Spreadsheet,
    precondition: SheetWritePrecondition,
) -> Result<SheetObjectVersion, SheetWriteError> {
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| SheetWriteError::Storage("Drive not available".to_string()))?;

    let path = format!("{}/{}.json", get_user_sheets_path(user_id), sheet.id);
    let content = serialize_workbook(sheet)?;

    let current_object = match drive.get_object_versioned("gbo", &path).await {
        Ok(stored) => Some(stored),
        Err(error) if drive_error_is_not_found(&error) => None,
        Err(error) => return Err(SheetWriteError::Storage(error)),
    };
    let current = current_object.as_ref().map(|stored| {
        if stored.version.is_known() {
            stored.version.clone()
        } else {
            SheetObjectVersion {
                digest: Some(sheet_content_digest(&stored.bytes)),
                ..Default::default()
            }
        }
    });
    let expected = match precondition {
        SheetWritePrecondition::Any => current.clone(),
        SheetWritePrecondition::CreateOnly => None,
        SheetWritePrecondition::Match(version) => {
            if !version.is_known() {
                return Err(SheetWriteError::MissingPrecondition);
            }
            Some(version)
        }
    };
    match (expected.as_ref(), current.as_ref()) {
        (None, Some(current)) => {
            return Err(SheetWriteError::Conflict {
                current: current.clone(),
            });
        }
        (None, None) => {}
        (Some(_), None) => {
            return Err(SheetWriteError::Conflict {
                current: SheetObjectVersion::default(),
            });
        }
        (Some(expected), Some(current)) => {
            if !expected.matches(current) {
                return Err(SheetWriteError::Conflict {
                    current: current.clone(),
                });
            }
        }
    }

    let body = content.into_bytes();
    let body_digest = sheet_content_digest(&body);
    let written = match drive
        .put_object_if_match(
            "gbo",
            &path,
            body.clone(),
            "application/json",
            expected.as_ref(),
        )
        .await
    {
        Ok(version) => version,
        Err(ConditionalSheetWriteError::Conflict { current }) => {
            return Err(SheetWriteError::Conflict { current });
        }
        Err(ConditionalSheetWriteError::MissingPrecondition) => {
            return Err(SheetWriteError::MissingPrecondition);
        }
        Err(ConditionalSheetWriteError::Failed(error)) => {
            return Err(SheetWriteError::Storage(error));
        }
        Err(ConditionalSheetWriteError::Unsupported) => {
            // Preflight above already matched. Keep legacy backends working;
            // this race window is the documented residual when the adapter
            // cannot expose a storage-enforced precondition.
            drive
                .put_object("gbo", &path, body, "application/json")
                .await
                .map_err(SheetWriteError::Storage)?;
            SheetObjectVersion {
                digest: Some(body_digest.clone()),
                ..Default::default()
            }
        }
    };
    let version = if written.is_known() {
        let mut version = written;
        if version.digest.is_none() {
            version.digest = Some(body_digest);
        }
        version
    } else {
        SheetObjectVersion {
            digest: Some(body_digest),
            ..Default::default()
        }
    };

    // Keep the lightweight listing sidecar in sync (#789, gap 24): listing a
    // library no longer deserialises every workbook, only this small record.
    let meta_path = format!("{}/{}.meta.json", get_user_sheets_path(user_id), sheet.id);
    let meta = SpreadsheetMetadata {
        id: sheet.id.clone(),
        name: sheet.name.clone(),
        owner_id: sheet.owner_id.clone(),
        created_at: sheet.created_at,
        updated_at: sheet.updated_at,
        worksheet_count: sheet.worksheets.len(),
        acl: sheet.acl.clone(),
    };
    let meta_json =
        serde_json::to_string(&meta).map_err(|e| SheetWriteError::Serialization(format!("Serialization error: {e}")))?;
    drive
        .put_object(
            "gbo",
            &meta_path,
            meta_json.into_bytes(),
            "application/json",
        )
        .await
        .map_err(SheetWriteError::Storage)?;

    Ok(version)
}

fn serialize_workbook(
    sheet: &crate::types::Spreadsheet,
) -> Result<String, SheetWriteError> {
    let content = serde_json::to_string_pretty(sheet)
        .map_err(|e| SheetWriteError::Serialization(format!("Serialization error: {e}")))?;
    let content = embed_settings_in_workbook_json(&content, &workbook_settings(&sheet.id))
        .map_err(SheetWriteError::Serialization)?;
    // #3197 — the enterprise policy is part of the same document (`policy`
    // key), so a policy change and a save can never disagree about what is
    // stored and no new table is needed.
    let content = embed_policy_in_workbook_json(&content, &enterprise_policy(&sheet.id))
        .map_err(SheetWriteError::Serialization)?;
    embed_scenarios_in_workbook_json(&content, &workbook_scenarios(&sheet.id))
        .map_err(SheetWriteError::Serialization)
}

pub async fn load_sheet_from_drive(
    state: &SheetState,
    user_id: &str,
    sheet_id: &Option<String>,
) -> Result<crate::types::Spreadsheet, String> {
    let sheet_id = sheet_id
        .as_ref()
        .ok_or_else(|| "Sheet ID is required".to_string())?;

    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| "Drive not available".to_string())?;

    let path = format!("{}/{}.json", get_user_sheets_path(user_id), sheet_id);

    // #3731 — a missing workbook is a distinct answer from a failed read. The
    // save paths may only create a fresh draft for an absent id; a storage
    // failure must reach them as a failure so they abort instead of writing a
    // blank workbook over the existing one.
    let bytes = drive.get_object("gbo", &path).await.map_err(|error| {
        if drive_error_is_not_found(&error) {
            SHEET_NOT_FOUND.to_string()
        } else {
            error
        }
    })?;

    let sheet: crate::types::Spreadsheet =
        serde_json::from_slice(&bytes).map_err(|e| format!("Failed to parse sheet: {e}"))?;
    set_workbook_settings(&sheet.id, settings_from_workbook_bytes(&bytes));
    set_enterprise_policy(&sheet.id, policy_from_workbook_bytes(&bytes));
    set_workbook_scenarios(&sheet.id, scenarios_from_workbook_bytes(&bytes));

    Ok(sheet)
}

/// Parses a workbook and applies the shared-load ACL/read gate without
/// recalculating or mutating persisted formula caches. The status endpoint
/// uses this to report honest cache coverage.
fn parse_persisted_sheet(
    bytes: &[u8],
    user_id: &str,
    shared: Option<&SharedSheetAccess>,
) -> Result<crate::types::Spreadsheet, String> {
    let mut sheet: crate::types::Spreadsheet =
        serde_json::from_slice(bytes).map_err(|e| format!("Failed to parse sheet: {e}"))?;
    set_workbook_settings(&sheet.id, settings_from_workbook_bytes(bytes));
    set_enterprise_policy(&sheet.id, policy_from_workbook_bytes(bytes));
    set_workbook_scenarios(&sheet.id, scenarios_from_workbook_bytes(bytes));

    if let Some(access) = shared {
        // The collab grant is the source of truth for a shared workbook. Its
        // owner namespace is the folder we just read; project the caller's
        // role onto the workbook so every existing read/write gate sees it.
        sheet.owner_id = access.owner_id.clone();
        for (key, role) in &access.acl {
            sheet.acl.insert(key.clone(), role.clone());
        }
    }

    if !can_read_sheet(user_id, &sheet) {
        return Err("Access denied: sheet is not shared with this user".to_string());
    }
    Ok(sheet)
}

/// Parses a workbook and applies the shared-load ACL before the existing
/// read gate. Keeping this in one place means the owner path and the collab
/// fallback cannot drift on recalculation or access checks.
fn decode_loaded_sheet(
    bytes: &[u8],
    sheet_id: &str,
    user_id: &str,
    shared: Option<&SharedSheetAccess>,
) -> Result<crate::types::Spreadsheet, String> {
    let mut sheet = parse_persisted_sheet(bytes, user_id, shared)?;

    // Workbooks saved before import-time recalculation (and packages generated
    // with formulas but no cached results) still hold empty formula cells.
    // Fill them on load so the grid, exports and the AI never see a blank
    // model (#2152 follow-up).
    let recalculated = crate::recalc::recalculate_if_needed(&mut sheet.worksheets);
    if recalculated > 0 {
        log::info!("sheet {sheet_id} recalculated {recalculated} formula cells on load");
    }
    // Charts persisted next to an uncached workbook hold empty series.
    let refreshed = crate::chart_data::refresh_chart_data(&mut sheet.worksheets);
    if refreshed > 0 {
        log::info!("sheet {sheet_id} refreshed {refreshed} chart series on load");
    }

    Ok(sheet)
}

async fn fetch_sheet_bytes_by_id(
    state: &SheetState,
    user_id: &str,
    sheet_id: &str,
) -> Result<(Vec<u8>, Option<SharedSheetAccess>, SheetObjectVersion), String> {
    // A missing id would otherwise become a degenerate S3 GET of `sheets/.json`
    // whose raw storage error leaked to the client — validate it first.
    if sheet_id.trim().is_empty() {
        return Err("Sheet ID is required".to_string());
    }
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| "Drive not available".to_string())?;

    let own_path = format!("{}/{}.json", get_user_sheets_path(user_id), sheet_id);
    match drive.get_object_versioned("gbo", &own_path).await {
        Ok(stored) => Ok((stored.bytes, None, stored.version)),
        Err(error) => {
            if !drive_error_is_not_found(&error) {
                log::error!("sheet load of {own_path} failed: {error}");
                return Err("Failed to load sheet".to_string());
            }
            // #3053 — a miss in the caller's folder is the only place a
            // shared workbook can be. Resolve the collab grant first: without
            // one, keep the historical 404 and never probe another tenant.
            // #3052 — the resolver opens a Diesel connection; run it off the
            // async worker so a saturated pool cannot stall the runtime.
            let access = match resolve_shared_sheet_access_for_state(state, sheet_id, user_id).await
            {
                Some(access) => access,
                None => return Err("Sheet not found".to_string()),
            };
            let shared_path = format!(
                "{}/{}.json",
                get_user_sheets_path(&access.owner_id),
                sheet_id
            );
            // #3731 — only a genuine absence may become a fresh draft on the
            // caller's next save. A timeout or 5xx while reading the shared
            // workbook must stay a failure; collapsing it into "Sheet not
            // found" let a save materialise an empty copy under the shared id.
            let stored = drive
                .get_object_versioned("gbo", &shared_path)
                .await
                .map_err(|error| {
                    if drive_error_is_not_found(&error) {
                        "Sheet not found".to_string()
                    } else {
                        log::warn!("shared sheet load of {shared_path} failed: {error}");
                        "Failed to load sheet".to_string()
                    }
                })?;
            Ok((stored.bytes, Some(access), stored.version))
        }
    }
}

pub async fn load_sheet_by_id(
    state: &SheetState,
    user_id: &str,
    sheet_id: &str,
) -> Result<crate::types::Spreadsheet, String> {
    load_sheet_by_id_versioned(state, user_id, sheet_id)
        .await
        .map(|(sheet, _)| sheet)
}

/// Loads a workbook together with the storage revision it was read from, so a
/// save can condition on the exact version the editor started from.
pub async fn load_sheet_by_id_versioned(
    state: &SheetState,
    user_id: &str,
    sheet_id: &str,
) -> Result<(crate::types::Spreadsheet, SheetObjectVersion), String> {
    let (bytes, shared, version) = fetch_sheet_bytes_by_id(state, user_id, sheet_id).await?;
    let sheet = decode_loaded_sheet(&bytes, sheet_id, user_id, shared.as_ref())?;
    Ok((sheet, version))
}

/// Loads the persisted workbook for read-only status reporting **without**
/// recalculating or refreshing its formula caches, so an uncached formula is
/// still reported honestly as `missing_cache` (#4690).
pub async fn load_persisted_sheet_by_id(
    state: &SheetState,
    user_id: &str,
    sheet_id: &str,
) -> Result<crate::types::Spreadsheet, String> {
    let (bytes, shared, _) = fetch_sheet_bytes_by_id(state, user_id, sheet_id).await?;
    parse_persisted_sheet(&bytes, user_id, shared.as_ref())
}

/// Resolves the app's `current` placeholder to the caller's newest workbook.
///
/// Toolbar modals and the cell-comment affordance post the literal id
/// `current` while the grid may not yet know the saved id; without this the
/// share wrote a grant against a non-existent resource and the comments landed
/// under `current:0:A1` (#3052). An empty result means the caller has no saved
/// workbook yet, and the caller must answer with a clear refusal.
pub async fn resolve_sheet_id(state: &SheetState, user_id: &str, sheet_id: &str) -> String {
    let trimmed = sheet_id.trim();
    if !trimmed.is_empty() && trimmed != "current" {
        return trimmed.to_string();
    }
    match list_own_sheets_from_drive(state, user_id).await {
        Ok(mut sheets) => {
            sheets.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            sheets.into_iter().next().map_or_else(String::new, |m| m.id)
        }
        Err(e) => {
            log::warn!("sheet id resolution for {trimmed:?} failed: {e}");
            String::new()
        }
    }
}
