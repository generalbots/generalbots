//! Seeds the clothing-retailer launch pack (#3229) into the sample tenant.
//!
//! Entry point: `db::seed`, the existing `botsampledata::seed_all` path. There
//! is no separate script — an instance that ships the `sampledata` feature gets
//! the pack on the sample tenant only (never a real tenant), and a tenant can
//! opt in by applying the template the pack registers.
//!
//! Everything is guarded by a `WHERE NOT EXISTS`-style probe on the natural key
//! (`okr_org_units.slug`, `okr_objectives.title`, `okr_key_results.title`,
//! `okr_templates.name`, `okr_periods.period_key`), so a second run writes
//! nothing. The pack is validated first (`goals_pack::validate_pack`), which
//! enforces the same level → unit, alignment, key-result and template rules the
//! goals API enforces on user-created objectives.

use super::*;
use chrono::Utc;

use super::goals_pack::{
    clothing_retailer_pack, ensure_lead, ensure_season_period, ensure_unit, insert_key_result,
    insert_objective, insert_template, key_result_titles, lookup_objective_stored, lookup_unit,
    objective_titles, pending_key_results, pending_objectives, pending_template, resolve_parent,
    season_window, template_names, validate_pack, validate_programs,
};

/// The demo pack, scoped to the sample tenant's organization and branch.
pub(super) fn seed_goals_pack(conn: &mut diesel::PgConnection, s: &Scopes) -> Result<(), String> {
    let pack = clothing_retailer_pack();
    validate_pack(&pack).map_err(|error| format!("goals pack refused: {error}"))?;
    validate_programs(&pack).map_err(|error| format!("goals pack AutoTasks refused: {error}"))?;

    let season = season_window(Utc::now().date_naive());
    ensure_season_period(conn, s, &season)?;

    let company_id = ensure_unit(conn, s, None, &pack.company)?;
    ensure_lead(conn, s, company_id)?;
    let mut units: Vec<(String, Uuid)> = vec![(pack.company.slug.clone(), company_id)];
    for department in &pack.departments {
        let id = ensure_unit(conn, s, Some(company_id), department)?;
        ensure_lead(conn, s, id)?;
        units.push((department.slug.clone(), id));
    }
    for team in &pack.teams {
        let parent_slug = team
            .parent
            .as_deref()
            .ok_or_else(|| format!("team {} has no department", team.slug))?;
        let parent_id = lookup_unit(&units, parent_slug)?;
        let id = ensure_unit(conn, s, Some(parent_id), team)?;
        ensure_lead(conn, s, id)?;
        units.push((team.slug.clone(), id));
    }

    let stored_titles = objective_titles(conn, s)?;
    let mut objective_ids: Vec<(String, Uuid)> = Vec::new();
    for objective in pending_objectives(&pack, &stored_titles) {
        let department_id = match objective.department.as_deref() {
            Some(slug) => Some(lookup_unit(&units, slug)?),
            None => None,
        };
        let team_id = match objective.team.as_deref() {
            Some(slug) => Some(lookup_unit(&units, slug)?),
            None => None,
        };
        let parent_id = match objective.parent.as_deref() {
            Some(title) => Some(resolve_parent(conn, s, &objective_ids, title)?),
            None => None,
        };
        let id = insert_objective(
            conn,
            s,
            objective,
            department_id,
            team_id,
            parent_id,
            &season,
        )?;
        objective_ids.push((objective.title.clone(), id));
    }

    // Key results are written for every pack objective, including one that a
    // previous run (or a human) already created: the guard is per title, so a
    // partially seeded tree still converges instead of duplicating rows.
    for objective in &pack.objectives {
        let objective_id = lookup_objective_stored(conn, s, &objective.title)?
            .ok_or_else(|| format!("objective {} missing after seed", objective.title))?;
        let stored_key_results = key_result_titles(conn, objective_id)?;
        let missing = pending_key_results(objective, &stored_key_results);
        if let Some(first) = missing.first() {
            log::info!(
                "botsampledata: goals pack writes {} key result(s) for {} (first: {})",
                missing.len(),
                objective.title,
                first.title
            );
        }
        for key_result in missing {
            insert_key_result(conn, s, objective_id, key_result, season.end)?;
        }
    }

    let stored_templates = template_names(conn, s)?;
    if pending_template(&pack, &stored_templates) {
        insert_template(conn, s, &pack)?;
    }

    log::info!(
        "botsampledata: clothing retailer goal pack seeded ({} objectives, season {})",
        pack.objectives.len(),
        season.key
    );
    Ok(())
}
