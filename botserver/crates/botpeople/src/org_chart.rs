//! Organization chart read/write API.
//!
//! The tree is built from the branch's active `people_org_chart` rows with the
//! person's `manager_id` as a fallback, so existing HR data still renders when
//! no chart row was created yet. Every write is branch-scoped and rejects a
//! reporting cycle or a foreign person/manager.

use super::*;
use botlib::i18n::Locale;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Queryable)]
struct ChartRow {
    id: Uuid,
    person_id: Uuid,
    reports_to_id: Option<Uuid>,
    position_title: Option<String>,
    position_level: i32,
    position_order: i32,
}

fn load_people(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Vec<Person>, diesel::result::Error> {
    people::table
        .filter(people::branch_id.eq(branch_id))
        .filter(people::is_active.eq(true))
        .order((people::last_name.asc(), people::first_name.asc(), people::id.asc()))
        .load::<Person>(conn)
}

fn load_chart_rows(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Vec<ChartRow>, diesel::result::Error> {
    people_org_chart::table
        .filter(people_org_chart::branch_id.eq(branch_id))
        .filter(people_org_chart::is_active.eq(true))
        .order((
            people_org_chart::position_level.asc(),
            people_org_chart::position_order.asc(),
            people_org_chart::created_at.desc(),
            people_org_chart::id.asc(),
        ))
        .select((
            people_org_chart::id,
            people_org_chart::person_id,
            people_org_chart::reports_to_id,
            people_org_chart::position_title,
            people_org_chart::position_level,
            people_org_chart::position_order,
        ))
        .load::<ChartRow>(conn)
}

#[derive(Debug, Clone)]
struct ChartIndex {
    entries: HashMap<Uuid, ChartRow>,
    parent_of: HashMap<Uuid, Option<Uuid>>,
}

fn build_index(people: &[Person], rows: Vec<ChartRow>) -> ChartIndex {
    let person_ids: HashSet<Uuid> = people.iter().map(|p| p.id).collect();
    let mut entries: HashMap<Uuid, ChartRow> = HashMap::new();
    for row in rows {
        if person_ids.contains(&row.person_id) {
            entries.entry(row.person_id).or_insert(row);
        }
    }
    let mut parent_of: HashMap<Uuid, Option<Uuid>> = HashMap::new();
    for person in people {
        let candidate = match entries.get(&person.id) {
            Some(entry) => entry.reports_to_id,
            None => person.manager_id,
        };
        let parent = candidate.filter(|parent_id| {
            *parent_id != person.id && person_ids.contains(parent_id)
        });
        parent_of.insert(person.id, parent);
    }
    ChartIndex { entries, parent_of }
}

fn sort_ids(ids: &mut [Uuid], people: &HashMap<Uuid, Person>, entries: &HashMap<Uuid, ChartRow>) {
    ids.sort_by(|left, right| {
        let left_entry = entries.get(left);
        let right_entry = entries.get(right);
        let left_order = left_entry
            .map(|entry| (entry.position_level, entry.position_order))
            .unwrap_or((i32::MAX, i32::MAX));
        let right_order = right_entry
            .map(|entry| (entry.position_level, entry.position_order))
            .unwrap_or((i32::MAX, i32::MAX));
        left_order.cmp(&right_order).then_with(|| {
            let left_person = people.get(left);
            let right_person = people.get(right);
            let left_last = left_person.and_then(|p| p.last_name.clone()).unwrap_or_default();
            let right_last = right_person.and_then(|p| p.last_name.clone()).unwrap_or_default();
            left_last
                .cmp(&right_last)
                .then_with(|| {
                    let left_first = left_person.map(|p| p.first_name.clone()).unwrap_or_default();
                    let right_first = right_person.map(|p| p.first_name.clone()).unwrap_or_default();
                    left_first.cmp(&right_first)
                })
                .then_with(|| left.cmp(right))
        })
    });
}

fn build_node(
    person_id: Uuid,
    people: &HashMap<Uuid, Person>,
    entries: &HashMap<Uuid, ChartRow>,
    parent_of: &HashMap<Uuid, Option<Uuid>>,
    children: &HashMap<Uuid, Vec<Uuid>>,
    visited: &mut HashSet<Uuid>,
) -> Option<OrgChartNode> {
    if !visited.insert(person_id) {
        return None;
    }
    let person = people.get(&person_id)?.clone();
    let entry = entries.get(&person_id);
    let position_title = chart_title(people, entries, person_id);
    let reports = children
        .get(&person_id)
        .into_iter()
        .flatten()
        .filter_map(|child_id| {
            build_node(*child_id, people, entries, parent_of, children, visited)
        })
        .collect();
    Some(OrgChartNode {
        entry_id: entry.map(|row| row.id),
        person,
        position_title,
        position_level: entry.map(|row| row.position_level).unwrap_or(0),
        position_order: entry.map(|row| row.position_order).unwrap_or(0),
        reports_to_id: parent_of.get(&person_id).and_then(|value| *value),
        reports,
    })
}

/// Derive the roots/reporting tree from branch people and active chart rows.
pub(crate) fn build_org_chart(people_rows: Vec<Person>, chart_rows: Vec<ChartRow>) -> Vec<OrgChartNode> {
    let people_map: HashMap<Uuid, Person> =
        people_rows.iter().map(|person| (person.id, person.clone())).collect();
    let index = build_index(&people_rows, chart_rows);
    let ChartIndex { entries, parent_of } = index;
    let mut children: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    let mut roots: Vec<Uuid> = Vec::new();
    for person in &people_rows {
        let parent = parent_of.get(&person.id).and_then(|value| *value);
        match parent {
            Some(parent_id) => children.entry(parent_id).or_default().push(person.id),
            None => roots.push(person.id),
        }
    }
    for list in children.values_mut() {
        sort_ids(list, &people_map, &entries);
    }
    sort_ids(&mut roots, &people_map, &entries);

    let mut visited = HashSet::new();
    let mut nodes: Vec<OrgChartNode> = roots
        .into_iter()
        .filter_map(|id| {
            build_node(id, &people_map, &entries, &parent_of, &children, &mut visited)
        })
        .collect();

    // A cycle (or an orphaned component whose root was filtered) still renders
    // once: pick the remaining person deterministically as an extra root.
    let mut remaining: Vec<Uuid> = people_rows
        .iter()
        .map(|person| person.id)
        .filter(|id| !visited.contains(id))
        .collect();
    sort_ids(&mut remaining, &people_map, &entries);
    for id in remaining {
        if let Some(node) =
            build_node(id, &people_map, &entries, &parent_of, &children, &mut visited)
        {
            nodes.push(node);
        }
    }
    nodes
}

fn chart_title(
    people: &HashMap<Uuid, Person>,
    entries: &HashMap<Uuid, ChartRow>,
    id: Uuid,
) -> Option<String> {
    entries
        .get(&id)
        .and_then(|entry| entry.position_title.clone())
        .or_else(|| people.get(&id).and_then(|person| person.job_title.clone()))
}

fn would_create_cycle(
    person_id: Uuid,
    reports_to_id: Option<Uuid>,
    parent_of_current: &HashMap<Uuid, Option<Uuid>>,
) -> bool {
    let mut current = reports_to_id;
    let mut seen = HashSet::new();
    while let Some(id) = current {
        if id == person_id {
            return true;
        }
        if !seen.insert(id) {
            return true;
        }
        current = parent_of_current.get(&id).and_then(|value| *value);
    }
    false
}

fn validate_assignment(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    req: &AssignOrgChartRequest,
    ignore_entry_id: Option<Uuid>,
    locale: &Locale,
) -> Result<(), ApiError> {
    let exists = people::table
        .filter(people::branch_id.eq(branch_id))
        .filter(people::id.eq(req.person_id))
        .select(people::id)
        .first::<Uuid>(conn)
        .optional()
        .map_err(|e| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if exists.is_none() {
        return Err(api_error(locale, StatusCode::NOT_FOUND, "error-person-not-found"));
    }
    if let Some(reports_to_id) = req.reports_to_id {
        if reports_to_id == req.person_id {
            return Err(api_error(locale, StatusCode::BAD_REQUEST, "error-org-chart-cycle"));
        }
        let manager_exists = people::table
            .filter(people::branch_id.eq(branch_id))
            .filter(people::id.eq(reports_to_id))
            .select(people::id)
            .first::<Uuid>(conn)
            .optional()
            .map_err(|e| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if manager_exists.is_none() {
            return Err(api_error(locale, StatusCode::NOT_FOUND, "error-person-not-found"));
        }
    }
    let rows = load_chart_rows(conn, branch_id)
        .map_err(|e| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let mut parent_of_current: HashMap<Uuid, Option<Uuid>> = HashMap::new();
    for row in rows {
        if Some(row.id) == ignore_entry_id {
            continue;
        }
        parent_of_current.entry(row.person_id).or_insert(row.reports_to_id);
    }
    if would_create_cycle(req.person_id, req.reports_to_id, &parent_of_current) {
        return Err(api_error(locale, StatusCode::BAD_REQUEST, "error-org-chart-cycle"));
    }
    Ok(())
}

/// `GET /api/people/org-chart` — nested tree ordered by level/order/name.
pub async fn get_org_chart(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<OrgChartNode>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    let people_rows = load_people(&mut conn, branch_id)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let chart_rows = load_chart_rows(&mut conn, branch_id)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(build_org_chart(people_rows, chart_rows)))
}

fn save_assignment(
    conn: &mut diesel::PgConnection,
    state: &PeopleState,
    branch_id: Uuid,
    req: AssignOrgChartRequest,
    locale: &Locale,
) -> Result<OrgChartEntry, ApiError> {
    let existing = people_org_chart::table
        .filter(people_org_chart::branch_id.eq(branch_id))
        .filter(people_org_chart::person_id.eq(req.person_id))
        .order(people_org_chart::created_at.desc())
        .first::<OrgChartEntry>(conn)
        .optional()
        .map_err(|e| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let now = Utc::now();
    let (org_id, bot_id) = if let Some(entry) = &existing {
        (entry.org_id, entry.bot_id)
    } else {
        (state.org_for_branch(branch_id), state.bot_for_branch(branch_id))
    };

    if let Some(entry) = existing {
        diesel::update(
            people_org_chart::table
                .filter(people_org_chart::id.eq(entry.id))
                .filter(people_org_chart::branch_id.eq(branch_id)),
        )
        .set((
            people_org_chart::reports_to_id.eq(req.reports_to_id),
            people_org_chart::position_title.eq(req.position_title),
            people_org_chart::position_level.eq(req.position_level.unwrap_or(1)),
            people_org_chart::position_order.eq(req.position_order.unwrap_or(0)),
            people_org_chart::is_active.eq(true),
        ))
        .execute(conn)
        .map_err(|e| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        return people_org_chart::table
            .filter(people_org_chart::id.eq(entry.id))
            .filter(people_org_chart::branch_id.eq(branch_id))
            .first::<OrgChartEntry>(conn)
            .map_err(|e| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e));
    }

    let entry = OrgChartEntry {
        id: Uuid::new_v4(),
        org_id,
        bot_id,
        person_id: req.person_id,
        reports_to_id: req.reports_to_id,
        position_title: req.position_title,
        position_level: req.position_level.unwrap_or(1),
        position_order: req.position_order.unwrap_or(0),
        effective_from: None,
        effective_until: None,
        is_active: true,
        created_at: now,
        branch_id,
    };
    diesel::insert_into(people_org_chart::table)
        .values(&entry)
        .execute(conn)
        .map_err(|e| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(entry)
}

/// `POST /api/people/org-chart` — create or replace a person's chart row.
pub async fn upsert_org_chart_entry(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Json(req): Json<AssignOrgChartRequest>,
) -> Result<Json<OrgChartEntry>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    validate_assignment(&mut conn, branch_id, &req, None, &locale)?;
    let saved = save_assignment(&mut conn, &state, branch_id, req, &locale)?;
    Ok(Json(saved))
}

/// `PUT /api/people/org-chart/:id` — update one branch-scoped chart row.
pub async fn update_org_chart_entry(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<AssignOrgChartRequest>,
) -> Result<Json<OrgChartEntry>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let branch_id = tenant_branch(&headers, &mut conn)?;
    let existing = people_org_chart::table
        .filter(people_org_chart::id.eq(id))
        .filter(people_org_chart::branch_id.eq(branch_id))
        .first::<OrgChartEntry>(&mut conn)
        .optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-org-chart-not-found"))?;
    validate_assignment(&mut conn, branch_id, &req, Some(existing.id), &locale)?;
    diesel::update(
        people_org_chart::table
            .filter(people_org_chart::id.eq(id))
            .filter(people_org_chart::branch_id.eq(branch_id)),
    )
    .set((
        people_org_chart::person_id.eq(req.person_id),
        people_org_chart::reports_to_id.eq(req.reports_to_id),
        people_org_chart::position_title.eq(req.position_title),
        people_org_chart::position_level.eq(req.position_level.unwrap_or(existing.position_level)),
        people_org_chart::position_order.eq(req.position_order.unwrap_or(existing.position_order)),
        people_org_chart::is_active.eq(true),
    ))
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let updated = people_org_chart::table
        .filter(people_org_chart::id.eq(id))
        .filter(people_org_chart::branch_id.eq(branch_id))
        .first::<OrgChartEntry>(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(updated))
}

/// `DELETE /api/people/org-chart/:id` — removes the chart row from the tree.
pub async fn delete_org_chart_entry(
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
        people_org_chart::table
            .filter(people_org_chart::id.eq(id))
            .filter(people_org_chart::branch_id.eq(branch_id)),
    )
    .set(people_org_chart::is_active.eq(false))
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if updated == 0 {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-org-chart-not-found"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
#[path = "org_chart_tests.rs"]
mod org_chart_tests;
