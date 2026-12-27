//! People activity timeline (`GET /api/people/activity`) and the `/groups`
//! alias for the Teams destination. The old catch-all `/api/people/:id`
//! route answered both paths with 400 (UUID parsing failed), which left the
//! People Activity destination empty and the Groups probe broken.

use super::*;
use botschema::{xrm_activities, xrm_contacts};
use std::collections::HashMap;

#[derive(Debug, Default, Clone, Deserialize)]
pub struct ActivityQuery {
    /// Filter by CRM contact (directory profile) id.
    pub contact_id: Option<Uuid>,
    /// Alias accepted from the HR people list.
    pub person_id: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Queryable)]
struct ActivityRow {
    id: Uuid,
    contact_id: Option<Uuid>,
    activity_type: String,
    subject: Option<String>,
    description: Option<String>,
    due_date: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    outcome: Option<String>,
    owner_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct ActivityItem {
    pub id: Uuid,
    pub contact_id: Option<Uuid>,
    pub contact_name: Option<String>,
    pub contact_email: Option<String>,
    pub activity_type: String,
    pub subject: Option<String>,
    pub description: Option<String>,
    pub due_date: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub outcome: Option<String>,
    pub owner_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

/// `GET /api/people/activity` — branch-scoped activity timeline, newest first.
pub async fn list_activity(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Query(query): Query<ActivityQuery>,
) -> Result<Json<Vec<ActivityItem>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(&headers, &mut conn)?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    let contact_filter = query.contact_id.or(query.person_id);

    let mut statement = xrm_activities::table
        .filter(xrm_activities::branch_id.eq(branch_id))
        .into_boxed::<diesel::pg::Pg>();
    if let Some(contact_id) = contact_filter {
        statement = statement.filter(xrm_activities::contact_id.eq(contact_id));
    }

    let rows: Vec<ActivityRow> = statement
        .order((xrm_activities::created_at.desc(), xrm_activities::id.asc()))
        .limit(limit)
        .offset(offset)
        .select((
            xrm_activities::id,
            xrm_activities::contact_id,
            xrm_activities::activity_type,
            xrm_activities::subject,
            xrm_activities::description,
            xrm_activities::due_date,
            xrm_activities::completed_at,
            xrm_activities::outcome,
            xrm_activities::owner_id,
            xrm_activities::created_at,
        ))
        .load::<ActivityRow>(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let contact_ids: Vec<Uuid> = rows
        .iter()
        .filter_map(|row| row.contact_id)
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let mut contacts: HashMap<Uuid, (Option<String>, Option<String>)> = HashMap::new();
    if !contact_ids.is_empty() {
        let refs: Vec<(Uuid, Option<String>, Option<String>, Option<String>)> =
            xrm_contacts::table
                .filter(xrm_contacts::branch_id.eq(branch_id))
                .filter(xrm_contacts::id.eq_any(&contact_ids))
                .select((
                    xrm_contacts::id,
                    xrm_contacts::first_name,
                    xrm_contacts::last_name,
                    xrm_contacts::email,
                ))
                .load(&mut conn)
                .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        for (id, first, last, email) in refs {
            let name = [first.unwrap_or_default(), last.unwrap_or_default()]
                .join(" ")
                .trim()
                .to_string();
            contacts.insert(id, (if name.is_empty() { None } else { Some(name) }, email));
        }
    }

    let items = rows
        .into_iter()
        .map(|row| {
            let (contact_name, contact_email) = row
                .contact_id
                .and_then(|id| contacts.get(&id).cloned())
                .unwrap_or((None, None));
            ActivityItem {
                id: row.id,
                contact_id: row.contact_id,
                contact_name,
                contact_email,
                activity_type: row.activity_type,
                subject: row.subject,
                description: row.description,
                due_date: row.due_date,
                completed_at: row.completed_at,
                outcome: row.outcome,
                owner_id: row.owner_id,
                created_at: row.created_at,
            }
        })
        .collect();

    Ok(Json(items))
}

/// `GET /api/people/groups` — alias of the Teams list used by the Groups
/// destination and by older links (`/api/people/groups` used to hit `/:id`).
pub async fn list_groups(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<Team>>, ApiError> {
    list_teams(State(state), headers).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_query_defaults_are_optional() {
        let query: ActivityQuery = serde_json::from_value(serde_json::json!({}))
            .expect("empty query must deserialize");
        assert!(query.contact_id.is_none());
        assert!(query.person_id.is_none());
        assert!(query.limit.is_none());
    }

    #[test]
    fn activity_query_accepts_contact_filter() {
        let id = Uuid::new_v4();
        let query: ActivityQuery =
            serde_json::from_value(serde_json::json!({ "contact_id": id, "limit": 25 }))
                .expect("activity query must deserialize");
        assert_eq!(query.contact_id, Some(id));
        assert_eq!(query.limit, Some(25));
    }
}
