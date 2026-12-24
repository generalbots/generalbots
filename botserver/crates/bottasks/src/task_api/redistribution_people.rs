//! #4311 — authoritative person, leave, skill, team and project lookups for
//! redistribution candidates.

use chrono::NaiveDate;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Date, Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

use super::redistribution::RedistributionCandidateInput;
use super::redistribution_candidates::PersonLookupRow;

#[derive(QueryableByName)]
pub(crate) struct NameRow {
    #[diesel(sql_type = Text)]
    name: String,
}

#[derive(QueryableByName)]
struct TeamRow {
    #[diesel(sql_type = SqlUuid)]
    team_id: Uuid,
}

#[derive(QueryableByName)]
struct ProjectRow {
    #[diesel(sql_type = SqlUuid)]
    project_id: Uuid,
}

#[derive(QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = Bool)]
    found: bool,
}

#[derive(QueryableByName)]
struct UserIdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct EmailRow {
    #[diesel(sql_type = Nullable<Text>)]
    email: Option<String>,
}

pub(crate) fn is_guest_email(email: &str) -> bool {
    let normalized = email.trim().to_ascii_lowercase();
    normalized.starts_with("guest_") && normalized.ends_with("@anonymous.local")
}

pub(crate) fn is_directory_excluded_user(user_id: Uuid, email: Option<&str>) -> bool {
    user_id.is_nil() || email.is_some_and(is_guest_email)
}

pub(crate) fn user_email(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Option<String>, String> {
    diesel::sql_query("SELECT email FROM users WHERE id = $1")
        .bind::<SqlUuid, _>(user_id)
        .get_result::<EmailRow>(conn)
        .optional()
        .map(|row| row.and_then(|row| row.email))
        .map_err(|error| format!("Candidate email query error: {error}"))
}

pub(crate) fn parse_weekly_hours(custom_fields: Option<&str>) -> Option<f64> {
    let raw = custom_fields?;
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    for key in ["weekly_hours", "working_hours", "hours_per_week"] {
        let Some(entry) = value.get(key) else {
            continue;
        };
        if let Some(number) = entry.as_f64() {
            if number.is_finite() && number > 0.0 {
                return Some(number);
            }
        }
        if let Some(text) = entry.as_str() {
            if let Ok(number) = text.trim().parse::<f64>() {
                if number.is_finite() && number > 0.0 {
                    return Some(number);
                }
            }
        }
    }
    None
}

fn skills_from_list(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect()
}

pub(crate) fn custom_field_skills(custom_fields: Option<&str>) -> Vec<String> {
    let Some(raw) = custom_fields else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(skills) = value.get("skills") else {
        return Vec::new();
    };
    if let Some(items) = skills.as_array() {
        return items
            .iter()
            .filter_map(|item| item.as_str().map(str::trim))
            .filter(|item| !item.is_empty())
            .map(str::to_string)
            .collect();
    }
    if let Some(text) = skills.as_str() {
        return skills_from_list(Some(text));
    }
    Vec::new()
}

pub(crate) fn load_person(
    conn: &mut PgConnection,
    branch_id: Uuid,
    user_id: Uuid,
) -> Result<Option<PersonLookupRow>, String> {
    diesel::sql_query(
        "SELECT p.id AS person_id, \
                array_to_string(COALESCE(p.skills, ARRAY[]::text[]), ',') AS skills_text, \
                p.custom_fields::text AS custom_fields_text \
           FROM people p \
           LEFT JOIN users u ON u.id = p.user_id \
          WHERE p.branch_id = $1 AND p.is_active = true \
            AND (p.user_id = $2 OR (p.user_id IS NULL AND p.email IS NOT NULL \
                 AND lower(p.email) = lower((SELECT email FROM users WHERE id = $2)))) \
          LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(user_id)
    .get_result::<PersonLookupRow>(conn)
    .optional()
    .map_err(|error| format!("Person lookup error: {error}"))
}

pub(crate) fn person_skill_names(
    conn: &mut PgConnection,
    person_id: Uuid,
) -> Result<Vec<String>, String> {
    diesel::sql_query(
        "SELECT s.name AS name FROM people_person_skills ps \
           JOIN people_skills s ON s.id = ps.skill_id \
          WHERE ps.person_id = $1 AND s.is_active = true",
    )
    .bind::<SqlUuid, _>(person_id)
    .load::<NameRow>(conn)
    .map(|rows| rows.into_iter().map(|row| row.name).collect())
    .map_err(|error| format!("Person skills query error: {error}"))
}

pub(crate) fn person_primary_team(
    conn: &mut PgConnection,
    person_id: Uuid,
) -> Result<Option<Uuid>, String> {
    diesel::sql_query(
        "SELECT team_id FROM people_team_members \
          WHERE person_id = $1 ORDER BY is_primary DESC, joined_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(person_id)
    .get_result::<TeamRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.team_id))
    .map_err(|error| format!("Person team query error: {error}"))
}

pub(crate) fn user_projects(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Vec<Uuid>, String> {
    diesel::sql_query(
        "SELECT project_id FROM project_members \
          WHERE user_id = $1 ORDER BY added_at ASC LIMIT 100",
    )
    .bind::<SqlUuid, _>(user_id)
    .load::<ProjectRow>(conn)
    .map(|rows| rows.into_iter().map(|row| row.project_id).collect())
    .map_err(|error| format!("Project membership query error: {error}"))
}

pub(crate) fn person_on_leave(
    conn: &mut PgConnection,
    branch_id: Uuid,
    person_id: Uuid,
    today: NaiveDate,
) -> Result<bool, String> {
    let row = diesel::sql_query(
        "SELECT EXISTS (SELECT 1 FROM people_time_off \
          WHERE person_id = $1 AND branch_id = $2 \
            AND lower(status) = 'approved' \
            AND start_date <= $3 AND end_date >= $3) AS found",
    )
    .bind::<SqlUuid, _>(person_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Date, _>(today)
    .get_result::<ExistsRow>(conn)
    .map_err(|error| format!("Time-off query error: {error}"))?;
    Ok(row.found)
}

pub(crate) fn default_candidate(user_id: Uuid) -> RedistributionCandidateInput {
    RedistributionCandidateInput {
        user_id,
        active: true,
        on_leave: false,
        skills: Vec::new(),
        skills_known: false,
        team_id: None,
        project_ids: Vec::new(),
        weekly_hours: None,
        committed_hours: None,
        available_hours: None,
        hours_before_deadline: None,
        active_work_unknown: true,
        same_branch: Some(true),
        blocked: false,
        circular_handoff: false,
    }
}

pub(crate) fn all_active_users(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Vec<Uuid>, String> {
    diesel::sql_query(
        "SELECT DISTINCT u.id \
           FROM people p \
           JOIN users u \
             ON u.id = p.user_id \
             OR (p.user_id IS NULL AND p.email IS NOT NULL \
                 AND lower(p.email) = lower(u.email)) \
          WHERE p.branch_id = $1 \
            AND p.is_active = true \
            AND u.is_active = true \
            AND u.id <> '00000000-0000-0000-0000-000000000000' \
            AND u.email NOT ILIKE 'guest\\_%@anonymous.local' \
          ORDER BY u.id ASC LIMIT 500",
    )
    .bind::<SqlUuid, _>(branch_id)
    .load::<UserIdRow>(conn)
    .map(|rows| rows.into_iter().map(|row| row.id).collect())
    .map_err(|error| format!("Active users query error: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_weekly_hours_stay_null_without_a_fabricated_40h_default() {
        assert_eq!(parse_weekly_hours(None), None);
        assert_eq!(parse_weekly_hours(Some("{}")), None);
        assert_eq!(parse_weekly_hours(Some("{\"weekly_hours\":0}")), None);
        assert_eq!(
            parse_weekly_hours(Some("{\"weekly_hours\":32}")),
            Some(32.0)
        );
        let candidate = default_candidate(Uuid::new_v4());
        assert_eq!(candidate.weekly_hours, None);
        assert_eq!(candidate.available_hours, None);
        assert!(candidate.active_work_unknown);
    }

    #[test]
    fn guest_and_zero_uuid_accounts_are_excluded_from_candidates() {
        assert!(is_guest_email("guest_abc@anonymous.local"));
        assert!(is_guest_email("GUEST_x@ANONYMOUS.LOCAL"));
        assert!(!is_guest_email("guest@anonymous.local"));
        assert!(!is_guest_email("ops@example.test"));
        let user = Uuid::new_v4();
        assert!(is_directory_excluded_user(
            Uuid::nil(),
            Some("ops@example.test")
        ));
        assert!(is_directory_excluded_user(
            user,
            Some("guest_123@anonymous.local")
        ));
        assert!(!is_directory_excluded_user(user, Some("ops@example.test")));
        assert!(!is_directory_excluded_user(user, None));
    }
}
