use super::LearnError;
use crate::gamification::GamificationService;
use crate::models::AchievementResponse;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Integer, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(diesel::QueryableByName)]
struct Step {
    #[diesel(sql_type = SqlUuid)]
    path_id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = SqlUuid)]
    course_id: Uuid,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Integer)]
    course_order: i32,
    #[diesel(sql_type = Bool)]
    is_required: bool,
    #[diesel(sql_type = Bool)]
    completed: bool,
}

fn paths_from(rows: &[Step]) -> Vec<Value> {
    let mut paths = Vec::new();
    for steps in rows.chunk_by(|a, b| a.path_id == b.path_id) {
        let Some(path) = steps.first() else { continue };
        let has_required = steps.iter().any(|step| step.is_required);
        let next = steps.iter().find(|step| !step.completed && (!has_required || step.is_required));
        let courses: Vec<_> = steps.iter().map(|step| json!({
            "course_id": step.course_id, "title": step.title, "course_order": step.course_order,
            "is_required": step.is_required, "completed": step.completed,
        })).collect();
        paths.push(json!({
            "id": path.path_id, "name": path.name, "description": path.description,
            "courses": courses, "next_course_id": next.map(|step| step.course_id),
            "completed": next.is_none(),
        }));
    }
    paths
}

pub(crate) fn paths(
    conn: &mut PgConnection, user: Uuid, scope: Option<Uuid>,
) -> Result<Vec<Value>, LearnError> {
    // Never expose a partial path that could appear finished by hiding a required course.
    let rows = diesel::sql_query(
        "SELECT p.id AS path_id, p.name, p.description, pc.course_id, c.title,
                pc.course_order, pc.is_required, cert.id IS NOT NULL AS completed
         FROM learn_paths p JOIN learn_path_courses pc ON pc.path_id=p.id
         JOIN learn_courses c ON c.id=pc.course_id
         LEFT JOIN learn_certificates cert ON cert.course_id=c.id AND cert.user_id=$1
         WHERE p.is_published AND (p.organization_id IS NULL OR p.organization_id=$2)
           AND c.is_published AND (c.organization_id IS NULL OR c.organization_id=$2)
           AND NOT EXISTS (
             SELECT 1 FROM learn_path_courses r JOIN learn_courses rc ON rc.id=r.course_id
             WHERE r.path_id=p.id AND r.is_required AND
               (NOT rc.is_published OR (rc.organization_id IS NOT NULL AND rc.organization_id IS DISTINCT FROM $2))
           )
         ORDER BY p.name, p.id, pc.course_order, pc.course_id",
    ).bind::<SqlUuid, _>(user).bind::<Nullable<SqlUuid>, _>(scope).load::<Step>(conn)?;
    Ok(paths_from(&rows))
}

#[derive(diesel::QueryableByName)]
struct Milestone {
    #[diesel(sql_type = Text)]
    action: String,
    #[diesel(sql_type = Timestamptz)]
    earned_at: DateTime<Utc>,
}

fn earned(user: Uuid, events: &[Milestone]) -> Vec<AchievementResponse> {
    let service = GamificationService::new();
    service.get_badge_definitions().iter().filter_map(|badge| {
        let criteria = &badge.criteria;
        let nth = match criteria.action.as_str() {
            "course_complete" => usize::try_from(criteria.threshold.checked_sub(1)?).ok()?,
            "quiz_perfect" | "all_quizzes_passed" => 0,
            _ => return None,
        };
        let event = events.iter().filter(|e| e.action == criteria.action).nth(nth)?;
        Some(AchievementResponse {
            id: Uuid::new_v5(&user, badge.badge_type.as_bytes()),
            badge_type: badge.badge_type.clone(),
            badge_name: Some(badge.name.clone()),
            badge_description: Some(badge.description.clone()),
            badge_icon_url: badge.icon_url.clone(),
            earned_at: event.earned_at,
        })
    }).collect()
}

pub(crate) fn achievements(
    conn: &mut PgConnection, user: Uuid, scope: Option<Uuid>,
) -> Result<Vec<AchievementResponse>, LearnError> {
    let events = diesel::sql_query(
        "WITH visible AS (
            SELECT id FROM learn_courses WHERE (organization_id IS NULL OR organization_id=$2)
              AND (is_published OR created_by=$1)
         ), quizzes AS (
            SELECT q.course_id, q.id,
              min(a.completed_at) FILTER (WHERE a.score=a.max_score) AS perfect,
              min(a.completed_at) FILTER (WHERE 100::bigint*a.score>=80::bigint*a.max_score) AS mastery
            FROM learn_quizzes q JOIN visible v ON v.id=q.course_id
            LEFT JOIN learn_quiz_attempts a ON a.quiz_id=q.id AND a.user_id=$1 AND a.passed AND a.max_score>0
            GROUP BY q.course_id, q.id
         )
         SELECT 'course_complete' AS action, cert.issued_at AS earned_at
         FROM learn_certificates cert JOIN visible v ON v.id=cert.course_id WHERE cert.user_id=$1
         UNION ALL SELECT 'quiz_perfect', perfect FROM quizzes WHERE perfect IS NOT NULL
         UNION ALL SELECT 'all_quizzes_passed', max(mastery) FROM quizzes
           GROUP BY course_id HAVING count(mastery)=count(*)
         ORDER BY earned_at",
    ).bind::<SqlUuid, _>(user).bind::<Nullable<SqlUuid>, _>(scope).load::<Milestone>(conn)?;
    Ok(earned(user, &events))
}

pub(crate) fn with_badges(mut summary: Value, awards: &[AchievementResponse]) -> Value {
    let badges: Vec<_> = awards.iter().map(|award| json!({
        "id": award.badge_type, "name": award.badge_name,
        "date": award.earned_at.format("%Y-%m-%d").to_string(), "icon": "trophy",
    })).collect();
    summary["badges"] = Value::Array(badges);
    if let Some(unavailable) = summary["unavailable"].as_array_mut() {
        unavailable.retain(|item| item != "badges");
    }
    summary
}

#[cfg(test)]
#[path = "journey_tests.rs"]
mod tests;
