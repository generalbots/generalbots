use super::*;

#[derive(QueryableByName)]
struct ViewerIdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct OwnerNameRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

pub async fn list_objectives(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<ListObjectivesQuery>,
) -> Result<Json<Vec<Objective>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    // #3037 — `private` objectives must stay visible only to their owner.
    // The list used to be org/branch scoped only, so any colleague could read
    // another user's private objective.
    let mut viewer_ids = vec![user.user_id];
    // The cloud JWT subject and the `users` primary key are different ids for
    // directory-backed accounts. Include the row resolved from the verified
    // email so an objective owned by that row still counts as "mine".
    if let Some(email) = user.email.as_deref() {
        if let Ok(mut conn) = pool.get() {
            let ids = diesel::sql_query("SELECT id FROM users WHERE lower(email) = lower($1)")
                .bind::<diesel::sql_types::Text, _>(email)
                .load::<ViewerIdRow>(&mut conn)
                .unwrap_or_else(|_| Vec::new())
                .into_iter()
                .map(|row| row.id);
            viewer_ids.extend(ids);
        }
    }

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;

        let mut db_query = okr_objectives::table
            .filter(okr_objectives::org_id.eq(org_id))
            .filter(okr_objectives::branch_id.eq(branch_id))
            .filter(
                okr_objectives::visibility
                    .ne("private")
                    .or(okr_objectives::owner_id.eq_any(viewer_ids)),
            )
            .into_boxed();

        if let Some(owner_id) = query.owner_id {
            db_query = db_query.filter(okr_objectives::owner_id.eq(owner_id));
        }
        if let Some(status) = query.status {
            db_query = db_query.filter(okr_objectives::status.eq(status));
        }
        if let Some(period) = query.period {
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

        db_query = db_query.order(okr_objectives::created_at.desc());

        if let Some(limit) = query.limit {
            db_query = db_query.limit(limit);
        }
        if let Some(offset) = query.offset {
            db_query = db_query.offset(offset);
        }

        let records = db_query
            .load::<ObjectiveRecord>(&mut conn)
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        // #3037 — record_to_objective has no pool access, so every list row
        // came back with owner_name None ("Unassigned"). Resolve it here.
        let mut named = Vec::with_capacity(records.len());
        for record in records {
            let name = diesel::sql_query(
                "SELECT COALESCE(username, email) AS name FROM users WHERE id = $1",
            )
            .bind::<diesel::sql_types::Uuid, _>(record.owner_id)
            .load::<OwnerNameRow>(&mut conn)
            .ok()
            .and_then(|rows| rows.into_iter().next().map(|row| row.name));
            named.push((record, name));
        }
        Ok::<_, GoalsError>(named)
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    let objectives: Vec<Objective> = result
        .into_iter()
        .map(|(record, owner_name)| {
            let mut obj = record_to_objective(record);
            obj.owner_name = owner_name;
            obj
        })
        .collect();
    Ok(Json(objectives))
}
/// #2032 — `q2-2026` has a legacy twin (`Q2`) written before the year became
/// part of the period. Returns the legacy spelling so the list can match
/// either.
fn legacy_period_alias(period: &str) -> Option<String> {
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

    let (record, recent_activity) = tokio::task::spawn_blocking(move || {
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
        let activity = load_recent_activity(&mut conn, org_id, branch_id, Some(objective_id), None)?;
        Ok::<_, GoalsError>((record, activity))
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    Ok(Json(WithActivity {
        entity: record_to_objective(record),
        recent_activity,
    }))
}
