use super::period_resolve::PeriodResolver;
use super::*;
use crate::schema::users;
use std::collections::HashMap;

/// Upper bound for one page of objectives. The score view is one batched read
/// per page, so the page itself has to be bounded (#3248).
const MAX_LISTED_OBJECTIVES: i64 = 200;

pub async fn list_objectives(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<ListObjectivesQuery>,
) -> Result<Json<Vec<Objective>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    // #3037 — `private` objectives must stay visible only to their owner.
    // The list used to be org/branch scoped only, so any colleague could read
    // another user's private objective. The same helper feeds the goal picker
    // (#3218), so both surfaces agree on who counts as "mine".
    let viewer_ids = viewer_ids(&pool, &user);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    // #3249 — the default list is the live set; `include_archived=true` widens
    // it and `archived_only=true` is the Archived view.
    let scope = ListScope::from_query(
        query.include_archived.unwrap_or(false),
        query.archived_only.unwrap_or(false),
    );
    // #3251 — the level filter is parsed strictly before the query runs, so a
    // label the hierarchy does not know (`division`) is a typed 422 instead of
    // an empty page.
    let level = match query
        .level
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("all"))
    {
        Some(value) => Some(HierarchyLevel::parse(value)?),
        None => None,
    };

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;

        // #3250 — a filter of `current` (or a registered key) resolves through
        // the same resolver the dashboard and the export use, so every surface
        // agrees on which period today is in. One clock date is used for the
        // resolver and every effective grade on this read.
        let now = Utc::now();
        let today = now.date_naive();
        let period_filter = match query
            .period
            .as_deref()
            .map(str::trim)
            .filter(|period| !period.is_empty() && !period.eq_ignore_ascii_case("all"))
        {
            Some(period) => {
                let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, now)?;
                Some(
                    resolver
                        .resolve_key(period)
                        .unwrap_or_else(|| period.to_string()),
                )
            }
            None => None,
        };

        let mut db_query = okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .into_boxed();

        // #3251 — unit-aware visibility. The SQL predicate narrows the page;
        // the pure rule is re-applied to the loaded rows below. An admin sees
        // everything, an owner always sees their own objective, `organization`
        // is the whole workspace, `team` is the members of the objective's unit
        // subtree, and a unit-less team objective keeps the legacy
        // branch-readable rule.
        let actor = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            viewer_id,
            &viewer_ids,
            is_admin,
        )?;
        if is_admin {
            // #3037 — admin oversight never widens a private objective: an
            // admin sees every non-private row plus only their own private ones.
            db_query = db_query.filter(
                okr_objectives::owner_id
                    .eq_any(viewer_ids.clone())
                    .or(okr_objectives::visibility.not_ilike("private")),
            );
        } else {
            let allowed = actor.readable_units();
            db_query = db_query.filter(
                okr_objectives::owner_id
                    .eq_any(viewer_ids.clone())
                    .or(okr_objectives::visibility.eq("organization"))
                    .or(okr_objectives::visibility
                        .not_ilike("private")
                        .and(okr_objectives::visibility.ne("organization"))
                        .and(
                            okr_objectives::department_id
                                .is_null()
                                .and(okr_objectives::team_id.is_null())
                                .or(okr_objectives::team_id.eq_any(allowed.clone()))
                                .or(okr_objectives::team_id
                                    .is_null()
                                    .and(okr_objectives::department_id.eq_any(allowed))),
                        )),
            );
        }

        if let Some(owner_id) = query.owner_id {
            db_query = db_query.filter(okr_objectives::owner_id.eq(owner_id));
        }
        // The status filter is applied after the effective grade is derived
        // below: the stored label can differ from today's pace-derived badge.
        if let Some(period) = period_filter {
            // #2032 — the sidebar speaks `q2-2026` while older rows stored a
            // bare `Q2`. Match the canonical form first and fall back to the
            // legacy spelling so neither a new row nor an old one disappears
            // from the list.
            db_query = match legacy_period_alias(&period) {
                Some(legacy) => db_query.filter(
                    okr_objectives::period
                        .eq(period.clone())
                        .or(okr_objectives::period.eq(legacy)),
                ),
                None => db_query.filter(okr_objectives::period.eq(period)),
            };
        }
        if let Some(parent_id) = query.parent_id {
            db_query = db_query.filter(okr_objectives::parent_id.eq(parent_id));
        }
        // #3251 — level and unit filters. They narrow one page like every other
        // filter; the tree keeps its own bound.
        if let Some(level) = level {
            db_query = db_query.filter(okr_objectives::level.eq(level.as_str()));
        }
        if let Some(department_id) = query.department_id {
            db_query = db_query.filter(okr_objectives::department_id.eq(department_id));
        }
        if let Some(team_id) = query.team_id {
            db_query = db_query.filter(okr_objectives::team_id.eq(team_id));
        }
        // #3249 — archived rows leave the active list and can be read back.
        match scope {
            ListScope::Active => db_query = db_query.filter(okr_objectives::archived_at.is_null()),
            ListScope::Archived => {
                db_query = db_query.filter(okr_objectives::archived_at.is_not_null())
            }
            ListScope::All => {}
        }

        db_query = db_query.order(okr_objectives::created_at.desc());

        let records = db_query
            .load::<ObjectiveRecord>(&mut conn)
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        // #3249 — the SQL narrows the candidate set; this is the final gate, so
        // an archived row can never leak into the active views even if the
        // filter above is ever changed. #3251 re-applies the unit visibility
        // rule for the same reason.
        let records: Vec<ObjectiveRecord> = records
            .into_iter()
            .filter(|record| scope.contains(record.archived_at))
            .filter(|record| {
                objective_visible_in_scope(
                    &actor,
                    &record.visibility,
                    record.owner_id,
                    record.department_id,
                    record.team_id,
                    &viewer_ids,
                )
            })
            .collect();
        // #4219 — derive the effective grade for the whole matching set before
        // filtering by status and paginating. The list, the dashboard tiles and
        // the drill-down all agree because they share one clock date and the
        // same `grade_view` rules.
        let views = grade_views_for(&mut conn, org_id, branch_id, &records, today)?;
        let records: Vec<ObjectiveRecord> = records
            .into_iter()
            .filter(|record| match query.status.as_deref() {
                Some(filter) => {
                    let effective = views
                        .get(&record.id)
                        .map(|view| view.status)
                        .unwrap_or_else(|| ObjectiveStatus::from_label(&record.status));
                    status_filter_matches(effective, filter)
                }
                None => true,
            })
            .collect();
        // Pagination is applied to the already-filtered effective set, not to
        // the raw table order.
        let limit = query
            .limit
            .unwrap_or(MAX_LISTED_OBJECTIVES)
            .clamp(1, MAX_LISTED_OBJECTIVES);
        let offset = query.offset.unwrap_or(0).max(0);
        let records: Vec<ObjectiveRecord> = records
            .into_iter()
            .skip(usize::try_from(offset).unwrap_or(usize::MAX))
            .take(usize::try_from(limit).unwrap_or(MAX_LISTED_OBJECTIVES as usize))
            .collect();
        // #3037/#3248 — owner names are resolved for the returned page in one
        // batched query.
        let owner_names = owner_names(&mut conn, &records)?;
        Ok::<_, GoalsError>((records, owner_names, views))
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    let (records, owner_names, views) = result;
    let objectives: Vec<Objective> = records
        .into_iter()
        .map(|record| {
            let owner_id = record.owner_id;
            let mut obj = record_to_objective(record);
            obj.owner_name = owner_names.get(&owner_id).cloned();
            let id = obj.id;
            if let Some(view) = views.get(&id) {
                obj.score = view.score;
                obj.progress = view.score * 100.0;
                obj.status = view.status;
                obj.score_source = view.score_source;
                obj.status_source = view.status_source;
                obj.pace = view.pace;
                obj.grade = view.grade;
            }
            obj
        })
        .collect();
    Ok(Json(objectives))
}

/// Owner display names for a page of objectives, in one query.
fn owner_names(
    conn: &mut PgConnection,
    records: &[ObjectiveRecord],
) -> Result<HashMap<Uuid, String>, GoalsError> {
    let mut ids: Vec<Uuid> = records.iter().map(|record| record.owner_id).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = users::table
        .filter(users::id.eq_any(ids))
        .select((users::id, users::username, users::email))
        .load::<(Uuid, String, String)>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|(id, username, email)| {
            let name = if username.trim().is_empty() {
                email
            } else {
                username
            };
            (id, name)
        })
        .collect())
}

/// #2032 — `q2-2026` has a legacy twin (`Q2`) written before the year became
/// part of the period. Returns the legacy spelling so the list (and the export
/// filter, #3255) can match either.
pub(crate) fn legacy_period_alias(period: &str) -> Option<String> {
    let (head, _year) = period.split_once('-')?;
    let alias = match head.to_ascii_lowercase().as_str() {
        "q1" => "Q1",
        "q2" => "Q2",
        "q3" => "Q3",
        "q4" => "Q4",
        "h1" => "H1",
        "h2" => "H2",
        "annual" => "annual",
        _ => return None,
    };
    Some(alias.to_string())
}

/// `GET /api/goals/objectives/:id` — the objective plus its latest audit
/// entries (#3221). The feed is org/branch scoped like every other goals read,
/// and a private objective stays visible only to its owner (#3037).
pub async fn get_objective(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
) -> Result<Json<WithActivity<Objective>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();

    let (record, recent_activity, view) = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        if !super::target_visible(
            &mut conn,
            super::ActivityTarget::Objective(objective_id),
            org_id,
            branch_id,
            viewer_id,
            is_admin,
        )? {
            return Err(GoalsError::NotFound("Objective not found".to_string()));
        }
        let record = okr_objectives::table
            .find(objective_id)
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .first::<ObjectiveRecord>(&mut conn)
            .optional()
            .map_err(|e| GoalsError::Database(e.to_string()))?
            .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;
        let activity =
            load_recent_activity(&mut conn, org_id, branch_id, Some(objective_id), None)?;
        // One objective: the same bounded batched read the list uses.
        let mut views = grade_views_for(
            &mut conn,
            org_id,
            branch_id,
            std::slice::from_ref(&record),
            Utc::now().date_naive(),
        )?;
        let view = views.remove(&objective_id);
        Ok::<_, GoalsError>((record, activity, view))
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    let mut objective = record_to_objective(record);
    if let Some(view) = view {
        objective.score = view.score;
        objective.progress = view.score * 100.0;
        objective.status = view.status;
        objective.score_source = view.score_source;
        objective.status_source = view.status_source;
        objective.pace = view.pace;
        objective.grade = view.grade;
    }
    Ok(Json(WithActivity {
        entity: objective,
        recent_activity,
    }))
}
