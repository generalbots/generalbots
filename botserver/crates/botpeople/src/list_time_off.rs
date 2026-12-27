use super::*;

pub async fn list_time_off(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<TimeOff>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let time_offs: Vec<TimeOff> = people_time_off::table
        .filter(people_time_off::branch_id.eq(branch_id))
        .order(people_time_off::start_date.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(time_offs))
}
pub async fn approve_time_off(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ApproveTimeOffRequest>,
) -> Result<Json<TimeOff>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;

    let now = Utc::now();
    let status = if req.approved { "approved" } else { "rejected" };

    let updated = diesel::update(scoped_time_off(id, branch_id))
        .set((
            people_time_off::status.eq(status),
            people_time_off::approved_at.eq(Some(now)),
            people_time_off::notes.eq(req.notes),
            people_time_off::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if updated == 0 {
        return Err(api_error(
            &locale,
            StatusCode::NOT_FOUND,
            "error-time-off-not-found",
        ));
    }

    let time_off: TimeOff = scoped_time_off(id, branch_id)
        .first(&mut conn)
        .map_err(|_| api_error(&locale, StatusCode::NOT_FOUND, "error-time-off-not-found"))?;

    Ok(Json(time_off))
}
pub async fn get_people_stats(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
) -> Result<Json<PeopleStats>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;

    let total_people: i64 = people::table
        .filter(people::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let active_people: i64 = people::table
        .filter(people::branch_id.eq(branch_id))
        .filter(people::is_active.eq(true))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let total_teams: i64 = people_teams::table
        .filter(people_teams::branch_id.eq(branch_id))
        .filter(people_teams::is_active.eq(true))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let total_departments: i64 = people_departments::table
        .filter(people_departments::branch_id.eq(branch_id))
        .filter(people_departments::is_active.eq(true))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let pending_time_off: i64 = people_time_off::table
        .filter(people_time_off::branch_id.eq(branch_id))
        .filter(people_time_off::status.eq("pending"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let today = Utc::now().date_naive();
    let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)
        .unwrap_or(today);

    let new_hires_this_month: i64 = people::table
        .filter(people::branch_id.eq(branch_id))
        .filter(people::hire_date.ge(month_start))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let stats = PeopleStats {
        total_people,
        active_people,
        total_teams,
        total_departments,
        pending_time_off,
        new_hires_this_month,
    };

    Ok(Json(stats))
}
impl PeopleState {
    /// Resolves the org owning the given branch (branch → org via branches).
    /// The org is the gborg tenant that owns the workspace; it is never
    /// conflated with the branch id.
    pub fn org_for_branch(&self, branch_id: Uuid) -> Uuid {
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            org_id: Uuid,
        }
        let Ok(mut conn) = self.pool.get() else {
            return Uuid::nil();
        };
        diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .get_result::<Row>(&mut conn)
            .map(|r| r.org_id)
            .unwrap_or_else(|_| Uuid::nil())
    }

    /// Resolves a bot id inside the given branch (the branch's default bot
    /// when flagged, otherwise any active bot in the branch).
    pub fn bot_for_branch(&self, branch_id: Uuid) -> Uuid {
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        let Ok(mut conn) = self.pool.get() else {
            return Uuid::nil();
        };
        diesel::sql_query(
            "SELECT id FROM bots WHERE branch_id = $1 AND is_active = true \
             ORDER BY is_default_for_branch DESC LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<Row>(&mut conn)
        .map(|r| r.id)
        .unwrap_or_else(|_| Uuid::nil())
    }
}
pub fn configure_people_routes() -> Router<Arc<PeopleState>> {
    Router::new()
        .route("/api/people", get(list_people).post(create_person))
        .route("/api/people/stats", get(get_people_stats))
        .route("/api/people/directory", get(list_directory))
        .route("/api/people/activity", get(list_activity))
        .route("/api/people/groups", get(list_groups))
        .route("/api/people/org-chart", get(get_org_chart).post(upsert_org_chart_entry))
        .route("/api/people/org-chart/:id", put(update_org_chart_entry).delete(delete_org_chart_entry))
        .route("/api/people/import-sample.csv", get(import_sample_csv))
        .route("/api/people/export", get(export_people))
        .route("/api/people/export.csv", get(export_people_csv))
        .route("/api/people/export.zip", get(export_people_zip))
        .route("/api/people/teams", get(list_teams).post(create_team))
        .route("/api/people/teams/:id", get(get_team).put(update_team).delete(delete_team))
        .route("/api/people/teams/:id/members", post(add_team_member))
        .route("/api/people/teams/:team_id/members/:person_id", delete(remove_team_member))
        .route("/api/people/departments", get(list_departments).post(create_department))
        .route("/api/people/departments/:id", put(update_department).delete(delete_department))
        .route("/api/people/skills", get(list_skills).post(create_skill))
        .route("/api/people/skills/:id", put(update_skill).delete(delete_skill))
        .route("/api/people/skill-links", get(list_skill_links))
        .route("/api/people/time-off", get(list_time_off).post(create_time_off))
        .route("/api/people/time-off/:id/approve", put(approve_time_off))
        .route("/api/people/:id", get(get_person).put(update_person).delete(delete_person))
        .route("/api/people/:id/reports", get(get_direct_reports))
        .route("/api/people/:id/skills", get(list_person_skills).post(add_person_skill))
        .route("/api/people/:id/skills/:skill_id", delete(remove_person_skill))
        .route_layer(axum::middleware::from_fn(crate::access::people_access))
}
