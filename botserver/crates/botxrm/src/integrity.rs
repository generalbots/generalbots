//! #3343 — pipeline/portfolio integrity endpoints.
//!
//! `GET /api/xrm/integrity` audits the branch catalogue, pipeline stages and
//! every portfolio record that carries a pipeline/stage reference.
//! `POST /api/xrm/integrity/repair` applies the deterministic repairs (default
//! pipeline, entity type, stage keys, record references) and reports what was
//! changed, what was left for an operator and what still needs attention.
//! Both endpoints are admin-only; a repair never deletes a record.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

use crate::integrity_audit::audit;
use crate::integrity_repair::repair;
use crate::integrity_rules::{
    CategoryRecord, IntegrityIssue, PipelineRecord, PortfolioRecord, PortfolioTable, RepairPlan,
    Snapshot, StageRecord,
};
use crate::schema::{
    xrm_accounts, xrm_categories, xrm_contacts, xrm_pipeline_stages, xrm_pipelines,
};
use crate::CrateState;

#[derive(Debug, Serialize)]
pub struct IntegrityReport {
    pub branch_id: Uuid,
    pub pipelines: usize,
    pub stages: usize,
    pub portfolios: usize,
    pub issues: Vec<IntegrityIssue>,
}

#[derive(Debug, Serialize)]
pub struct RepairReport {
    pub branch_id: Uuid,
    pub repaired: usize,
    pub skipped: usize,
    pub actions: Vec<IntegrityIssue>,
    pub remaining: Vec<IntegrityIssue>,
}

fn db_err<E: std::fmt::Display>(error: E) -> (StatusCode, String) {
    log::error!("[xrm-integrity] database error: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Integrity check failed".to_string(),
    )
}

fn load_snapshot(conn: &mut PgConnection, branch_id: Uuid) -> QueryResult<Snapshot> {
    let categories = xrm_categories::table
        .filter(
            xrm_categories::branch_id
                .eq(branch_id)
                .or(xrm_categories::branch_id.eq(Uuid::nil())),
        )
        .select((
            xrm_categories::id,
            xrm_categories::slug,
            xrm_categories::applies_to,
            xrm_categories::default_pipeline_id,
            xrm_categories::is_active,
        ))
        .load::<(Uuid, String, String, Option<Uuid>, bool)>(conn)?
        .into_iter()
        .map(
            |(id, slug, applies_to, default_pipeline_id, is_active)| CategoryRecord {
                id,
                slug,
                applies_to,
                default_pipeline_id,
                is_active,
            },
        )
        .collect();

    let pipelines = xrm_pipelines::table
        .filter(
            xrm_pipelines::branch_id
                .eq(branch_id)
                .or(xrm_pipelines::branch_id.eq(Uuid::nil())),
        )
        .select((
            xrm_pipelines::id,
            xrm_pipelines::category_slug,
            xrm_pipelines::entity_type,
            xrm_pipelines::is_default,
        ))
        .load::<(Uuid, String, String, bool)>(conn)?
        .into_iter()
        .map(
            |(id, category_slug, entity_type, is_default)| PipelineRecord {
                id,
                category_slug,
                entity_type,
                is_default,
            },
        )
        .collect();

    let stages = xrm_pipeline_stages::table
        .filter(
            xrm_pipeline_stages::branch_id
                .eq(branch_id)
                .or(xrm_pipeline_stages::branch_id.eq(Uuid::nil())),
        )
        .select((
            xrm_pipeline_stages::id,
            xrm_pipeline_stages::pipeline_id,
            xrm_pipeline_stages::name,
            xrm_pipeline_stages::key,
            xrm_pipeline_stages::stage_order,
            xrm_pipeline_stages::probability,
        ))
        .load::<(Uuid, Option<Uuid>, String, Option<String>, i32, i32)>(conn)?
        .into_iter()
        .map(
            |(id, pipeline_id, name, key, stage_order, probability)| StageRecord {
                id,
                pipeline_id,
                name,
                key,
                stage_order,
                probability,
            },
        )
        .collect();

    let account_rows = xrm_accounts::table
        .filter(xrm_accounts::branch_id.eq(branch_id))
        .filter(
            xrm_accounts::category_slug
                .is_not_null()
                .or(xrm_accounts::custom_fields.is_not_null()),
        )
        .select((
            xrm_accounts::id,
            xrm_accounts::category_slug,
            xrm_accounts::custom_fields,
        ))
        .load::<(Uuid, Option<String>, Option<Value>)>(conn)?;
    let contact_rows = xrm_contacts::table
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .filter(
            xrm_contacts::category_slug
                .is_not_null()
                .or(xrm_contacts::custom_fields.is_not_null()),
        )
        .select((
            xrm_contacts::id,
            xrm_contacts::category_slug,
            xrm_contacts::custom_fields,
        ))
        .load::<(Uuid, Option<String>, Option<Value>)>(conn)?;

    let mut portfolios = Vec::with_capacity(account_rows.len() + contact_rows.len());
    for (id, category_slug, custom_fields) in account_rows {
        portfolios.push(PortfolioRecord {
            id,
            table: PortfolioTable::Account,
            category_slug,
            custom_fields,
        });
    }
    for (id, category_slug, custom_fields) in contact_rows {
        portfolios.push(PortfolioRecord {
            id,
            table: PortfolioTable::Contact,
            category_slug,
            custom_fields,
        });
    }

    Ok(Snapshot {
        categories,
        pipelines,
        stages,
        portfolios,
    })
}

fn persist(
    conn: &mut PgConnection,
    branch_id: Uuid,
    before: &Snapshot,
    after: &Snapshot,
) -> QueryResult<()> {
    let now = Utc::now();
    for (old, new) in before.categories.iter().zip(&after.categories) {
        if old.default_pipeline_id != new.default_pipeline_id {
            diesel::update(xrm_categories::table.filter(xrm_categories::id.eq(new.id)))
                .set((
                    xrm_categories::default_pipeline_id.eq(new.default_pipeline_id),
                    xrm_categories::updated_at.eq(now),
                ))
                .execute(conn)?;
        }
    }
    for (old, new) in before.pipelines.iter().zip(&after.pipelines) {
        if old.entity_type != new.entity_type {
            diesel::update(xrm_pipelines::table.filter(xrm_pipelines::id.eq(new.id)))
                .set((
                    xrm_pipelines::entity_type.eq(new.entity_type.clone()),
                    xrm_pipelines::updated_at.eq(now),
                ))
                .execute(conn)?;
        }
    }
    for (old, new) in before.stages.iter().zip(&after.stages) {
        if old.key != new.key || old.name != new.name || old.probability != new.probability {
            diesel::update(xrm_pipeline_stages::table.filter(xrm_pipeline_stages::id.eq(new.id)))
                .set((
                    xrm_pipeline_stages::key.eq(new.key.clone()),
                    xrm_pipeline_stages::name.eq(new.name.clone()),
                    xrm_pipeline_stages::probability.eq(new.probability),
                ))
                .execute(conn)?;
        }
    }
    for (old, new) in before.portfolios.iter().zip(&after.portfolios) {
        if old.category_slug == new.category_slug && old.custom_fields == new.custom_fields {
            continue;
        }
        match new.table {
            PortfolioTable::Account => {
                diesel::update(
                    xrm_accounts::table
                        .filter(xrm_accounts::id.eq(new.id))
                        .filter(xrm_accounts::branch_id.eq(branch_id)),
                )
                .set((
                    xrm_accounts::category_slug.eq(new.category_slug.clone()),
                    xrm_accounts::custom_fields.eq(new.custom_fields.clone()),
                    xrm_accounts::updated_at.eq(now),
                ))
                .execute(conn)?;
            }
            PortfolioTable::Contact => {
                diesel::update(
                    xrm_contacts::table
                        .filter(xrm_contacts::id.eq(new.id))
                        .filter(xrm_contacts::branch_id.eq(branch_id)),
                )
                .set((
                    xrm_contacts::category_slug.eq(new.category_slug.clone()),
                    xrm_contacts::custom_fields.eq(new.custom_fields.clone()),
                    xrm_contacts::updated_at.eq(now),
                ))
                .execute(conn)?;
            }
        }
    }
    Ok(())
}

fn branch_id(state: &CrateState, headers: &HeaderMap, conn: &mut PgConnection) -> Uuid {
    crate::scope::branch_from_jwt(headers, conn).unwrap_or_else(|| state.get_bot_context())
}

/// `GET /api/xrm/integrity` — read-only audit of the caller's branch.
pub async fn get_integrity(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<IntegrityReport>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    crate::authz::require_admin(&mut conn, &headers)?;
    let branch = branch_id(&state, &headers, &mut conn);
    let snapshot = load_snapshot(&mut conn, branch).map_err(db_err)?;
    Ok(Json(IntegrityReport {
        branch_id: branch,
        pipelines: snapshot.pipelines.len(),
        stages: snapshot.stages.len(),
        portfolios: snapshot.portfolios.len(),
        issues: audit(&snapshot),
    }))
}

/// `POST /api/xrm/integrity/repair` — apply deterministic repairs.
pub async fn repair_integrity(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<RepairReport>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    crate::authz::require_admin(&mut conn, &headers)?;
    let branch = branch_id(&state, &headers, &mut conn);
    let before = load_snapshot(&mut conn, branch).map_err(db_err)?;
    let mut after = before.clone();
    let RepairPlan { actions, skipped } = repair(&mut after);
    persist(&mut conn, branch, &before, &after).map_err(db_err)?;
    let remaining = audit(&after);
    Ok(Json(RepairReport {
        branch_id: branch,
        repaired: actions.len(),
        skipped: skipped.len(),
        actions,
        remaining,
    }))
}
