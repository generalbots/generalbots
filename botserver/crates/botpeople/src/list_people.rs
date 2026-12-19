use super::*;

pub async fn list_people(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<axum::response::Response, ApiError> {
    use axum::response::IntoResponse;
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0).max(0);
    let filtered = || {
        let mut q = people::table
            .filter(people::branch_id.eq(branch_id))
            .into_boxed::<diesel::pg::Pg>();
        if let Some(is_active) = query.is_active {
            q = q.filter(people::is_active.eq(is_active));
        }
        if let Some(department) = &query.department {
            q = q.filter(people::department.eq(department.clone()));
        }
        if let Some(manager_id) = query.manager_id {
            q = q.filter(people::manager_id.eq(manager_id));
        }
        // Match multi-part names across fields while binding literal search terms.
        for term in query.search.as_deref().unwrap_or("").split_whitespace().take(12) {
            if let Some(pattern) = directory::like_pattern(term) {
                q = q.filter(
                    people::first_name.ilike(pattern.clone())
                        .or(people::last_name.ilike(pattern.clone()))
                        .or(people::email.ilike(pattern.clone()))
                        .or(people::department.ilike(pattern.clone()))
                        .or(people::job_title.ilike(pattern)),
                );
            }
        }
        q
    };
    let total = filtered().count().get_result::<i64>(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let ordered = if query.recent == Some(true) {
        filtered().order((people::created_at.desc(), people::id.asc()))
    } else {
        filtered().order((people::last_name.asc(), people::first_name.asc(), people::id.asc()))
    };
    let persons = ordered.limit(limit).offset(offset).load::<Person>(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(([("X-Total-Count", total.to_string())], Json(persons)).into_response())
}

pub async fn get_person(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<PersonWithDetails>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;

    let person: Person = scoped_person(id, branch_id)
        .first(&mut conn)
        .map_err(|_| api_error(&locale, StatusCode::NOT_FOUND, "error-person-not-found"))?;

    // Nested resources stay inside the same branch: a manager, report, team or
    // skill from another tenant is never returned (#2138).
    let manager: Option<Person> = person
        .manager_id
        .and_then(|mid| scoped_person(mid, branch_id).first(&mut conn).ok());

    let direct_reports: Vec<Person> = people::table
        .filter(people::branch_id.eq(branch_id))
        .filter(people::manager_id.eq(id))
        .filter(people::is_active.eq(true))
        .order(people::first_name.asc())
        .load(&mut conn)
        .unwrap_or_else(|e| {
            log::warn!("Failed to load direct reports for person {id}: {e}");
            Vec::new()
        });

    let team_ids: Vec<Uuid> = people_team_members::table
        .filter(people_team_members::person_id.eq(id))
        .select(people_team_members::team_id)
        .load(&mut conn)
        .unwrap_or_else(|e| {
            log::warn!("Failed to load team ids for person {id}: {e}");
            Vec::new()
        });

    let teams: Vec<Team> = if team_ids.is_empty() {
        vec![]
    } else {
        people_teams::table
            .filter(people_teams::branch_id.eq(branch_id))
            .filter(people_teams::id.eq_any(&team_ids))
            .load(&mut conn)
            .unwrap_or_else(|e| {
                log::warn!("Failed to load teams for person {id}: {e}");
                Vec::new()
            })
    };

    let skill_ids: Vec<Uuid> = people_person_skills::table
        .filter(people_person_skills::person_id.eq(id))
        .select(people_person_skills::skill_id)
        .load(&mut conn)
        .unwrap_or_else(|e| {
            log::warn!("Failed to load skill ids for person {id}: {e}");
            Vec::new()
        });

    let skills: Vec<Skill> = if skill_ids.is_empty() {
        vec![]
    } else {
        people_skills::table
            .filter(people_skills::branch_id.eq(branch_id))
            .filter(people_skills::id.eq_any(&skill_ids))
            .load(&mut conn)
            .unwrap_or_else(|e| {
                log::warn!("Failed to load skills for person {id}: {e}");
                Vec::new()
            })
    };

    Ok(Json(PersonWithDetails {
        person,
        manager,
        direct_reports,
        teams,
        skills,
    }))
}
pub async fn update_person(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdatePersonRequest>,
) -> Result<Json<Person>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;
    let now = Utc::now();

    let current = scoped_person(id, branch_id).first::<Person>(&mut conn)
        .optional().map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-person-not-found"))?;
    let conflict = || api_error(&locale, StatusCode::CONFLICT, "people-workspace-stale");
    if req.expected_updated_at.is_some_and(|value| value != current.updated_at) {
        return Err(conflict());
    }
    if let Some(manager_id) = req.manager_id {
        let found = scoped_person(manager_id, branch_id).select(people::id)
            .first::<Uuid>(&mut conn).optional()
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if found.is_none() || manager_id == id {
            return Err(api_error(&locale, StatusCode::UNPROCESSABLE_ENTITY, "error-person-not-found"));
        }
    }
    // One conditional write prevents partial edits if a field fails validation.
    let person = diesel::update(scoped_person(id, branch_id)
        .filter(people::updated_at.eq(current.updated_at)))
        .set((
            people::updated_at.eq(now),
            req.first_name.map(|value| people::first_name.eq(value)),
            req.last_name.map(|value| people::last_name.eq(value)),
            req.email.map(|value| people::email.eq(value)),
            req.phone.map(|value| people::phone.eq(value)),
            req.mobile.map(|value| people::mobile.eq(value)),
            req.job_title.map(|value| people::job_title.eq(value)),
            req.department.map(|value| people::department.eq(value)),
            req.manager_id.map(|value| people::manager_id.eq(value)),
            req.office_location.map(|value| people::office_location.eq(value)),
            req.bio.map(|value| people::bio.eq(value)),
            req.is_active.map(|value| people::is_active.eq(value)),
            req.skills.map(|value| people::skills.eq(value)),
        ))
        .get_result::<Person>(&mut conn).optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(conflict)?;

    Ok(Json(person))
}
pub async fn delete_person(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;

    let deleted = diesel::delete(scoped_person(id, branch_id))
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if deleted == 0 {
        return Err(api_error(
            &locale,
            StatusCode::NOT_FOUND,
            "error-person-not-found",
        ));
    }

    Ok(StatusCode::NO_CONTENT)
}
pub async fn get_direct_reports(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<Person>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;

    // The manager must exist in the caller's branch; a foreign id is 404 and
    // never reveals whether it has reports.
    if scoped_person(id, branch_id)
        .first::<Person>(&mut conn)
        .is_err()
    {
        return Err(api_error(
            &locale,
            StatusCode::NOT_FOUND,
            "error-person-not-found",
        ));
    }

    let reports: Vec<Person> = people::table
        .filter(people::branch_id.eq(branch_id))
        .filter(people::manager_id.eq(id))
        .filter(people::is_active.eq(true))
        .order(people::first_name.asc())
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(reports))
}
pub async fn create_team(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Json(req): Json<CreateTeamRequest>,
) -> Result<Json<Team>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;
    if let Some(link) = req.leader_id {
        if scoped_person(link, branch_id).select(people::id)
            .first::<Uuid>(&mut conn).optional()
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?.is_none()
        {
            return Err(api_error(&locale, StatusCode::FORBIDDEN, "auth-error-unauthorized"));
        }
    }
    if let Some(link) = req.parent_team_id {
        if scoped_team(link, branch_id).select(people_teams::id)
            .first::<Uuid>(&mut conn).optional()
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?.is_none()
        {
            return Err(api_error(&locale, StatusCode::FORBIDDEN, "auth-error-unauthorized"));
        }
    }
    let id = Uuid::new_v4();
    let now = Utc::now();

    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
    let team = Team {
        id,
        org_id,
        bot_id,
        name: req.name,
        description: req.description,
        leader_id: req.leader_id,
        parent_team_id: req.parent_team_id,
        color: req.color,
        icon: req.icon,
        is_active: true,
        created_at: now,
        updated_at: now,
        branch_id,
    };

    diesel::insert_into(people_teams::table)
        .values(&team)
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(team))
}
pub async fn list_teams(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<Team>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;

    let teams: Vec<Team> = people_teams::table
        .filter(people_teams::branch_id.eq(branch_id))
        .filter(people_teams::is_active.eq(true))
        .order(people_teams::name.asc())
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(teams))
}
