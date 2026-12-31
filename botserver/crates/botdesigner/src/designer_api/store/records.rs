//! Shared Designer dialog record helpers (#4737).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Text, Timestamptz};
use diesel::OptionalExtension;

use super::super::graph::{parse_basic_to_graph, parse_graph_description, DesignerGraph};
use super::scope::{StoreFailure, StoreResult};

#[derive(QueryableByName)]
pub(super) struct DialogRecord {
    #[diesel(sql_type = Text)]
    pub id: String,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Text)]
    pub description: String,
    #[diesel(sql_type = Text)]
    pub content: String,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

pub(super) fn load_dialog_record(
    conn: &mut PgConnection,
    id: &str,
    bot_id: &str,
) -> StoreResult<Option<DialogRecord>> {
    diesel::sql_query(
        "SELECT id, name, description, content, updated_at \
         FROM designer_dialogs WHERE id = $1 AND bot_id = $2",
    )
    .bind::<Text, _>(id)
    .bind::<Text, _>(bot_id)
    .get_result::<DialogRecord>(conn)
    .optional()
    .map_err(|error| StoreFailure::new("database_error", error.to_string()))
}

pub(super) fn graph_for_record(record: &DialogRecord) -> DesignerGraph {
    let mut graph = match parse_graph_description(&record.description) {
        Some(graph) => graph,
        None => parse_basic_to_graph(&record.name, &record.content),
    };
    if graph.name.trim().is_empty() || graph.name != record.name {
        graph.name = record.name.clone();
    }
    graph
}
