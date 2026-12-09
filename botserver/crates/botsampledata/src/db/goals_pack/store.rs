//! Diesel writers for the clothing-retailer pack (#3229).
//!
//! Every writer probes the natural key first, so the pack is idempotent per
//! branch: units by slug, objectives by title, key results by (objective, title),
//! templates by name and the season period by its key.
//!
//! Tables that `botschema` models (`okr_objectives`, `okr_key_results`,
//! `okr_templates`, `okr_org_units`, `okr_org_unit_members`) are written through
//! raw `sql_query` only where a multi-row guard needs it; every column name is
//! the one `botschema/src/goals.rs` declares. `okr_periods` is the exception: it
//! has no Diesel model by design — the goals crate reads and writes it with raw
//! SQL for the same #1497 reason (`botanalytics/src/goals/period_store.rs:4-7`),
//! so this module follows that pattern and its columns come from the owning
//! migration (`6.9.26-okr-periods/up.sql`).

use chrono::NaiveDate;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Array, Date, Double, Jsonb, Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

use super::{
    clothing_retailer_pack, template_skeleton_json, GoalPack, PackKeyResult, PackObjective,
    PackUnit, SeasonWindow,
};
use crate::db::Scopes;

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

pub(crate) fn lookup_unit(units: &[(String, Uuid)], slug: &str) -> Result<Uuid, String> {
    units
        .iter()
        .find(|(candidate, _)| candidate == slug)
        .map(|(_, id)| *id)
        .ok_or_else(|| format!("unit {slug} missing from the pack tree"))
}

/// The alignment parent: written earlier in this run, or already stored by a
/// previous run (a partially seeded branch).
pub(crate) fn resolve_parent(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    written: &[(String, Uuid)],
    title: &str,
) -> Result<Uuid, String> {
    if let Some((_, id)) = written.iter().find(|(candidate, _)| candidate == title) {
        return Ok(*id);
    }
    lookup_objective_stored(conn, s, title)?
        .ok_or_else(|| format!("parent objective {title} is written after its child"))
}

pub(crate) fn unit_id(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    slug: &str,
) -> Result<Option<Uuid>, String> {
    sql_query("SELECT id FROM okr_org_units WHERE branch_id = $1 AND slug = $2 LIMIT 1")
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Text, _>(slug)
        .get_result::<IdRow>(conn)
        .optional()
        .map(|row| row.map(|row| row.id))
        .map_err(|error| format!("okr_org_units lookup failed: {error}"))
}

/// A company root already exists in the branch (a human may have created one),
/// so the pack reuses it instead of violating the one-root-per-branch index.
pub(crate) fn company_root_id(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Option<Uuid>, String> {
    sql_query("SELECT id FROM okr_org_units WHERE branch_id = $1 AND kind = 'company' LIMIT 1")
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<IdRow>(conn)
        .optional()
        .map(|row| row.map(|row| row.id))
        .map_err(|error| format!("company root lookup failed: {error}"))
}

pub(crate) fn ensure_unit(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    parent_id: Option<Uuid>,
    unit: &PackUnit,
) -> Result<Uuid, String> {
    if unit.kind == "company" {
        if let Some(existing) = company_root_id(conn, s.branch_id)? {
            return Ok(existing);
        }
    }
    if let Some(existing) = unit_id(conn, s.branch_id, &unit.slug)? {
        return Ok(existing);
    }
    sql_query(
        "INSERT INTO okr_org_units (id, org_id, branch_id, parent_id, kind, name, slug, \
                                    created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), NOW())",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Nullable<SqlUuid>, _>(parent_id)
    .bind::<Text, _>(&unit.kind)
    .bind::<Text, _>(&unit.name)
    .bind::<Text, _>(&unit.slug)
    .execute(conn)
    .map_err(|error| format!("unit {} insert failed: {error}", unit.slug))?;
    match unit_id(conn, s.branch_id, &unit.slug)? {
        Some(id) => Ok(id),
        None => Err(format!("unit {} vanished after insert", unit.slug)),
    }
}

/// The demo account leads every pack unit, so a non-admin demo session still
/// sees and edits the department/team objectives (the same subtree rule the
/// unit RBAC uses).
pub(crate) fn ensure_lead(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    unit_id: Uuid,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO okr_org_unit_members (id, org_id, branch_id, unit_id, user_id, role, \
                                           created_at, updated_at) \
         SELECT $1, $2, $3, $4, $5, 'lead', NOW(), NOW() \
         WHERE NOT EXISTS (SELECT 1 FROM okr_org_unit_members \
                            WHERE unit_id = $4 AND user_id = $5)",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<SqlUuid, _>(unit_id)
    .bind::<SqlUuid, _>(s.user_id)
    .execute(conn)
    .map_err(|error| format!("unit membership insert failed: {error}"))?;
    Ok(())
}

/// A registered custom period so the picker offers the season and the pack's
/// `period` resolves through the same resolver the list and dashboard use.
pub(crate) fn ensure_season_period(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    season: &SeasonWindow,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO okr_periods (id, org_id, branch_id, period_key, label, source, rule, \
                                  start_date, end_date, timezone, created_by, created_at, \
                                  updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'custom', NULL, $6, $7, 'UTC', $8, NOW(), NOW()) \
         ON CONFLICT (org_id, branch_id, period_key) DO NOTHING",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>(&season.key)
    .bind::<Text, _>(&season.label)
    .bind::<Date, _>(season.start)
    .bind::<Date, _>(season.end)
    .bind::<Nullable<SqlUuid>, _>(Some(s.user_id))
    .execute(conn)
    .map_err(|error| format!("season period insert failed: {error}"))?;
    Ok(())
}

pub(crate) fn pack_titles() -> Vec<String> {
    clothing_retailer_pack()
        .objectives
        .iter()
        .map(|objective| objective.title.clone())
        .collect()
}

pub(crate) fn objective_titles(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
) -> Result<Vec<String>, String> {
    #[derive(diesel::QueryableByName)]
    struct TitleRow {
        #[diesel(sql_type = Text)]
        title: String,
    }
    sql_query(
        "SELECT title FROM okr_objectives \
          WHERE org_id = $1 AND branch_id = $2 AND archived_at IS NULL AND title = ANY($3)",
    )
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Array<Text>, _>(pack_titles())
    .load::<TitleRow>(conn)
    .map(|rows| rows.into_iter().map(|row| row.title).collect())
    .map_err(|error| format!("objective title probe failed: {error}"))
}

pub(crate) fn lookup_objective_stored(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    title: &str,
) -> Result<Option<Uuid>, String> {
    sql_query(
        "SELECT id FROM okr_objectives \
          WHERE org_id = $1 AND branch_id = $2 AND title = $3 AND archived_at IS NULL LIMIT 1",
    )
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>(title)
    .get_result::<IdRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.id))
    .map_err(|error| format!("objective lookup failed: {error}"))
}

pub(crate) fn insert_objective(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    objective: &PackObjective,
    department_id: Option<Uuid>,
    team_id: Option<Uuid>,
    parent_id: Option<Uuid>,
    season: &SeasonWindow,
) -> Result<Uuid, String> {
    let id = Uuid::new_v4();
    let tags: Vec<Option<String>> = objective.tags.iter().map(|tag| Some(tag.clone())).collect();
    sql_query(
        "INSERT INTO okr_objectives (id, org_id, bot_id, owner_id, parent_id, title, \
                                     description, period, period_start, period_end, status, \
                                     progress, visibility, weight, tags, created_at, \
                                     updated_at, branch_id, archived_at, level, department_id, \
                                     team_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'active', 0, $11, 1, $12, \
                 NOW(), NOW(), $13, NULL, $14, $15, $16)",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<SqlUuid, _>(s.user_id)
    .bind::<Nullable<SqlUuid>, _>(parent_id)
    .bind::<Text, _>(&objective.title)
    .bind::<Text, _>(&objective.description)
    .bind::<Text, _>(&season.key)
    .bind::<Date, _>(season.start)
    .bind::<Date, _>(season.end)
    .bind::<Text, _>(&objective.visibility)
    .bind::<Array<Nullable<Text>>, _>(tags)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>(&objective.level)
    .bind::<Nullable<SqlUuid>, _>(department_id)
    .bind::<Nullable<SqlUuid>, _>(team_id)
    .execute(conn)
    .map_err(|error| format!("objective {} insert failed: {error}", objective.title))?;
    Ok(id)
}

pub(crate) fn key_result_titles(
    conn: &mut diesel::PgConnection,
    objective_id: Uuid,
) -> Result<Vec<String>, String> {
    #[derive(diesel::QueryableByName)]
    struct TitleRow {
        #[diesel(sql_type = Text)]
        title: String,
    }
    sql_query("SELECT title FROM okr_key_results WHERE objective_id = $1")
        .bind::<SqlUuid, _>(objective_id)
        .load::<TitleRow>(conn)
        .map(|rows| rows.into_iter().map(|row| row.title).collect())
        .map_err(|error| format!("key result title probe failed: {error}"))
}

pub(crate) fn insert_key_result(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    objective_id: Uuid,
    key_result: &PackKeyResult,
    due_date: NaiveDate,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO okr_key_results (id, org_id, bot_id, objective_id, owner_id, title, \
                                      description, metric_type, start_value, target_value, \
                                      current_value, unit, weight, status, due_date, \
                                      scoring_type, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::numeric, $10::numeric, $11::numeric, \
                 $12, $13::numeric, 'in_progress', $14, $15, NOW(), NOW(), $16)",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<SqlUuid, _>(objective_id)
    .bind::<SqlUuid, _>(s.user_id)
    .bind::<Text, _>(&key_result.title)
    .bind::<Text, _>(&key_result.description)
    .bind::<Text, _>(&key_result.metric_type)
    .bind::<Double, _>(key_result.start_value)
    .bind::<Double, _>(key_result.target_value)
    .bind::<Double, _>(key_result.current_value)
    .bind::<Text, _>(&key_result.unit)
    .bind::<Double, _>(key_result.weight)
    .bind::<Date, _>(due_date)
    .bind::<Text, _>(&key_result.scoring_type)
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|error| format!("key result {} insert failed: {error}", key_result.title))?;
    Ok(())
}

pub(crate) fn template_names(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
) -> Result<Vec<String>, String> {
    #[derive(diesel::QueryableByName)]
    struct NameRow {
        #[diesel(sql_type = Text)]
        name: String,
    }
    let name = clothing_retailer_pack().template.name;
    sql_query("SELECT name FROM okr_templates WHERE org_id = $1 AND branch_id = $2 AND name = $3")
        .bind::<SqlUuid, _>(s.org_id)
        .bind::<SqlUuid, _>(s.branch_id)
        .bind::<Text, _>(name)
        .load::<NameRow>(conn)
        .map(|rows| rows.into_iter().map(|row| row.name).collect())
        .map_err(|error| format!("template name probe failed: {error}"))
}

/// One tenant template (`is_system = false`, owned by the demo account) storing
/// the skeleton exactly as `encode_skeleton` does, so `GET /api/goals/templates`
/// lists it and `POST /api/goals/templates/:id/apply` copies it.
pub(crate) fn insert_template(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    pack: &GoalPack,
) -> Result<(), String> {
    let (objective_template, key_result_templates) = template_skeleton_json(pack);
    sql_query(
        "INSERT INTO okr_templates (id, org_id, bot_id, name, description, category, \
                                    objective_template, key_result_templates, is_system, \
                                    usage_count, created_by, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, false, 0, $9, NOW(), NOW(), $10)",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Text, _>(&pack.template.name)
    .bind::<Text, _>(&pack.template.description)
    .bind::<Text, _>(&pack.template.category)
    .bind::<Jsonb, _>(objective_template)
    .bind::<Jsonb, _>(key_result_templates)
    .bind::<SqlUuid, _>(s.user_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|error| format!("template insert failed: {error}"))?;
    Ok(())
}
