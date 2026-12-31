//! Persistent version/change history for the Designer app (#4737).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::OptionalExtension;
use serde::Serialize;
use uuid::Uuid;

use super::records::{graph_for_record, load_dialog_record};
use super::scope::{bot_id_text, ensure_sample_fixture, DesignerScope, StoreFailure, StoreResult};
use super::LoadedGraph;
use crate::designer_api::graph::{parse_basic_to_graph, parse_document};
use crate::DesignerState;

#[derive(Debug, Clone, Serialize)]
pub struct HistoryItem {
    pub id: String,
    pub change_type: String,
    pub description: String,
    pub file_path: String,
    pub created_at: Option<DateTime<Utc>>,
    pub preview: String,
    pub deployed_path: Option<String>,
}

#[derive(QueryableByName)]
struct ChangeRecord {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    change_type: String,
    #[diesel(sql_type = Text)]
    description: String,
    #[diesel(sql_type = Text)]
    file_path: String,
    #[diesel(sql_type = Text)]
    new_content: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    created_at: Option<DateTime<Utc>>,
}

pub fn list_history(
    state: &DesignerState,
    conn: &mut PgConnection,
    id: Option<&str>,
    path: Option<&str>,
    scope: &DesignerScope,
) -> StoreResult<Vec<HistoryItem>> {
    ensure_sample_fixture(state, conn, scope);
    let target = id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| path.map(str::trim).filter(|value| !value.is_empty()))
        .ok_or_else(|| StoreFailure::code_only("missing_target"))?;
    let bot_id = scope.bot_id;
    let rows = diesel::sql_query(
        "SELECT id, change_type, description, file_path, new_content, created_at \
         FROM designer_changes \
         WHERE bot_id = $1 AND branch_id = $2 AND file_path = $3 \
         ORDER BY created_at DESC NULLS LAST, id DESC LIMIT 50",
    )
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(target)
    .load::<ChangeRecord>(conn)
    .map_err(|error| StoreFailure::new("database_error", error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let document = parse_document(&row.new_content);
            let preview = match &document {
                Some(document) => document
                    .content
                    .chars()
                    .take(120)
                    .collect::<String>()
                    .replace('\n', " "),
                None => row.new_content.chars().take(120).collect(),
            };
            HistoryItem {
                id: row.id.to_string(),
                change_type: row.change_type,
                description: row.description,
                file_path: row.file_path,
                created_at: row.created_at,
                preview,
                deployed_path: document.and_then(|doc| doc.deployed_path),
            }
        })
        .collect())
}

pub fn restore_history(
    state: &DesignerState,
    conn: &mut PgConnection,
    change_id: &str,
    dialog_id: Option<&str>,
    scope: &DesignerScope,
) -> StoreResult<LoadedGraph> {
    ensure_sample_fixture(state, conn, scope);
    let bot_id = scope.bot_id;
    let change_uuid = Uuid::parse_str(change_id.trim())
        .map_err(|_| StoreFailure::code_only("invalid_change_id"))?;
    let record = diesel::sql_query(
        "SELECT id, change_type, description, file_path, new_content, created_at \
         FROM designer_changes WHERE id = $1 AND bot_id = $2 AND branch_id = $3",
    )
    .bind::<SqlUuid, _>(change_uuid)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .get_result::<ChangeRecord>(conn)
    .optional()
    .map_err(|error| StoreFailure::new("database_error", error.to_string()))?
    .ok_or_else(|| StoreFailure::code_only("not_found"))?;
    let document = match parse_document(&record.new_content) {
        Some(document) => document,
        None => {
            let graph = parse_basic_to_graph(&record.description, &record.new_content);
            graph.document(&record.new_content, None)
        }
    };
    let default_target = crate::designer_api::types::is_safe_slug(&record.file_path)
        .then(|| record.file_path.clone());
    let target = match dialog_id.map(str::trim).filter(|value| !value.is_empty()) {
        Some(requested) if crate::designer_api::types::is_safe_slug(requested) => {
            if default_target.as_deref() != Some(requested) {
                return Err(StoreFailure::code_only("invalid_id"));
            }
            Some(requested.to_string())
        }
        Some(_) => return Err(StoreFailure::code_only("invalid_id")),
        None => default_target,
    };
    let Some(target_id) = target else {
        return Ok(LoadedGraph {
            source: "history",
            id: None,
            name: document.name.clone(),
            content: document.content.clone(),
            graph: document.graph.clone(),
            bucket: None,
            path: None,
            updated_at: None,
            deployed_path: document.deployed_path.clone(),
        });
    };
    let mut graph = document.graph.clone();
    if graph.name.trim().is_empty() || graph.name != document.name {
        graph.name = document.name.clone();
    }
    let description = serde_json::to_string(&graph)
        .map_err(|error| StoreFailure::new("serialization_error", error.to_string()))?;
    let now = Utc::now();
    let bot_text = bot_id_text(&scope);
    let previous_record = load_dialog_record(conn, &target_id, &bot_id_text(scope))?;
    let original_content = previous_record
        .as_ref()
        .map(|current| {
            let current_graph = graph_for_record(current);
            serde_json::to_string(&current_graph.document(&current.content, None))
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let affected = diesel::sql_query(
        "INSERT INTO designer_dialogs \
         (id, name, description, bot_id, content, is_active, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, false, $6, $6) \
         ON CONFLICT (id) DO UPDATE SET \
         name = EXCLUDED.name, description = EXCLUDED.description, \
         content = EXCLUDED.content, updated_at = EXCLUDED.updated_at \
         WHERE designer_dialogs.bot_id = EXCLUDED.bot_id",
    )
    .bind::<Text, _>(&target_id)
    .bind::<Text, _>(&document.name)
    .bind::<Text, _>(&description)
    .bind::<Text, _>(&bot_text)
    .bind::<Text, _>(&document.content)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|error| StoreFailure::new("database_error", error.to_string()))?;
    if affected == 0 {
        return Err(StoreFailure::code_only("forbidden"));
    }
    let new_change_uuid = Uuid::new_v4();
    let new_content = serde_json::to_string(&document)
        .map_err(|error| StoreFailure::new("serialization_error", error.to_string()))?;
    let _ = diesel::sql_query(
        "INSERT INTO designer_changes \
         (id, bot_id, branch_id, change_type, description, file_path, \
          original_content, new_content, created_at) \
         VALUES ($1, $2, $3, 'TOOL', $4, $5, $6, $7, $8) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(new_change_uuid)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<Text, _>(&document.name)
    .bind::<Text, _>(&target_id)
    .bind::<Text, _>(&original_content)
    .bind::<Text, _>(&new_content)
    .bind::<Timestamptz, _>(now)
    .execute(conn);
    Ok(LoadedGraph {
        source: "history",
        id: Some(target_id),
        name: document.name,
        content: document.content,
        graph,
        bucket: None,
        path: None,
        updated_at: Some(now),
        deployed_path: document.deployed_path,
    })
}
