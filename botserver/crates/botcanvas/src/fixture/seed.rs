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
    if scope != &super::sample_canvas_scope() {
        return Err("canvas fixture requires the dedicated sample workspace".into());
    }
    conn.transaction::<_, diesel::result::Error, _>(|tx| {
        seed_plan(tx, FixturePlan::build(*scope, now))
    }).map_err(|error| format!("canvas sample transaction: {error}"))
}

fn seed_plan(conn: &mut PgConnection, mut plan: FixturePlan) -> QueryResult<FixtureSummary> {
    use crate::canvases as c;
    let scope = plan.scope;
    #[derive(QueryableByName)]
    struct Members {
        #[diesel(sql_type = Bool)]
        editor: bool,
    }
    let members = diesel::sql_query(
        "SELECT EXISTS (SELECT 1 FROM user_organizations m JOIN users u ON u.id = m.user_id
                        WHERE m.org_id = $1 AND m.user_id = $5 AND u.is_active) AS editor
         FROM bots b JOIN branches r ON r.id = b.branch_id AND r.org_id = b.org_id
         JOIN user_organizations m ON m.org_id = b.org_id
         JOIN users u ON u.id = m.user_id
         WHERE b.org_id = $1 AND b.branch_id = $2 AND b.id = $3 AND u.id = $4
           AND b.tenant_id = $6 AND r.tenant_id = b.tenant_id
           AND b.is_active AND r.is_active AND u.is_active FOR UPDATE OF b"
    ).bind::<SqlUuid, _>(scope.org_id)
     .bind::<SqlUuid, _>(scope.branch_id)
     .bind::<SqlUuid, _>(scope.bot_id)
     .bind::<SqlUuid, _>(scope.actor_id)
     .bind::<SqlUuid, _>(plan.collaborator.user_id)
     .bind::<SqlUuid, _>(Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0001))
     .get_result::<Members>(conn)?;

    // The original sample pack gave its empty board a random UUID. Reuse
    // only that exact template in the dedicated scope, never a name alone.
    let existing = c::table.filter(c::id.eq(plan.board.id).or(
        c::branch_id.eq(scope.branch_id).and(c::name.eq(plan.board.name))
    )).for_update().load::<crate::DbCanvas>(conn)?;
    match existing.as_slice() {
        [] => (),
        [board] if board.org_id == scope.org_id && board.bot_id == scope.bot_id
            && board.branch_id == scope.branch_id && board.created_by == scope.actor_id
            && (board.id == plan.board.id || (board.is_public && !board.is_template
                && board.description.as_deref() == Some("Planning whiteboard")
                && board.width == 1920 && board.height == 1080)) => {
            plan.board.id = board.id;
        }
        _ => return Err(diesel::result::Error::RollbackTransaction),
    }
    let mut inserted_rows = seed_board(conn, &plan)?;
    if existing.is_empty() && inserted_rows == 0 {
        return Err(diesel::result::Error::RollbackTransaction);
    }
    use crate::{canvas_elements as e, canvas_versions as v};
    let initialized = v::table.filter(v::canvas_id.eq(plan.board.id))
        .filter(v::id.eq(plan.version.id)).count().get_result::<i64>(conn)? > 0;
    let mut has_editor = false;
    if !initialized {
        // Do not mix fixture elements with an existing drawing or snapshot.
        if e::table.filter(e::canvas_id.eq(plan.board.id)).count().get_result::<i64>(conn)? > 0
            || v::table.filter(v::canvas_id.eq(plan.board.id)).count().get_result::<i64>(conn)? > 0 {
            return Err(diesel::result::Error::RollbackTransaction);
        }
        for element in &plan.elements {
            if seed_element(conn, &plan, element)? != 1 {
                return Err(diesel::result::Error::RollbackTransaction);
            }
            inserted_rows += 1;
        }
        if seed_version(conn, &plan)? != 1 || seed_comment(conn, &plan)? != 1 {
            return Err(diesel::result::Error::RollbackTransaction);
        }
        inserted_rows += 2;
        if members.editor {
            if seed_collaborator(conn, &plan)? != 1 {
                return Err(diesel::result::Error::RollbackTransaction);
            }
            inserted_rows += 1;
            has_editor = true;
        }
    }
    if initialized {
        use crate::canvas_collaborators as cc;
        has_editor = cc::table.filter(cc::canvas_id.eq(plan.board.id))
            .filter(cc::id.eq(plan.collaborator.id))
            .filter(cc::user_id.eq(plan.collaborator.user_id))
            .count().get_result::<i64>(conn)? > 0;
    }
    let rows = plan.rows().into_iter()
        .filter(|(table, _)| *table != "canvas_collaborators" || has_editor)
        .map(|(table, id)| FixtureRow { table, id }).collect();
    Ok(FixtureSummary { board_id: plan.board.id, rows, inserted_rows })
}

/// Alias kept for callers following the common `seed_sample_fixture` name.
pub fn seed_sample_fixture(
    conn: &mut PgConnection,
    scope: &FixtureScope,
) -> Result<FixtureSummary, String> {
    seed_canvas_fixture(conn, scope)
}

fn seed_board(conn: &mut PgConnection, plan: &FixturePlan) -> QueryResult<usize> {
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
}

fn seed_element(
    conn: &mut PgConnection,
    plan: &FixturePlan,
    element: &super::FixtureElement,
) -> QueryResult<usize> {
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
}

fn seed_version(conn: &mut PgConnection, plan: &FixturePlan) -> QueryResult<usize> {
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
}

fn seed_comment(conn: &mut PgConnection, plan: &FixturePlan) -> QueryResult<usize> {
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
}

fn seed_collaborator(conn: &mut PgConnection, plan: &FixturePlan) -> QueryResult<usize> {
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
}
