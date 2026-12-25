//! Safe run summaries and selection projection for Settings → Sample (#4244).

use botcore::shared::state::AppState;
use serde_json::{json, Value};
use uuid::Uuid;

use super::catalog::catalog;
use super::state::StoredSelection;
use super::workday_model::{folder_labels, CREDENTIAL_TTL_SECS};
use super::workday_ops::{db_pool, groups_of};
use super::workday_store::{
    learner_email, list_drive_objects, list_participants, list_records, load_active_run,
    load_latest_run, owner_display_name, RunRow,
};

pub(crate) fn run_summary(state: &AppState, owner_user_id: Uuid, run: &RunRow) -> Value {
    let pool = db_pool(state);
    let participants = list_participants(pool, run.id).unwrap_or_else(|_| Vec::new());
    let drive_rows = list_drive_objects(pool, run.id).unwrap_or_else(|_| Vec::new());
    let groups = groups_of(run);
    let records = list_records(pool, run.id, &groups, None).unwrap_or_else(|_| Vec::new());
    let mut by_app: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut by_group: serde_json::Map<String, Value> = serde_json::Map::new();
    for record in &records {
        let app_count = by_app
            .get(&record.app_id)
            .and_then(Value::as_i64)
            .unwrap_or(0)
            + 1;
        by_app.insert(record.app_id.clone(), json!(app_count));
        let group_count = by_group
            .get(&record.group_id)
            .and_then(Value::as_i64)
            .unwrap_or(0)
            + 1;
        by_group.insert(record.group_id.clone(), json!(group_count));
    }
    let catalog_ref = match catalog() {
        Ok(catalog) => Some(catalog),
        Err(_) => None,
    };
    let mut folders: Vec<String> = Vec::new();
    for row in &drive_rows {
        if !folders.contains(&row.folder) {
            folders.push(row.folder.clone());
        }
    }
    let labels = folder_labels(&run.template_id, &run.locale);
    let app_outcomes: Vec<Value> = catalog_ref
        .map(|catalog| {
            catalog
                .app_groups
                .iter()
                .flat_map(|(group_id, apps)| {
                    apps.iter().map(move |app| (group_id.clone(), app.clone()))
                })
                .map(|(group_id, app_id)| {
                    let enabled = groups.contains(&group_id);
                    let count = by_app.get(&app_id).and_then(Value::as_i64).unwrap_or(0);
                    json!({
                        "app_id": app_id,
                        "group": group_id,
                        "state": if !enabled { "disabled" } else if count > 0 { "inserted" } else { "planned" },
                        "records": count,
                        "available": true,
                        "reason": if enabled { "" } else { "group_disabled" }
                    })
                })
                .collect()
        })
        .unwrap_or_else(Vec::new);
    let learner_name = owner_display_name(pool, owner_user_id);
    let locale = LocaleLabel::for_code(&run.locale);
    json!({
        "id": run.id,
        "template": run.template_id,
        "company": catalog_ref.and_then(|catalog| catalog.templates.get(&run.template_id)).map(|t| t.company.clone()),
        "case_id": catalog_ref.and_then(|catalog| catalog.templates.get(&run.template_id)).map(|t| t.case_id.clone()),
        "locale": run.locale,
        "locale_label": locale,
        "reference_date": run.reference_date,
        "time_zone": run.time_zone,
        "status": run.status,
        "revision": run.revision,
        "enabled_groups": groups,
        "owner": {
            "user_id": owner_user_id,
            "display_name": learner_name,
            "role": "learner",
            "address": learner_email(run.id)
        },
        "pack": {
            "sha256": run.pack_sha256,
            "bytes": run.pack_bytes,
            "source": run.pack_source,
            "catalog_version": run.catalog_version,
            "catalog_sha256": run.catalog_sha256
        },
        "drive": {
            "mirror_status": run.drive_mirror_status,
            "prefix": run.drive_prefix,
            "folders": folders,
            "folder_labels": labels.iter().map(|(key, label)| json!({"key": key, "name": label})).collect::<Vec<_>>(),
            "files": drive_rows.iter().map(|row| json!({
                "id": row.id,
                "path": row.path,
                "folder": row.folder,
                "filename": row.filename,
                "mime_type": row.mime_type,
                "size": row.size,
                "sha256": row.sha256,
                "original_sha256": row.original_sha256,
                "version": row.version,
                "mirrored": row.drive_mirrored
            })).collect::<Vec<_>>()
        },
        "participants": participants.iter().map(|participant| json!({
            "id": participant.id,
            "role": participant.role,
            "display_name": participant.display_name,
            "job_title": participant.job_title,
            "alias": participant.alias,
            "email": participant.email,
            "active": participant.active,
            "revoked": participant.revoked_at.is_some(),
            "credential_version": participant.credential_version,
            "credential_expires_at": participant.credential_expires_at.map(|at| at.to_rfc3339()),
            "has_credential_window": participant.credential_expires_at.is_some_and(|at| at > chrono::Utc::now())
        })).collect::<Vec<_>>(),
        "records": {
            "total": records.len(),
            "by_app": by_app,
            "by_group": by_group
        },
        "app_outcomes": app_outcomes,
        "last_error": run.last_error,
        "created_at": run.created_at.to_rfc3339(),
        "updated_at": run.updated_at.to_rfc3339(),
        "activated_at": run.activated_at.map(|at| at.to_rfc3339()),
        "suspended_at": run.suspended_at.map(|at| at.to_rfc3339()),
        "credential_ttl_secs": CREDENTIAL_TTL_SECS
    })
}

pub(crate) fn selection_summary(
    state: &AppState,
    owner_user_id: Uuid,
    selection: &StoredSelection,
) -> Option<Value> {
    let run = if selection.template.is_some() {
        load_active_run(db_pool(state), owner_user_id)
            .ok()
            .flatten()
            .or_else(|| load_latest_run(db_pool(state), owner_user_id).ok().flatten())
    } else {
        load_latest_run(db_pool(state), owner_user_id).ok().flatten()
    }?;
    Some(run_summary(state, owner_user_id, &run))
}

struct LocaleLabel;
impl LocaleLabel {
    fn for_code(code: &str) -> String {
        match code {
            "pt-BR" => "Português (Brasil)".to_string(),
            "en" => "English".to_string(),
            "es" => "Español".to_string(),
            "fr" => "Français".to_string(),
            "de" => "Deutsch".to_string(),
            "it" => "Italiano".to_string(),
            "ru" => "Русский".to_string(),
            "ja" => "日本語".to_string(),
            "ko" => "한국어".to_string(),
            "zh-CN" => "中文".to_string(),
            other => other.to_string(),
        }
    }
}


