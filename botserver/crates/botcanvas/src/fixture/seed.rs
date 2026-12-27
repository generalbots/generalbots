use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{
    Bool, Float8, Integer, Jsonb, Nullable, SmallInt, Text, Timestamptz, Uuid as SqlUuid,
};
use uuid::Uuid;

use super::{FixturePlan, FixtureScope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureRow {
    pub table: &'static str,
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureSummary {
    pub board_id: Uuid,
    pub rows: Vec<FixtureRow>,
    pub inserted_rows: usize,
}

impl FixtureSummary {
    pub fn total_inserted(&self) -> usize {
        self.inserted_rows
    }
}

/// Seeds the Canvas fixture for `scope` at the current time.
pub fn seed_canvas_fixture(
    conn: &mut PgConnection,
    scope: &FixtureScope,
) -> Result<FixtureSummary, String> {
    seed_canvas_fixture_at(conn, scope, Utc::now())
}

/// Same as [`seed_canvas_fixture`] with an explicit time, for tests/tools.
pub fn seed_canvas_fixture_at(
    conn: &mut PgConnection,
    scope: &FixtureScope,
    now: DateTime<Utc>,
) -> Result<FixtureSummary, String> {
    if scope.org_id.is_nil() || scope.branch_id.is_nil() || scope.bot_id.is_nil() {
        return Err("canvas fixture requires tenant, branch and bot ids".to_string());
    }
    if scope.actor_id.is_nil() {
        return Err("canvas fixture requires an owner/actor id".to_string());
    }
    let plan = FixturePlan::build(*scope, now);
    let mut inserted_rows = 0;
    inserted_rows += seed_board(conn, &plan)?;
    for element in &plan.elements {
        inserted_rows += seed_element(conn, &plan, element)?;
    }
    inserted_rows += seed_version(conn, &plan)?;
    inserted_rows += seed_comment(conn, &plan)?;
    inserted_rows += seed_collaborator(conn, &plan)?;
    let rows = plan
        .rows()
        .into_iter()
        .map(|(table, id)| FixtureRow { table, id })
        .collect();
    Ok(FixtureSummary {
        board_id: plan.board.id,
        rows,
        inserted_rows,
    })
}

/// Alias kept for callers following the common `seed_sample_fixture` name.
pub fn seed_sample_fixture(
    conn: &mut PgConnection,
    scope: &FixtureScope,
) -> Result<FixtureSummary, String> {
    seed_canvas_fixture(conn, scope)
}

fn seed_board(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    diesel::sql_query(
        "INSERT INTO canvases (id, org_id, bot_id, branch_id, name, description, width, height, \
         background_color, is_public, is_template, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(plan.board.id)
    .bind::<SqlUuid, _>(plan.scope.org_id)
    .bind::<SqlUuid, _>(plan.scope.bot_id)
    .bind::<SqlUuid, _>(plan.scope.branch_id)
    .bind::<Text, _>(plan.board.name)
    .bind::<Nullable<Text>, _>(Some(plan.board.description))
    .bind::<Integer, _>(plan.board.width)
    .bind::<Integer, _>(plan.board.height)
    .bind::<Text, _>(plan.board.background_color)
    .bind::<Bool, _>(plan.board.is_public)
    .bind::<Bool, _>(plan.board.is_template)
    .bind::<SqlUuid, _>(plan.board.created_by)
    .bind::<Timestamptz, _>(plan.board.created_at)
    .bind::<Timestamptz, _>(plan.board.updated_at)
    .execute(conn)
    .map_err(|error| format!("seed canvases: {error}"))
}

fn seed_element(
    conn: &mut PgConnection,
    plan: &FixturePlan,
    element: &super::FixtureElement,
) -> Result<usize, String> {
    let properties = crate::properties_codec::encode(&element.properties);
    diesel::sql_query(
        "INSERT INTO canvas_elements (id, canvas_id, element_type, x, y, width, height, rotation, \
         z_index, locked, properties, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(element.id)
    .bind::<SqlUuid, _>(plan.board.id)
    .bind::<SmallInt, _>(element.element_type.code())
    .bind::<Float8, _>(element.x)
    .bind::<Float8, _>(element.y)
    .bind::<Float8, _>(element.width)
    .bind::<Float8, _>(element.height)
    .bind::<Float8, _>(element.rotation)
    .bind::<Integer, _>(element.z_index)
    .bind::<Bool, _>(element.locked)
    .bind::<Jsonb, _>(&properties)
    .bind::<SqlUuid, _>(plan.board.created_by)
    .bind::<Timestamptz, _>(plan.board.created_at)
    .bind::<Timestamptz, _>(plan.board.updated_at)
    .execute(conn)
    .map_err(|error| format!("seed canvas_elements: {error}"))
}

fn seed_version(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    diesel::sql_query(
        "INSERT INTO canvas_versions (id, canvas_id, version_number, name, elements_snapshot, \
         created_by, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(plan.version.id)
    .bind::<SqlUuid, _>(plan.board.id)
    .bind::<Integer, _>(plan.version.version_number)
    .bind::<Nullable<Text>, _>(Some(plan.version.name))
    .bind::<Jsonb, _>(&plan.version.elements_snapshot)
    .bind::<SqlUuid, _>(plan.version.created_by)
    .bind::<Timestamptz, _>(plan.version.created_at)
    .execute(conn)
    .map_err(|error| format!("seed canvas_versions: {error}"))
}

fn seed_comment(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    diesel::sql_query(
        "INSERT INTO canvas_comments (id, canvas_id, element_id, parent_comment_id, author_id, \
         content, x_position, y_position, resolved, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, false, $9, $10) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(plan.comment.id)
    .bind::<SqlUuid, _>(plan.board.id)
    .bind::<Nullable<SqlUuid>, _>(Some(plan.comment.element_id))
    .bind::<Nullable<SqlUuid>, _>(None::<Uuid>)
    .bind::<SqlUuid, _>(plan.comment.author_id)
    .bind::<Text, _>(plan.comment.content)
    .bind::<Nullable<Float8>, _>(Some(plan.comment.x_position))
    .bind::<Nullable<Float8>, _>(Some(plan.comment.y_position))
    .bind::<Timestamptz, _>(plan.comment.created_at)
    .bind::<Timestamptz, _>(plan.comment.created_at)
    .execute(conn)
    .map_err(|error| format!("seed canvas_comments: {error}"))
}

fn seed_collaborator(conn: &mut PgConnection, plan: &FixturePlan) -> Result<usize, String> {
    diesel::sql_query(
        "INSERT INTO canvas_collaborators (id, canvas_id, user_id, permission, added_by, added_at) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(plan.collaborator.id)
    .bind::<SqlUuid, _>(plan.board.id)
    .bind::<SqlUuid, _>(plan.collaborator.user_id)
    .bind::<Text, _>(plan.collaborator.permission)
    .bind::<Nullable<SqlUuid>, _>(Some(plan.collaborator.added_by))
    .bind::<Timestamptz, _>(plan.collaborator.added_at)
    .execute(conn)
    .map_err(|error| format!("seed canvas_collaborators: {error}"))
}
