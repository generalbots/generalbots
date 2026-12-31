//! Deterministic, idempotent Designer sample fixture (#4737).
//!
//! The committed JSON under `fixtures/designer_mvp_4737.json` defines sample
//! dialogs, their graph JSON, BASIC export, validation expectations and
//! history snapshots. Seeding is confined to the dedicated sample branch;
//! every id is branch-derived and every insert uses `ON CONFLICT DO NOTHING`.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Text, Timestamptz, Uuid as SqlUuid};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::graph::{parse_document, safe_bas_file_name, DesignerGraph, GraphDocument};
use crate::DesignerState;

pub const FIXTURE_VERSION: &str = "designer-mvp-v1";
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
pub const FIXTURE_DOCUMENT: &str = include_str!("../../fixtures/designer_mvp_4737.json");

#[derive(Debug, Clone, Deserialize)]
pub struct DesignerFixture {
    pub issue: u32,
    pub fixture: String,
    pub templates: Vec<FixtureTemplate>,
    pub invalid_sample: FixtureInvalidSample,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixtureTemplate {
    pub key: String,
    pub name: String,
    pub description: String,
    pub file_name: String,
    pub content: String,
    pub graph: DesignerGraph,
    pub history: Vec<FixtureHistory>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixtureHistory {
    pub key: String,
    pub change_type: String,
    pub description: String,
    pub created_at: String,
    pub content: String,
    pub graph: DesignerGraph,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixtureInvalidSample {
    pub name: String,
    pub content: String,
    pub expected_errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureTemplateSummary {
    pub key: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureSeedReport {
    pub fixture: String,
    pub branch_id: String,
    pub dialogs_inserted: usize,
    pub dialogs_skipped: usize,
    pub changes_inserted: usize,
    pub changes_skipped: usize,
    pub drive_written: usize,
    pub drive_skipped: usize,
    pub drive_failed: usize,
}

pub struct FixtureDialogRow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub bot_id: String,
    pub content: String,
}

pub struct FixtureChangeRow {
    pub id: String,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub change_type: String,
    pub description: String,
    pub file_path: String,
    pub original_content: String,
    pub new_content: String,
    pub created_at: DateTime<Utc>,
}

pub trait FixtureBackend {
    fn insert_dialog(&mut self, row: &FixtureDialogRow) -> Result<bool, String>;
    fn insert_change(&mut self, row: &FixtureChangeRow) -> Result<bool, String>;
    fn drive_exists(&mut self, bucket: &str, key: &str) -> Result<bool, String>;
    fn drive_write(&mut self, bucket: &str, key: &str, content: &str) -> Result<(), String>;
}

pub fn load_fixture() -> Result<DesignerFixture, String> {
    let fixture: DesignerFixture =
        serde_json::from_str(FIXTURE_DOCUMENT).map_err(|error| error.to_string())?;
    if fixture.issue != 4737 {
        return Err(format!("fixture issue mismatch: {}", fixture.issue));
    }
    if fixture.fixture != FIXTURE_VERSION {
        return Err(format!(
            "fixture version mismatch: expected {FIXTURE_VERSION}, found {}",
            fixture.fixture
        ));
    }
    if fixture.templates.is_empty() {
        return Err("designer fixture has no templates".to_string());
    }
    Ok(fixture)
}

pub fn fixture_dialog_id(branch: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:designer:{key}").as_bytes(),
    )
}

pub fn fixture_change_id(branch: Uuid, dialog_key: &str, change_key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:designer:{dialog_key}:change:{change_key}").as_bytes(),
    )
}

pub fn template_summaries() -> Vec<FixtureTemplateSummary> {
    match load_fixture() {
        Ok(fixture) => fixture
            .templates
            .into_iter()
            .map(|template| FixtureTemplateSummary {
                key: template.key,
                name: template.name,
                description: template.description,
            })
            .collect(),
        Err(error) => {
            log::error!("Designer fixture metadata unavailable: {error}");
            Vec::new()
        }
    }
}

pub fn template_document(key: &str) -> Result<GraphDocument, String> {
    let fixture = load_fixture()?;
    let template = fixture
        .templates
        .into_iter()
        .find(|template| template.key == key)
        .ok_or_else(|| "template_not_found".to_string())?;
    let mut graph = template.graph;
    graph.name = template.name;
    Ok(graph.document(&template.content, None))
}

fn parse_timestamp(raw: &str) -> Result<DateTime<Utc>, String> {
    DateTime::parse_from_rfc3339(raw)
        .map(|value| value.with_timezone(&Utc))
        .map_err(|error| format!("invalid fixture timestamp {raw}: {error}"))
}

/// Core seeding logic, generic over the storage backend so idempotency and
/// branch scoping are exercised offline without a database.
pub fn run_fixture_seed<B: FixtureBackend>(
    fixture: &DesignerFixture,
    branch: Uuid,
    bot_id: Option<Uuid>,
    bucket: &str,
    dialog_prefix: &str,
    backend: &mut B,
) -> Result<FixtureSeedReport, String> {
    let mut report = FixtureSeedReport {
        fixture: fixture.fixture.clone(),
        branch_id: branch.to_string(),
        dialogs_inserted: 0,
        dialogs_skipped: 0,
        changes_inserted: 0,
        changes_skipped: 0,
        drive_written: 0,
        drive_skipped: 0,
        drive_failed: 0,
    };
    for template in &fixture.templates {
        let dialog_id = fixture_dialog_id(branch, &template.key).to_string();
        let mut graph = template.graph.clone();
        graph.name = template.name.clone();
        let row = FixtureDialogRow {
            id: dialog_id.clone(),
            name: template.name.clone(),
            description: serde_json::to_string(&graph).map_err(|error| error.to_string())?,
            bot_id: bot_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| branch.to_string()),
            content: template.content.clone(),
        };
        if backend.insert_dialog(&row)? {
            report.dialogs_inserted += 1;
        } else {
            report.dialogs_skipped += 1;
        }

        let file_name = safe_bas_file_name(&template.file_name);
        let drive_key = format!("{dialog_prefix}{file_name}");
        match backend.drive_exists(bucket, &drive_key) {
            Ok(true) => report.drive_skipped += 1,
            Ok(false) => match backend.drive_write(bucket, &drive_key, &template.content) {
                Ok(()) => report.drive_written += 1,
                Err(error) => {
                    report.drive_failed += 1;
                    log::warn!("Designer fixture Drive write skipped for {drive_key}: {error}");
                }
            },
            Err(error) => {
                report.drive_failed += 1;
                log::warn!("Designer fixture Drive probe failed for {drive_key}: {error}");
            }
        }

        if let Some(bot_id) = bot_id {
            let mut previous_content = String::new();
            for history in &template.history {
                let change_id = fixture_change_id(branch, &template.key, &history.key).to_string();
                let mut history_graph = history.graph.clone();
                history_graph.name = template.name.clone();
                let document = history_graph.document(&history.content, None);
                let new_content =
                    serde_json::to_string(&document).map_err(|error| error.to_string())?;
                let change = FixtureChangeRow {
                    id: change_id,
                    bot_id,
                    branch_id: branch,
                    change_type: history.change_type.clone(),
                    description: history.description.clone(),
                    file_path: dialog_id.clone(),
                    original_content: previous_content.clone(),
                    new_content: new_content.clone(),
                    created_at: parse_timestamp(&history.created_at)?,
                };
                if backend.insert_change(&change)? {
                    report.changes_inserted += 1;
                } else {
                    report.changes_skipped += 1;
                }
                previous_content = new_content;
            }
        }
    }
    Ok(report)
}

struct StateFixtureBackend<'a> {
    state: &'a DesignerState,
    conn: &'a mut PgConnection,
}

impl FixtureBackend for StateFixtureBackend<'_> {
    fn insert_dialog(&mut self, row: &FixtureDialogRow) -> Result<bool, String> {
        let affected = diesel::sql_query(
            "INSERT INTO designer_dialogs \
             (id, name, description, bot_id, content, is_active, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, false, NOW(), NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<Text, _>(&row.id)
        .bind::<Text, _>(&row.name)
        .bind::<Text, _>(&row.description)
        .bind::<Text, _>(&row.bot_id)
        .bind::<Text, _>(&row.content)
        .execute(&mut *self.conn)
        .map_err(|error| error.to_string())?;
        Ok(affected > 0)
    }

    fn insert_change(&mut self, row: &FixtureChangeRow) -> Result<bool, String> {
        let id = Uuid::parse_str(&row.id).map_err(|error| error.to_string())?;
        let affected = diesel::sql_query(
            "INSERT INTO designer_changes \
             (id, bot_id, branch_id, change_type, description, file_path, \
              original_content, new_content, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(row.bot_id)
        .bind::<SqlUuid, _>(row.branch_id)
        .bind::<Text, _>(&row.change_type)
        .bind::<Text, _>(&row.description)
        .bind::<Text, _>(&row.file_path)
        .bind::<Text, _>(&row.original_content)
        .bind::<Text, _>(&row.new_content)
        .bind::<Timestamptz, _>(row.created_at)
        .execute(&mut *self.conn)
        .map_err(|error| error.to_string())?;
        Ok(affected > 0)
    }

    fn drive_exists(&mut self, bucket: &str, key: &str) -> Result<bool, String> {
        match (self.state.load_from_drive)(bucket, key) {
            Ok(_) => Ok(true),
            Err(_) => Ok(false),
        }
    }

    fn drive_write(&mut self, bucket: &str, key: &str, content: &str) -> Result<(), String> {
        (self.state.write_to_drive)(bucket, key, content.as_bytes(), "text/plain")
    }
}

/// Seeds the sample fixture only when the resolved branch is the dedicated
/// sample branch. Real workspaces are never modified.
pub fn seed_fixture_for_state(
    state: &DesignerState,
    conn: &mut PgConnection,
    scope: &super::store::DesignerScope,
) -> Result<FixtureSeedReport, String> {
    if scope.branch_id != SAMPLE_BRANCH_ID {
        return Err("sample_only".to_string());
    }
    let fixture = load_fixture()?;
    let location = super::drive_location::resolve_drive_location_for_scope(state, conn, scope)?;
    if location.bucket.trim().is_empty() || location.key_prefix.trim().is_empty() {
        return Err("invalid_bucket".to_string());
    }
    let mut backend = StateFixtureBackend { state, conn };
    run_fixture_seed(
        &fixture,
        scope.branch_id,
        Some(scope.bot_id),
        &location.bucket,
        &location.key_prefix,
        &mut backend,
    )
}

/// Resolves the Designer dialog document for a fixture template snapshot.
pub fn history_document(template_key: &str, history_key: &str) -> Option<GraphDocument> {
    let fixture = load_fixture().ok()?;
    let template = fixture
        .templates
        .iter()
        .find(|template| template.key == template_key)?;
    let history = template
        .history
        .iter()
        .find(|entry| entry.key == history_key)?;
    let mut graph = history.graph.clone();
    graph.name = template.name.clone();
    Some(graph.document(&history.content, None))
}

pub fn parse_snapshot(content: &str) -> Option<GraphDocument> {
    parse_document(content)
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
