//! HTTP surface of the organization-unit registry (#3251).
//!
//! `GET/POST /api/goals/org-units`, `GET/PUT/DELETE /api/goals/org-units/:id`
//! and the membership routes. Every handler is workspace-scoped through
//! `get_bot_context()`; every refusal is a machine code (`org_unit_invalid`
//! 422, `org_unit_conflict` 409, `org_unit_forbidden` 403, `404` for a unit of
//! another tenant) and never a silent correction.

use super::org_unit_rules::{
    decide_unit_delete, slug_from_name, validate_parent_kind, validate_unit_name,
    validate_unit_slug, would_create_cycle, REASON_CHILD_KIND, REASON_PARENT_MISSING,
    REASON_UNIT_LEAD,
};
use super::org_unit_store::{self, NewOrgUnit};
use super::org_unit_types::{
    CreateOrgUnitRequest, OrgUnit, OrgUnitKind, OrgUnitMember, OrgUnitMemberRole, OrgUnitQuery,
    OrgUnitRecord, SetMemberRequest, UpdateOrgUnitRequest,
};
use super::*;

fn unit_not_found() -> GoalsError {
    GoalsError::NotFound("org_unit_not_found".to_string())
}

fn require_admin(user: &AuthenticatedUser) -> Result<(), GoalsError> {
    if user.is_admin() {
        return Ok(());
    }
    Err(GoalsError::OrgUnitForbidden {
        reason: super::org_unit_rules::REASON_COMPANY_ADMIN,
    })
}

fn scoped_unit(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    unit_id: Uuid,
) -> Result<OrgUnitRecord, GoalsError> {
    org_unit_store::find_unit(conn, org_id, branch_id, unit_id)?.ok_or_else(unit_not_found)
}

/// Resolve and validate the parent of a write. A company owns no parent; both
/// other kinds need a parent of a strictly higher kind in the same workspace.
fn resolved_parent(
    units: &[OrgUnitRecord],
    kind: OrgUnitKind,
    parent_id: Option<Uuid>,
    current: Option<Uuid>,
) -> Result<Option<Uuid>, GoalsError> {
    let index = super::org_unit_rules::OrgUnitIndex::from_units(units)?;
    match kind {
        OrgUnitKind::Company => {
            if parent_id.is_some() {
                return Err(GoalsError::OrgUnitInvalid {
                    reason: super::org_unit_rules::REASON_PARENT_NOT_ALLOWED,
                    field: "parent_id",
                });
            }
            validate_parent_kind(kind, None)?;
            Ok(None)
        }
        _ => {
            let parent_id = parent_id.ok_or(GoalsError::OrgUnitInvalid {
                reason: REASON_PARENT_MISSING,
                field: "parent_id",
            })?;
            let parent = units.iter().find(|unit| unit.id == parent_id).ok_or(
                GoalsError::OrgUnitInvalid {
                    reason: REASON_PARENT_MISSING,
                    field: "parent_id",
                },
            )?;
            let parent_kind = OrgUnitKind::parse(&parent.kind)?;
            validate_parent_kind(kind, Some((parent.id, parent_kind)))?;
            if let Some(unit_id) = current {
                if would_create_cycle(&index, unit_id, parent_id) {
                    return Err(GoalsError::OrgUnitInvalid {
                        reason: super::org_unit_rules::REASON_CYCLE,
                        field: "parent_id",
                    });
                }
            }
            Ok(Some(parent_id))
        }
    }
}

/// Refuse a slug that another unit of the workspace already owns.
fn ensure_slug_free(
    units: &[OrgUnitRecord],
    slug: &str,
    current: Option<Uuid>,
) -> Result<(), GoalsError> {
    if units
        .iter()
        .any(|unit| unit.slug == slug && Some(unit.id) != current)
    {
        return Err(GoalsError::OrgUnitConflict {
            reason: super::org_unit_rules::CODE_SLUG_TAKEN,
            blockers: Vec::new(),
        });
    }
    Ok(())
}

/// Children whose kind would no longer sit below the (new) parent kind.
fn ensure_children_kind(
    units: &[OrgUnitRecord],
    unit_id: Uuid,
    kind: OrgUnitKind,
) -> Result<(), GoalsError> {
    let blockers: Vec<Uuid> = units
        .iter()
        .filter(|unit| unit.parent_id == Some(unit_id))
        .filter(|unit| match OrgUnitKind::parse(&unit.kind) {
            Ok(child) => child.rank() <= kind.rank(),
            Err(_) => true,
        })
        .map(|unit| unit.id)
        .collect();
    if blockers.is_empty() {
        Ok(())
    } else {
        Err(GoalsError::OrgUnitInvalid {
            reason: REASON_CHILD_KIND,
            field: "kind",
        })
    }
}

pub async fn list_org_units(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Query(query): Query<OrgUnitQuery>,
) -> Result<Json<Vec<OrgUnit>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let kind = query.kind()?;
    let rows = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut units = org_unit_store::load_units(&mut conn, org_id, branch_id)?;
        if let Some(kind) = kind {
            units.retain(|unit| unit.kind == kind.as_str());
        }
        if let Some(parent_id) = query.parent_id {
            // A parent outside the workspace simply has no children, but the
            // filter itself must not leak a cross-tenant tree.
            units.retain(|unit| unit.parent_id == Some(parent_id));
        }
        units
            .into_iter()
            .map(OrgUnit::from_record)
            .collect::<Result<Vec<_>, _>>()
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(rows))
}

pub async fn get_org_unit(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(unit_id): Path<Uuid>,
) -> Result<Json<OrgUnit>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let unit = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        scoped_unit(&mut conn, org_id, branch_id, unit_id)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(OrgUnit::from_record(unit)?))
}

pub async fn create_org_unit(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Json(req): Json<CreateOrgUnitRequest>,
) -> Result<Json<OrgUnit>, GoalsError> {
    require_admin(&user)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let unit = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let kind = OrgUnitKind::parse(&req.kind)?;
        let name = validate_unit_name(&req.name)?;
        let slug = match req.slug.as_deref() {
            Some(slug) => validate_unit_slug(slug)?,
            None => validate_unit_slug(&slug_from_name(&name))?,
        };
        let units = org_unit_store::load_units(&mut conn, org_id, branch_id)?;
        if kind == OrgUnitKind::Company
            && units
                .iter()
                .any(|unit| OrgUnitKind::parse(&unit.kind) == Ok(OrgUnitKind::Company))
        {
            return Err(GoalsError::OrgUnitConflict {
                reason: super::org_unit_rules::CODE_COMPANY_EXISTS,
                blockers: Vec::new(),
            });
        }
        ensure_slug_free(&units, &slug, None)?;
        let parent_id = resolved_parent(&units, kind, req.parent_id, None)?;
        let record = org_unit_store::insert_unit(
            &mut conn,
            org_id,
            branch_id,
            &NewOrgUnit {
                id: Uuid::new_v4(),
                parent_id,
                kind,
                name,
                slug,
            },
        )?;
        Ok::<_, GoalsError>(record)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))?
    .map_err(map_unique_violation)?;
    Ok(Json(OrgUnit::from_record(unit)?))
}

pub async fn update_org_unit(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(unit_id): Path<Uuid>,
    Json(req): Json<UpdateOrgUnitRequest>,
) -> Result<Json<OrgUnit>, GoalsError> {
    require_admin(&user)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let unit = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let existing = scoped_unit(&mut conn, org_id, branch_id, unit_id)?;
        let kind = match req.kind.as_deref() {
            Some(kind) => OrgUnitKind::parse(kind)?,
            None => OrgUnitKind::parse(&existing.kind)?,
        };
        let name = match req.name.as_deref() {
            Some(name) => validate_unit_name(name)?,
            None => existing.name.clone(),
        };
        let slug = match req.slug.as_deref() {
            Some(slug) => validate_unit_slug(slug)?,
            None => existing.slug.clone(),
        };
        let units = org_unit_store::load_units(&mut conn, org_id, branch_id)?;
        let parent_candidate = req.parent_id.or(existing.parent_id);
        let parent_id = resolved_parent(&units, kind, parent_candidate, Some(unit_id))?;
        ensure_children_kind(&units, unit_id, kind)?;
        ensure_slug_free(&units, &slug, Some(unit_id))?;
        org_unit_store::update_unit(&mut conn, unit_id, kind, &name, &slug, parent_id)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))?
    .map_err(map_unique_violation)?;
    Ok(Json(OrgUnit::from_record(unit)?))
}

pub async fn delete_org_unit(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(unit_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, GoalsError> {
    require_admin(&user)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        scoped_unit(&mut conn, org_id, branch_id, unit_id)?;
        let children = org_unit_store::child_ids(&mut conn, org_id, branch_id, unit_id)?;
        let objectives =
            org_unit_store::objective_ids_referencing(&mut conn, org_id, branch_id, unit_id)?;
        decide_unit_delete(&children, &objectives)?;
        org_unit_store::delete_unit(&mut conn, org_id, branch_id, unit_id)?;
        Ok::<_, GoalsError>(serde_json::json!({ "success": true }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(
        serde_json::json!({ "success": true, "unit_id": unit_id }),
    ))
}

pub async fn list_org_unit_members(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(unit_id): Path<Uuid>,
) -> Result<Json<Vec<OrgUnitMember>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let members = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        scoped_unit(&mut conn, org_id, branch_id, unit_id)?;
        org_unit_store::list_members(&mut conn, org_id, branch_id, unit_id)?
            .into_iter()
            .map(OrgUnitMember::from_record)
            .collect::<Result<Vec<_>, _>>()
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(members))
}

pub async fn set_org_unit_member(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path((unit_id, user_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<SetMemberRequest>,
) -> Result<Json<OrgUnitMember>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let is_admin = user.is_admin();
    let actor_id = user.user_id;
    let member = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        scoped_unit(&mut conn, org_id, branch_id, unit_id)?;
        let scope = org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            actor_id,
            &viewer_ids,
            is_admin,
        )?;
        if !scope.can_administer_unit(unit_id) {
            return Err(GoalsError::OrgUnitForbidden {
                reason: REASON_UNIT_LEAD,
            });
        }
        let role = OrgUnitMemberRole::parse(&req.role)?;
        let record =
            org_unit_store::upsert_member(&mut conn, org_id, branch_id, unit_id, user_id, role)?;
        OrgUnitMember::from_record(record)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(member))
}

pub async fn remove_org_unit_member(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path((unit_id, user_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let is_admin = user.is_admin();
    let actor_id = user.user_id;
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        scoped_unit(&mut conn, org_id, branch_id, unit_id)?;
        let scope = org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            actor_id,
            &viewer_ids,
            is_admin,
        )?;
        if !scope.can_administer_unit(unit_id) {
            return Err(GoalsError::OrgUnitForbidden {
                reason: REASON_UNIT_LEAD,
            });
        }
        org_unit_store::delete_member(&mut conn, org_id, branch_id, unit_id, user_id)?;
        Ok::<_, GoalsError>(serde_json::json!({ "success": true }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(
        serde_json::json!({ "success": true, "unit_id": unit_id, "user_id": user_id }),
    ))
}

/// Map the database uniqueness indexes to the typed conflicts, so a race after
/// the pre-check still answers `409 slug_taken` / `409 company_root_exists`.
fn map_unique_violation(error: GoalsError) -> GoalsError {
    match error {
        GoalsError::Database(message) if message.contains("okr_org_units_slug_unique") => {
            GoalsError::OrgUnitConflict {
                reason: super::org_unit_rules::CODE_SLUG_TAKEN,
                blockers: Vec::new(),
            }
        }
        GoalsError::Database(message) if message.contains("okr_org_units_company_unique") => {
            GoalsError::OrgUnitConflict {
                reason: super::org_unit_rules::CODE_COMPANY_EXISTS,
                blockers: Vec::new(),
            }
        }
        other => other,
    }
}
