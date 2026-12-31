//! Persistence and graph loading for the Designer app (#4737).

mod deploy;
mod history;
mod records;
mod scope;

pub use deploy::{deploy_document, DeployOutcome};
pub use history::{list_history, restore_history, HistoryItem};
pub use scope::{
    bot_id_text, ensure_sample_fixture, resolve_scope, DesignerScope, StoreFailure, StoreResult,
};

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Text, Timestamptz, Uuid as SqlUuid};
use serde::Serialize;
use uuid::Uuid;

use super::fixture;
use super::graph::{
    parse_basic_to_graph, parse_document, prepare_graph, validate_graph, DesignerGraph,
    PreparedGraph,
};
use super::types::{is_safe_slug, DialogRow, SaveRequest, ValidationResult};
use crate::DesignerState;
use records::{graph_for_record, load_dialog_record, DialogRecord};

#[derive(Debug, Clone, Serialize)]
pub struct DialogSummary {
    pub id: String,
    pub name: String,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScriptSummary {
    pub name: String,
    pub path: String,
    pub bucket: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveOutcome {
    pub id: String,
    pub name: String,
    pub content: String,
    pub graph: DesignerGraph,
    pub validation: ValidationResult,
    pub updated_at: DateTime<Utc>,
    pub history_id: Option<String>,
    pub created: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeleteOutcome {
    pub id: String,
    pub name: String,
    pub deleted_history: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadedGraph {
    pub source: &'static str,
    pub id: Option<String>,
    pub name: String,
    pub content: String,
    pub graph: DesignerGraph,
    pub bucket: Option<String>,
    pub path: Option<String>,
    pub updated_at: Option<DateTime<Utc>>,
    pub deployed_path: Option<String>,
}

fn loaded_from_record(record: DialogRecord) -> LoadedGraph {
    let graph = graph_for_record(&record);
    LoadedGraph {
        source: "dialog",
        id: Some(record.id.clone()),
        name: record.name.clone(),
        content: record.content.clone(),
        graph,
        bucket: None,
        path: None,
        updated_at: Some(record.updated_at),
        deployed_path: None,
    }
}

pub fn list_dialogs(
    state: &DesignerState,
    conn: &mut PgConnection,
    scope: &DesignerScope,
) -> StoreResult<Vec<DialogSummary>> {
    ensure_sample_fixture(state, conn, scope);
    let rows = diesel::sql_query(
        "SELECT id, name, content, updated_at FROM designer_dialogs \
         WHERE bot_id = $1 ORDER BY updated_at DESC LIMIT 50",
    )
    .bind::<Text, _>(bot_id_text(scope))
    .load::<DialogRow>(conn)
    .map_err(|error| StoreFailure::new("database_error", error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| DialogSummary {
            id: row.id,
            name: row.name,
            updated_at: Some(row.updated_at),
        })
        .collect())
}

pub fn list_scripts(
    state: &DesignerState,
    conn: &mut PgConnection,
    scope: &DesignerScope,
) -> StoreResult<Vec<ScriptSummary>> {
    let location = super::drive_location::resolve_drive_location_for_scope(state, conn, scope)
        .map_err(|_| StoreFailure::code_only("scope_required"))?;
    if location.bucket.trim().is_empty() {
        return Ok(Vec::new());
    }
    let prefix = location.key_prefix.clone();
    let listing = match (state.load_from_drive)(&location.bucket, &prefix) {
        Ok(listing) => listing,
        Err(_) => return Ok(Vec::new()),
    };
    let mut scripts: Vec<ScriptSummary> = listing
        .lines()
        .filter_map(|line| {
            let name = line.trim();
            if name.is_empty() || name.contains('/') || !name.to_ascii_lowercase().ends_with(".bas")
            {
                return None;
            }
            Some(ScriptSummary {
                name: name.to_string(),
                path: format!("{prefix}{name}"),
                bucket: location.bucket.clone(),
            })
        })
        .collect();
    scripts.sort_by(|left, right| left.name.cmp(&right.name));
    scripts.dedup_by(|left, right| left.path == right.path);
    Ok(scripts)
}

pub fn load_graph(
    state: &DesignerState,
    conn: &mut PgConnection,
    id: Option<&str>,
    path: Option<&str>,
    template: Option<&str>,
    _bucket: Option<&str>,
    scope: &DesignerScope,
) -> StoreResult<LoadedGraph> {
    ensure_sample_fixture(state, conn, scope);
    if let Some(template_key) = template.map(str::trim).filter(|value| !value.is_empty()) {
        let document = fixture::template_document(template_key)
            .map_err(|_| StoreFailure::code_only("not_found"))?;
        return Ok(LoadedGraph {
            source: "template",
            id: None,
            name: document.name.clone(),
            content: document.content.clone(),
            graph: document.graph.clone(),
            bucket: None,
            path: None,
            updated_at: None,
            deployed_path: document.deployed_path.clone(),
        });
    }
    if let Some(dialog_id) = id.map(str::trim).filter(|value| !value.is_empty()) {
        let record = load_dialog_record(conn, dialog_id, &bot_id_text(scope))?
            .ok_or_else(|| StoreFailure::code_only("not_found"))?;
        return Ok(loaded_from_record(record));
    }
    let requested_path = path
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| StoreFailure::code_only("missing_target"))?;
    let looks_like_key = requested_path.contains('/')
        || requested_path.contains('\\')
        || requested_path.contains(".gbapp")
        || requested_path.contains(".gbdialog");
    if !looks_like_key {
        let record = load_dialog_record(conn, requested_path, &bot_id_text(scope))?
            .ok_or_else(|| StoreFailure::code_only("not_found"))?;
        return Ok(loaded_from_record(record));
    }
    let location = super::drive_location::resolve_drive_location_for_scope(state, conn, scope)
        .map_err(|_| StoreFailure::code_only("scope_required"))?;
    if !location.contains_key(requested_path) {
        return Err(StoreFailure::code_only("forbidden"));
    }
    let drive_key = requested_path.trim_start_matches('/').to_string();
    let content = (state.load_from_drive)(&location.bucket, &drive_key)
        .map_err(|error| StoreFailure::new("not_found", error))?;
    if let Some(document) = parse_document(&content) {
        return Ok(LoadedGraph {
            source: "drive",
            id: None,
            name: document.name.clone(),
            content: document.content.clone(),
            graph: document.graph.clone(),
            bucket: Some(location.bucket),
            path: Some(drive_key),
            updated_at: None,
            deployed_path: document.deployed_path.clone(),
        });
    }
    let name = drive_key
        .rsplit('/')
        .next()
        .unwrap_or("dialog.bas")
        .trim_end_matches(".bas")
        .to_string();
    let graph = parse_basic_to_graph(&name, &content);
    Ok(LoadedGraph {
        source: "drive",
        id: None,
        name,
        content,
        graph,
        bucket: Some(location.bucket),
        path: Some(drive_key),
        updated_at: None,
        deployed_path: None,
    })
}

fn prepared_for_save(
    payload: &SaveRequest,
    existing: Option<&DialogRecord>,
) -> StoreResult<PreparedGraph> {
    if payload.nodes.is_none() && payload.content.is_none() {
        if let Some(record) = existing {
            let graph = graph_for_record(record);
            let validation = validate_graph(&graph, &record.content);
            return Ok(PreparedGraph {
                name: record.name.clone(),
                content: record.content.clone(),
                graph,
                validation,
            });
        }
    }
    prepare_graph(
        payload.name.as_deref(),
        payload.content.as_deref(),
        payload.nodes.as_ref(),
        payload.connections.as_ref(),
        existing.map(|record| record.name.as_str()),
    )
    .map_err(|code| {
        StoreFailure::code_only(match code.as_str() {
            "invalid_nodes" => "invalid_nodes",
            "invalid_connections" => "invalid_connections",
            _ => "invalid_graph",
        })
    })
}

pub fn save_document(
    state: &DesignerState,
    conn: &mut PgConnection,
    payload: &SaveRequest,
    deployed_path: Option<&str>,
    force_change: bool,
    scope: &DesignerScope,
) -> StoreResult<SaveOutcome> {
    ensure_sample_fixture(state, conn, scope);
    let id = match payload
        .id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(requested) => {
            if !is_safe_slug(requested) {
                return Err(StoreFailure::code_only("invalid_id"));
            }
            requested.to_string()
        }
        None => Uuid::new_v4().to_string(),
    };
    let existing = load_dialog_record(conn, &id, &bot_id_text(scope))?;
    let prepared = prepared_for_save(payload, existing.as_ref())?;
    let description = serde_json::to_string(&prepared.graph)
        .map_err(|error| StoreFailure::new("serialization_error", error.to_string()))?;
    let changed = force_change
        || match &existing {
            Some(record) => record.content != prepared.content || record.description != description,
            None => true,
        };
    let now = Utc::now();
    let bot_text = bot_id_text(scope);
    let affected = diesel::sql_query(
        "INSERT INTO designer_dialogs \
         (id, name, description, bot_id, content, is_active, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, false, $6, $6) \
         ON CONFLICT (id) DO UPDATE SET \
         name = EXCLUDED.name, description = EXCLUDED.description, \
         content = EXCLUDED.content, updated_at = EXCLUDED.updated_at \
         WHERE designer_dialogs.bot_id = EXCLUDED.bot_id",
    )
    .bind::<Text, _>(&id)
    .bind::<Text, _>(&prepared.name)
    .bind::<Text, _>(&description)
    .bind::<Text, _>(&bot_text)
    .bind::<Text, _>(&prepared.content)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|error| StoreFailure::new("database_error", error.to_string()))?;
    if affected == 0 {
        return Err(StoreFailure::code_only("forbidden"));
    }

    let mut history_id = None;
    if changed {
        {
            let bot_id = scope.bot_id;
            let change_uuid = Uuid::new_v4();
            let document = prepared.graph.document(&prepared.content, deployed_path);
            let new_content = serde_json::to_string(&document)
                .map_err(|error| StoreFailure::new("serialization_error", error.to_string()))?;
            let original_content = match &existing {
                Some(record) => {
                    let graph = graph_for_record(record);
                    serde_json::to_string(&graph.document(&record.content, None))
                        .unwrap_or_default()
                }
                None => String::new(),
            };
            let inserted = diesel::sql_query(
                "INSERT INTO designer_changes \
                 (id, bot_id, branch_id, change_type, description, file_path, \
                  original_content, new_content, created_at) \
                 VALUES ($1, $2, $3, 'TOOL', $4, $5, $6, $7, $8) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(change_uuid)
            .bind::<SqlUuid, _>(bot_id)
            .bind::<SqlUuid, _>(scope.branch_id)
            .bind::<Text, _>(&prepared.name)
            .bind::<Text, _>(&id)
            .bind::<Text, _>(&original_content)
            .bind::<Text, _>(&new_content)
            .bind::<Timestamptz, _>(now)
            .execute(conn);
            match inserted {
                Ok(_) => history_id = Some(change_uuid.to_string()),
                Err(error) => log::warn!("Designer history insert failed: {error}"),
            }
        }
    }

    Ok(SaveOutcome {
        id,
        name: prepared.name,
        content: prepared.content,
        graph: prepared.graph,
        validation: prepared.validation,
        updated_at: now,
        history_id,
        created: existing.is_none(),
    })
}

pub fn delete_dialog(
    conn: &mut PgConnection,
    raw_id: &str,
    scope: &DesignerScope,
) -> StoreResult<DeleteOutcome> {
    let id = raw_id.trim();
    if id.is_empty() || !is_safe_slug(id) {
        return Err(StoreFailure::code_only("invalid_id"));
    }
    let bot_text = bot_id_text(scope);
    let record = load_dialog_record(conn, id, &bot_text)?
        .ok_or_else(|| StoreFailure::code_only("not_found"))?;
    let branch_id = scope.branch_id;
    let (deleted_dialogs, deleted_history) =
        conn.transaction::<(usize, usize), diesel::result::Error, _>(|conn| {
            let dialogs = diesel::sql_query(
                "DELETE FROM designer_dialogs WHERE id = $1 AND bot_id = $2",
            )
            .bind::<Text, _>(id)
            .bind::<Text, _>(&bot_text)
            .execute(conn)?;
            if dialogs == 0 {
                return Ok((0, 0));
            }
            let history = diesel::sql_query(
                "DELETE FROM designer_changes WHERE file_path = $1 AND branch_id = $2",
            )
            .bind::<Text, _>(id)
            .bind::<SqlUuid, _>(branch_id)
            .execute(conn)?;
            Ok((dialogs, history))
        })
        .map_err(|error| StoreFailure::new("database_error", error.to_string()))?;
    if deleted_dialogs == 0 {
        return Err(StoreFailure::code_only("not_found"));
    }
    Ok(DeleteOutcome {
        id: record.id,
        name: record.name,
        deleted_history,
    })
}

pub fn seed_fixture_route(
    state: &DesignerState,
    conn: &mut PgConnection,
    scope: &DesignerScope,
) -> StoreResult<fixture::FixtureSeedReport> {
    if scope.branch_id != fixture::SAMPLE_BRANCH_ID {
        return Err(StoreFailure::code_only("fixture_forbidden"));
    }
    fixture::seed_fixture_for_state(state, conn, scope)
        .map_err(|error| StoreFailure::new("fixture_failed", error))
}
