//! #3218 — attach any suite activity to an objective.
//!
//! One store, not a new table: the link is a row in `entity_links` (migration
//! `6.9.15-entity-links`, introduced by #3219) whose source is the activity
//! (`ticket:<id>`, `message:<id>`, `task:<id>`, …) and whose target is
//! `goal:<objective_id>`. The Related panel reads the same row, so the chip is
//! one record and there is nothing to keep in sync.
//!
//! Three endpoints, all under the `/api/goals/**` RBAC prefix:
//!
//! * `GET    /api/goals/links?subject=<kind>:<id>` — goals attached to an
//!   activity, filtered to what the caller may read.
//! * `POST   /api/goals/links` — idempotent attach.
//! * `DELETE /api/goals/links?subject=…&objective_id=…` — unlink one goal,
//!   never the activity itself.
//!
//! A private objective is never offered to a colleague: the attach validates
//! visibility with the #3037 rule and the read drops rows the caller cannot
//! see, so a link written by someone else cannot leak a title.

use super::*;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use serde::Deserialize;

/// Longest activity id accepted in a subject (`UUID` is 36 characters).
const MAX_ID_LEN: usize = 128;
/// Longest title stored on a link row, matching `entity_links.source_title`.
const MAX_TITLE_LEN: usize = 500;
/// The only target kind these endpoints write.
const GOAL_KIND: &str = "goal";

/// Activity kinds a goal may be attached to. `goal`/`key_result` are excluded:
/// linking an objective to itself belongs to alignment, not to this picker.
const SUBJECT_KINDS: &[&str] = &[
    "contact", "person", "deal", "lead", "account", "task", "ticket", "message", "event",
    "document", "sheet", "project", "product", "branch", "supplier",
];

fn visible_objective_title(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
    caller_ids: &[Uuid],
    is_admin: bool,
) -> Result<String, GoalsError> {
    // Offer only an objective the caller may read: a private goal of a
    // colleague answers "not found", never "forbidden", so the picker
    // cannot be used to probe which ids exist.
    let objective = okr_objectives::table
        .filter(okr_objectives::id.eq(objective_id))
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .select((
            okr_objectives::owner_id,
            okr_objectives::visibility,
            okr_objectives::title,
        ))
        .first::<(Uuid, String, String)>(conn)
        .optional()?;
    let Some((owner_id, visibility, objective_title)) = objective else {
        return Err(GoalsError::NotFound("objective_not_found".to_string()));
    };
    if !goal_visible_to(owner_id, &visibility, caller_ids, is_admin) {
        return Err(GoalsError::NotFound("objective_not_found".to_string()));
    }
    Ok(objective_title)
}

/// Read: goals on either side of an activity's explicit links.
const LINKS_FOR_SUBJECT_SQL: &str = "SELECT target_id AS goal_id, \
     created_at \
     FROM entity_links \
     WHERE org_id = $1 AND source_kind = $2 AND source_id = $3 AND target_kind = 'goal' \
     UNION ALL \
     SELECT source_id AS goal_id, created_at \
     FROM entity_links \
     WHERE org_id = $1 AND target_kind = $2 AND target_id = $3 AND source_kind = 'goal'";

/// Write: one idempotent row per (activity, goal) pair.
const LINK_UPSERT_SQL: &str = "INSERT INTO entity_links \
     (org_id, source_kind, source_id, source_title, target_kind, target_id, target_title, created_by) \
     VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
     ON CONFLICT (org_id, source_kind, source_id, target_kind, target_id) DO NOTHING";

/// Unlink: removes the pair in either direction, never the activity.
const LINK_DELETE_SQL: &str = "DELETE FROM entity_links WHERE org_id = $1 AND \
     ((source_kind = $2 AND source_id = $3 AND target_kind = 'goal' AND target_id = $4) \
      OR (source_kind = 'goal' AND source_id = $4 AND target_kind = $2 AND target_id = $3))";

/// One attached objective, already permission-checked.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GoalChip {
    pub id: String,
    pub title: String,
    /// Canonical `gb://goal/<id>` link the chip opens.
    pub link: String,
    pub attached_at: chrono::DateTime<Utc>,
}

/// Response of all three endpoints: the activity subject plus its goals.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GoalLinks {
    pub subject: String,
    pub goals: Vec<GoalChip>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectRef {
    pub kind: &'static str,
    pub id: String,
}

impl SubjectRef {
    pub fn compact(&self) -> String {
        format!("{}:{}", self.kind, self.id)
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct GoalLinkQuery {
    pub subject: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct GoalLinkDeleteQuery {
    pub subject: Option<String>,
    pub objective_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct GoalLinkBody {
    pub subject: Option<String>,
    /// Title the caller already renders for the activity; stored so the panel
    /// does not need to join a table the reader may not be allowed to read.
    pub subject_title: Option<String>,
    pub objective_id: Option<String>,
}

#[derive(QueryableByName)]
struct ExplicitGoalRow {
    #[diesel(sql_type = Text)]
    goal_id: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<Utc>,
}

/// Parses `<kind>:<id>` or `gb://<kind>/<id>` into a validated activity.
pub fn parse_subject(raw: &str) -> Result<SubjectRef, GoalsError> {
    let value = raw.trim();
    let (kind, id) = if let Some(rest) = value.strip_prefix("gb://") {
        rest.split_once('/')
            .ok_or_else(|| GoalsError::Validation("invalid_subject".to_string()))?
    } else {
        value
            .split_once(':')
            .ok_or_else(|| GoalsError::Validation("invalid_subject".to_string()))?
    };
    let kind = kind.to_ascii_lowercase();
    let id = id.trim();
    if id.is_empty()
        || id.len() > MAX_ID_LEN
        || id.contains("..")
        || !id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '@' | '-'))
    {
        return Err(GoalsError::Validation("invalid_subject".to_string()));
    }
    let kind = SUBJECT_KINDS
        .iter()
        .copied()
        .find(|candidate| *candidate == kind.as_str())
        .ok_or_else(|| GoalsError::Validation("unsupported_subject".to_string()))?;
    Ok(SubjectRef {
        kind,
        id: id.to_string(),
    })
}

/// Clamps a caller-supplied title to the column width, never empty.
pub fn stored_title(value: Option<&str>, fallback: &str) -> String {
    let text = value.unwrap_or_default().trim();
    if text.is_empty() {
        fallback.to_string()
    } else {
        text.chars().take(MAX_TITLE_LEN).collect()
    }
}

fn subject_of(query: &str) -> Result<SubjectRef, GoalsError> {
    parse_subject(query)
}

/// Validates one attach/unlink request: an activity subject plus an objective.
pub fn parse_pair(subject: &str, objective: &str) -> Result<(SubjectRef, Uuid), GoalsError> {
    let subject = parse_subject(subject)?;
    let objective_id = objective
        .trim()
        .parse::<Uuid>()
        .map_err(|_| GoalsError::Validation("invalid_objective".to_string()))?;
    Ok((subject, objective_id))
}

/// Reads the activity's attached goals and drops every one the caller may not
/// read (`okr_objectives` org/branch scope + the #3037 visibility rule).
fn load_goals(
    conn: &mut diesel::PgConnection,
    caller_ids: &[Uuid],
    org_id: Uuid,
    branch_id: Uuid,
    _is_admin: bool,
    subject: &SubjectRef,
) -> Result<Vec<GoalChip>, GoalsError> {
    let rows = diesel::sql_query(LINKS_FOR_SUBJECT_SQL)
        .bind::<SqlUuid, _>(org_id)
        .bind::<Text, _>(subject.kind)
        .bind::<Text, _>(&subject.id)
        .load::<ExplicitGoalRow>(conn)?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut ids = Vec::with_capacity(rows.len());
    for row in &rows {
        match row.goal_id.parse::<Uuid>() {
            Ok(id) => ids.push(id),
            Err(_) => info!("goals links: skipping malformed goal id on a link row"),
        }
    }
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut goal_query = okr_objectives::table
        .filter(okr_objectives::id.eq_any(&ids))
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .into_boxed();
    // Private objectives are never widened for admins (#3037).
    goal_query = goal_query.filter(
        okr_objectives::visibility
            .not_ilike("private")
            .or(okr_objectives::owner_id.eq_any(caller_ids)),
    );
    let visible: Vec<(Uuid, String)> = goal_query
        .select((okr_objectives::id, okr_objectives::title))
        .load(conn)?;
    let titles: std::collections::HashMap<Uuid, String> = visible.into_iter().collect();
    let mut goals: Vec<GoalChip> = rows
        .into_iter()
        .filter_map(|row| {
            let id = row.goal_id.parse::<Uuid>().ok()?;
            // A link can outlive the objective or a change to its visibility.
            let title = titles.get(&id)?.clone();
            if title.trim().is_empty() {
                return None;
            }
            Some(GoalChip {
                id: id.to_string(),
                title,
                link: format!("gb://{GOAL_KIND}/{id}"),
                attached_at: row.created_at,
            })
        })
        .collect();
    goals.sort_by(|left, right| right.attached_at.cmp(&left.attached_at));
    let mut seen = std::collections::HashSet::new();
    goals.retain(|goal| seen.insert(goal.id.clone()));
    Ok(goals)
}

fn goals_response(
    conn: &mut diesel::PgConnection,
    caller_ids: &[Uuid],
    org_id: Uuid,
    branch_id: Uuid,
    is_admin: bool,
    subject: &SubjectRef,
) -> Result<Json<GoalLinks>, GoalsError> {
    let goals = load_goals(conn, caller_ids, org_id, branch_id, is_admin, subject)?;
    Ok(Json(GoalLinks {
        subject: subject.compact(),
        goals,
    }))
}

/// `GET /api/goals/links?subject=ticket:<id>`.
pub async fn list_goal_links(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<GoalLinkQuery>,
) -> Result<Json<GoalLinks>, GoalsError> {
    let Some(raw) = query.subject.as_deref() else {
        return Err(GoalsError::Validation("missing_subject".to_string()));
    };
    let subject = subject_of(raw)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let caller_ids = viewer_ids(&pool, &user);
    let is_admin = user.is_admin();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        goals_response(
            &mut conn,
            &caller_ids,
            org_id,
            branch_id,
            is_admin,
            &subject,
        )
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))?
}

/// `POST /api/goals/links` — attach one activity to one objective.
pub async fn create_goal_link(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Json(body): Json<GoalLinkBody>,
) -> Result<Json<GoalLinks>, GoalsError> {
    let Some(raw_subject) = body.subject.as_deref() else {
        return Err(GoalsError::Validation("missing_subject".to_string()));
    };
    let Some(raw_goal) = body.objective_id.as_deref() else {
        return Err(GoalsError::Validation("missing_objective".to_string()));
    };
    let (subject, objective_id) = parse_pair(raw_subject, raw_goal)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let caller_ids = viewer_ids(&pool, &user);
    let is_admin = user.is_admin();
    let actor_id = user.user_id;
    let source_title = stored_title(body.subject_title.as_deref(), subject.kind);
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let objective_title = visible_objective_title(
            &mut conn,
            org_id,
            branch_id,
            objective_id,
            &caller_ids,
            is_admin,
        )?;
        diesel::sql_query(LINK_UPSERT_SQL)
            .bind::<SqlUuid, _>(org_id)
            .bind::<Text, _>(subject.kind)
            .bind::<Text, _>(&subject.id)
            .bind::<Text, _>(source_title)
            .bind::<Text, _>(GOAL_KIND)
            .bind::<Text, _>(objective_id.to_string())
            .bind::<Text, _>(objective_title)
            .bind::<Nullable<SqlUuid>, _>(Some(actor_id))
            .execute(&mut conn)?;
        goals_response(
            &mut conn,
            &caller_ids,
            org_id,
            branch_id,
            is_admin,
            &subject,
        )
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))?
}

/// `DELETE /api/goals/links?subject=…&objective_id=…` — unlink one objective.
pub async fn delete_goal_link(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<GoalLinkDeleteQuery>,
) -> Result<Json<GoalLinks>, GoalsError> {
    let Some(raw_subject) = query.subject.as_deref() else {
        return Err(GoalsError::Validation("missing_subject".to_string()));
    };
    let Some(raw_goal) = query.objective_id.as_deref() else {
        return Err(GoalsError::Validation("missing_objective".to_string()));
    };
    let (subject, objective_id) = parse_pair(raw_subject, raw_goal)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let caller_ids = viewer_ids(&pool, &user);
    let is_admin = user.is_admin();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        visible_objective_title(
            &mut conn,
            org_id,
            branch_id,
            objective_id,
            &caller_ids,
            is_admin,
        )?;
        diesel::sql_query(LINK_DELETE_SQL)
            .bind::<SqlUuid, _>(org_id)
            .bind::<Text, _>(subject.kind)
            .bind::<Text, _>(&subject.id)
            .bind::<Text, _>(objective_id.to_string())
            .execute(&mut conn)?;
        goals_response(
            &mut conn,
            &caller_ids,
            org_id,
            branch_id,
            is_admin,
            &subject,
        )
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))?
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod links_tests;
