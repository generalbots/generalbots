//! Objective writes (#3221).
//!
//! Split out of `list_objectives.rs` when the audit trail was wired: every
//! create/update/delete now writes its `okr_activity_log` row inside the same
//! transaction, and a re-parent is recorded twice — once as an objective
//! update and once as `alignment_changed` — so a reader can tell an alignment
//! edge move apart from a title/progress edit.

use super::activity::{
    insert_activity, objective_activity_value, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::hierarchy::{validate_level_units, HierarchyTarget};
use super::*;
use axum::body::Bytes;
use axum::http::{header, HeaderMap};

/// #2032 — the New Objective fragment is a plain HTMX form, so the browser
/// sends `application/x-www-form-urlencoded` while the JS path sends JSON.
/// Accept both instead of rejecting one with 415. Blank form fields are dropped
/// so an empty `<input type="date">` does not fail `NaiveDate`.
fn decode_create_request(
    headers: &HeaderMap,
    body: &Bytes,
) -> Result<CreateObjectiveRequest, GoalsError> {
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_ascii_lowercase().contains("json"))
        .unwrap_or(false);

    if is_json {
        return serde_json::from_slice(body)
            .map_err(|error| GoalsError::Validation(format!("invalid JSON body: {error}")));
    }

    let pairs: Vec<(String, String)> = serde_urlencoded::from_bytes(body)
        .map_err(|error| GoalsError::Validation(format!("invalid form body: {error}")))?;
    let mut map = serde_json::Map::new();
    for (key, value) in pairs {
        if value.trim().is_empty() {
            continue;
        }
        map.insert(key, serde_json::Value::String(value));
    }
    serde_json::from_value(serde_json::Value::Object(map))
        .map_err(|error| GoalsError::Validation(format!("invalid objective: {error}")))
}

pub async fn create_objective(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Objective>, GoalsError> {
    let req = decode_create_request(&headers, &body)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);
    let owner_id = req.owner_id.unwrap_or(actor_id);
    let owner_name = Some(user.username.clone());
    let now = Utc::now();

    let tags: Vec<Option<String>> = match req.tags {
        Some(tags) => tags.into_iter().map(Some).collect(),
        None => Vec::new(),
    };

    // #3251 — the level defaults to `individual`; the unit columns must agree
    // with it (a company objective owns no unit, a team objective names both
    // its department and its team).
    let level = match req.level.as_deref() {
        Some(value) => HierarchyLevel::parse(value)?,
        None => HierarchyLevel::Individual,
    };
    let objective_id = Uuid::new_v4();
    validate_level_units(level, req.department_id, req.team_id, Some(objective_id))?;
    let department_id = req.department_id;
    let team_id = req.team_id;

    let bot_id = bot_for_branch(&pool, branch_id);
    let weight = match req.weight {
        Some(weight) if weight > 0.0 => {
            BigDecimal::try_from(f64::from(weight)).unwrap_or_else(|_| BigDecimal::from(1))
        }
        Some(_) => {
            return Err(GoalsError::Validation(
                "objective weight must be greater than zero".to_string(),
            ))
        }
        None => BigDecimal::from(1),
    };
    let new_objective = ObjectiveRecord {
        id: objective_id,
        org_id,
        bot_id,
        owner_id,
        parent_id: req.parent_id,
        title: req.title.clone(),
        description: req.description.clone(),
        period: req.period.clone(),
        period_start: req.period_start,
        period_end: req.period_end,
        status: "draft".to_string(),
        progress: BigDecimal::from(0),
        visibility: req
            .visibility
            .as_ref()
            .map(|v| v.to_str())
            .unwrap_or("team")
            .to_string(),
        weight,
        tags,
        created_at: now,
        updated_at: now,
        branch_id,
        archived_at: None,
        level: level.as_str().to_string(),
        department_id: req.department_id,
        team_id: req.team_id,
    };

    let record = new_objective.clone();
    let child = HierarchyTarget::new(
        objective_id,
        level,
        req.department_id,
        req.team_id,
        owner_id,
    );
    let parent_id = new_objective.parent_id;

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        // #3251 — the unit a department/team objective names must exist in this
        // workspace and the caller must be the company admin or a lead of that
        // unit's subtree. A refusal is typed; nothing is silently reassigned.
        let scope = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            actor_id,
            &viewer_ids,
            is_admin,
        )?;
        super::org_unit_rules::validate_unit_references(&scope.index, department_id, team_id)?;
        super::org_unit_rules::can_create_objective(&scope, level, department_id, team_id)?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            // A parent outside this org/branch, or one that would close an
            // alignment cycle (A → B → A), is rejected before the row exists;
            // #3251 also refuses an illegal cross-level/cross-unit edge.
            if let Some(parent_id) = parent_id {
                ensure_parent_assignment(conn, parent_id, org_id, branch_id, &child)?;
            }
            diesel::insert_into(okr_objectives::table)
                .values(&new_objective)
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, bot_id, branch_id, actor_id),
                    OkrActivityType::ObjectiveCreated,
                )
                .objective(new_objective.id)
                .new_value(objective_activity_value(&new_objective))
                .metadata(serde_json::json!({ "title": new_objective.title })),
            )?;
            Ok(())
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Created objective: {} ({})", record.title, record.id);
    let mut obj = record_to_objective(record);
    obj.owner_name = owner_name;
    Ok(Json(obj))
}
