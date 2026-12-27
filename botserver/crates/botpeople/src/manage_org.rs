//! Manage departments, skills, teams and person-skill links. Every lookup and
//! write carries the caller's branch; linked people/teams must belong to the
//! same branch.

use super::*;
use std::collections::HashSet;

fn person_exists(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    person_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    people::table
        .filter(people::branch_id.eq(branch_id))
        .filter(people::id.eq(person_id))
        .select(people::id)
        .first::<Uuid>(conn)
        .optional()
        .map(|found| found.is_some())
}

fn team_exists(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    team_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    people_teams::table
        .filter(people_teams::branch_id.eq(branch_id))
        .filter(people_teams::id.eq(team_id))
        .select(people_teams::id)
        .first::<Uuid>(conn)
        .optional()
        .map(|found| found.is_some())
}

fn department_exists(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    department_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    people_departments::table
        .filter(people_departments::branch_id.eq(branch_id))
        .filter(people_departments::id.eq(department_id))
        .select(people_departments::id)
        .first::<Uuid>(conn)
        .optional()
        .map(|found| found.is_some())
}

fn skill_exists(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    skill_id: Uuid,
) -> Result<bool, diesel::result::Error> {
    people_skills::table
        .filter(people_skills::branch_id.eq(branch_id))
        .filter(people_skills::id.eq(skill_id))
        .select(people_skills::id)
        .first::<Uuid>(conn)
        .optional()
        .map(|found| found.is_some())
}

fn team_parent_cycle(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    team_id: Uuid,
    parent_id: Option<Uuid>,
) -> Result<bool, diesel::result::Error> {
    let mut cursor = parent_id;
    let mut seen = HashSet::new();
    while let Some(current) = cursor {
        if current == team_id || !seen.insert(current) {
            return Ok(true);
        }
        let next = people_teams::table
            .filter(people_teams::branch_id.eq(branch_id))
            .filter(people_teams::id.eq(current))
            .select(people_teams::parent_team_id)
            .first::<Option<Uuid>>(conn)
            .optional()?
            .flatten();
        cursor = next;
    }
    Ok(false)
}

/// `PUT /api/people/teams/:id`
pub async fn update_team(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateTeamRequest>,
) -> Result<Json<Team>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    let existing = scoped_team(id, branch_id)
        .first::<Team>(&mut conn)
        .optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-team-not-found"))?;

    if let Some(leader_id) = req.leader_id {
        let allowed = person_exists(&mut conn, branch_id, leader_id)
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if !allowed {
            return Err(api_error(&locale, StatusCode::FORBIDDEN, "auth-error-unauthorized"));
        }
    }
    let parent_id = req.parent_team_id.or(existing.parent_team_id);
    if let Some(parent_id) = parent_id {
        let allowed = team_exists(&mut conn, branch_id, parent_id)
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if !allowed {
            return Err(api_error(&locale, StatusCode::FORBIDDEN, "auth-error-unauthorized"));
        }
        let cycle = team_parent_cycle(&mut conn, branch_id, id, Some(parent_id))
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if cycle {
            return Err(api_error(&locale, StatusCode::BAD_REQUEST, "error-org-chart-cycle"));
        }
    }

    let now = Utc::now();
    diesel::update(scoped_team(id, branch_id))
        .set((
            people_teams::name.eq(req.name.unwrap_or(existing.name)),
            people_teams::description.eq(req.description),
            people_teams::leader_id.eq(req.leader_id),
            people_teams::parent_team_id.eq(req.parent_team_id),
            people_teams::color.eq(req.color),
            people_teams::icon.eq(req.icon),
            people_teams::is_active.eq(req.is_active.unwrap_or(existing.is_active)),
            people_teams::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let updated = scoped_team(id, branch_id)
        .first::<Team>(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(updated))
}

/// `PUT /api/people/departments/:id`
pub async fn update_department(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateDepartmentRequest>,
) -> Result<Json<Department>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    let existing = people_departments::table
        .filter(people_departments::branch_id.eq(branch_id))
        .filter(people_departments::id.eq(id))
        .first::<Department>(&mut conn)
        .optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-department-not-found"))?;

    if let Some(head_id) = req.head_id {
        let allowed = person_exists(&mut conn, branch_id, head_id)
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if !allowed {
            return Err(api_error(&locale, StatusCode::FORBIDDEN, "auth-error-unauthorized"));
        }
    }
    if let Some(parent_id) = req.parent_id {
        if parent_id == id {
            return Err(api_error(&locale, StatusCode::BAD_REQUEST, "error-department-cycle"));
        }
        let allowed = department_exists(&mut conn, branch_id, parent_id)
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if !allowed {
            return Err(api_error(&locale, StatusCode::FORBIDDEN, "auth-error-unauthorized"));
        }
        let mut cursor = Some(parent_id);
        let mut seen = HashSet::new();
        while let Some(current) = cursor {
            if current == id || !seen.insert(current) {
                return Err(api_error(&locale, StatusCode::BAD_REQUEST, "error-department-cycle"));
            }
            cursor = people_departments::table
                .filter(people_departments::branch_id.eq(branch_id))
                .filter(people_departments::id.eq(current))
                .select(people_departments::parent_id)
                .first::<Option<Uuid>>(&mut conn)
                .optional()
                .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
                .flatten();
        }
    }

    let now = Utc::now();
    diesel::update(
        people_departments::table
            .filter(people_departments::branch_id.eq(branch_id))
            .filter(people_departments::id.eq(id)),
    )
    .set((
        people_departments::name.eq(req.name.unwrap_or(existing.name)),
        people_departments::description.eq(req.description),
        people_departments::code.eq(req.code),
        people_departments::parent_id.eq(req.parent_id),
        people_departments::head_id.eq(req.head_id),
        people_departments::cost_center.eq(req.cost_center),
        people_departments::is_active.eq(req.is_active.unwrap_or(existing.is_active)),
        people_departments::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let updated = people_departments::table
        .filter(people_departments::branch_id.eq(branch_id))
        .filter(people_departments::id.eq(id))
        .first::<Department>(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(updated))
}

/// `DELETE /api/people/departments/:id` — hides the department from lists.
pub async fn delete_department(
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
    let updated = diesel::update(
        people_departments::table
            .filter(people_departments::branch_id.eq(branch_id))
            .filter(people_departments::id.eq(id)),
    )
    .set((
        people_departments::is_active.eq(false),
        people_departments::updated_at.eq(Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if updated == 0 {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-department-not-found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/people/skills/:id`
pub async fn update_skill(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateSkillRequest>,
) -> Result<Json<Skill>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    let existing = people_skills::table
        .filter(people_skills::branch_id.eq(branch_id))
        .filter(people_skills::id.eq(id))
        .first::<Skill>(&mut conn)
        .optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-skill-not-found"))?;
    diesel::update(
        people_skills::table
            .filter(people_skills::branch_id.eq(branch_id))
            .filter(people_skills::id.eq(id)),
    )
    .set((
        people_skills::name.eq(req.name.unwrap_or(existing.name)),
        people_skills::category.eq(req.category),
        people_skills::description.eq(req.description),
        people_skills::is_active.eq(req.is_active.unwrap_or(existing.is_active)),
    ))
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let updated = people_skills::table
        .filter(people_skills::branch_id.eq(branch_id))
        .filter(people_skills::id.eq(id))
        .first::<Skill>(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(updated))
}

/// `DELETE /api/people/skills/:id` — hides the skill from lists.
pub async fn delete_skill(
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
    let updated = diesel::update(
        people_skills::table
            .filter(people_skills::branch_id.eq(branch_id))
            .filter(people_skills::id.eq(id)),
    )
    .set(people_skills::is_active.eq(false))
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if updated == 0 {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-skill-not-found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/people/:id/skills` — skills linked to one branch person.
pub async fn list_person_skills(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(person_id): Path<Uuid>,
) -> Result<Json<Vec<Skill>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    let allowed = person_exists(&mut conn, branch_id, person_id)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !allowed {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-person-not-found"));
    }
    let skill_ids: Vec<Uuid> = people_person_skills::table
        .filter(people_person_skills::person_id.eq(person_id))
        .select(people_person_skills::skill_id)
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let skills = if skill_ids.is_empty() {
        Vec::new()
    } else {
        people_skills::table
            .filter(people_skills::branch_id.eq(branch_id))
            .filter(people_skills::is_active.eq(true))
            .filter(people_skills::id.eq_any(&skill_ids))
            .order(people_skills::name.asc())
            .load::<Skill>(&mut conn)
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
    };
    Ok(Json(skills))
}

/// `GET /api/people/skill-links` — branch-scoped person ↔ skill links.
pub async fn list_skill_links(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<PersonSkill>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    let person_ids: Vec<Uuid> = people::table
        .filter(people::branch_id.eq(branch_id))
        .select(people::id)
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let skill_ids: Vec<Uuid> = people_skills::table
        .filter(people_skills::branch_id.eq(branch_id))
        .select(people_skills::id)
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if person_ids.is_empty() || skill_ids.is_empty() {
        return Ok(Json(Vec::new()));
    }
    let links = people_person_skills::table
        .filter(people_person_skills::person_id.eq_any(&person_ids))
        .filter(people_person_skills::skill_id.eq_any(&skill_ids))
        .order(people_person_skills::created_at.asc())
        .load::<PersonSkill>(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(links))
}

/// `DELETE /api/people/:id/skills/:skill_id` — unlink one skill.
pub async fn remove_person_skill(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path((person_id, skill_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    let allowed_person = person_exists(&mut conn, branch_id, person_id)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !allowed_person {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-person-not-found"));
    }
    let allowed_skill = skill_exists(&mut conn, branch_id, skill_id)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !allowed_skill {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-skill-not-found"));
    }
    diesel::delete(
        people_person_skills::table
            .filter(people_person_skills::person_id.eq(person_id))
            .filter(people_person_skills::skill_id.eq(skill_id)),
    )
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_requests_accept_partial_payloads() {
        let team: UpdateTeamRequest = serde_json::from_value(serde_json::json!({
            "name": "Platform"
        }))
        .expect("team patch");
        assert_eq!(team.name.as_deref(), Some("Platform"));
        let dept: UpdateDepartmentRequest = serde_json::from_value(serde_json::json!({
            "code": "ENG"
        }))
        .expect("department patch");
        assert_eq!(dept.code.as_deref(), Some("ENG"));
        let skill: UpdateSkillRequest = serde_json::from_value(serde_json::json!({
            "category": "Engineering"
        }))
        .expect("skill patch");
        assert_eq!(skill.category.as_deref(), Some("Engineering"));
    }
}
