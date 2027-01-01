//! Authoritative directory and weekly availability inputs for growth-plan
//! assignment. Caller-provided person facts are never used here.

use super::types::{GrowthPlanDraft, GrowthPlanError, PersonInput};
use diesel::prelude::*;
use diesel::sql_types::{Array, Bool, Double, Nullable, Text, Uuid as SqlUuid};
use diesel::PgConnection;
use uuid::Uuid;

#[derive(QueryableByName)]
struct LivePerson {
    #[diesel(sql_type = SqlUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    name: Option<String>,
    #[diesel(sql_type = Array<SqlUuid>)]
    unit_ids: Vec<Uuid>,
    #[diesel(sql_type = Text)]
    organization_role: String,
    #[diesel(sql_type = Bool)]
    unit_role_eligible: bool,
    #[diesel(sql_type = Nullable<Text>)]
    custom_fields: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    timezone: Option<String>,
    #[diesel(sql_type = Double)]
    leave_hours: f64,
    #[diesel(sql_type = Bool)]
    leave_hours_unknown: bool,
}

/// Load active users who are directory people and members of an included Goals
/// unit in this exact organization and branch. Missing hours, or approved leave
/// without an hours value, stays unknown so allocation cannot invent capacity.
pub(super) fn load(
    conn: &mut PgConnection,
    draft: &GrowthPlanDraft,
    week: chrono::NaiveDate,
) -> Result<Vec<PersonInput>, GrowthPlanError> {
    let unit_ids: Vec<Uuid> = draft
        .org_units
        .iter()
        .filter(|unit| unit.included && !unit.restricted)
        .map(|unit| unit.id)
        .collect();
    if unit_ids.is_empty() {
        return Ok(Vec::new());
    }

    let week_end = week + chrono::Duration::days(6);
    let rows = diesel::sql_query(
        r#"
WITH scoped_members AS (
    SELECT m.user_id,
           array_agg(DISTINCT m.unit_id ORDER BY m.unit_id) AS unit_ids,
           bool_and(lower(trim(m.role)) IN ('lead', 'member')) AS unit_role_eligible
      FROM okr_org_unit_members m
      JOIN okr_org_units ou ON ou.id = m.unit_id
     WHERE m.org_id = $1 AND m.branch_id = $2
       AND ou.org_id = $1 AND ou.branch_id = $2
       AND m.unit_id = ANY($3)
     GROUP BY m.user_id
)
SELECT u.id AS user_id,
       COALESCE(NULLIF(trim(concat_ws(' ', p.first_name, p.last_name)), ''), u.username) AS name,
       sm.unit_ids,
       lower(trim(COALESCE(uo.role, ''))) AS organization_role,
       sm.unit_role_eligible,
       p.custom_fields::text AS custom_fields,
       NULLIF(trim(p.timezone), '') AS timezone,
       COALESCE(time_off.leave_hours, 0)::float8 AS leave_hours,
       COALESCE(time_off.leave_hours_unknown, false) AS leave_hours_unknown
  FROM scoped_members sm
  JOIN users u ON u.id = sm.user_id AND u.is_active = true
  JOIN user_organizations uo ON uo.user_id = u.id AND uo.org_id = $1
  JOIN LATERAL (
      SELECT people.id, people.first_name, people.last_name,
             people.custom_fields, people.timezone
        FROM people
       WHERE people.org_id = $1 AND people.branch_id = $2
         AND people.is_active = true
         AND (people.user_id = u.id OR
              (people.user_id IS NULL AND people.email IS NOT NULL
               AND lower(people.email) = lower(u.email)))
       ORDER BY (people.user_id = u.id) DESC, people.updated_at DESC
       LIMIT 1
  ) p ON true
  LEFT JOIN LATERAL (
      SELECT SUM(
                 po.hours_requested::float8
                 * GREATEST(0, LEAST(po.end_date::date, $5::date)
                               - GREATEST(po.start_date::date, $4::date) + 1)::float8
                 / GREATEST(1, po.end_date::date - po.start_date::date + 1)::float8
             ) AS leave_hours,
             bool_or(po.hours_requested IS NULL) AS leave_hours_unknown
        FROM people_time_off po
       WHERE po.org_id = $1 AND po.branch_id = $2 AND po.person_id = p.id
         AND lower(trim(po.status)) = 'approved'
         AND po.start_date::date <= $5::date AND po.end_date::date >= $4::date
  ) time_off ON true
 ORDER BY u.id
"#,
    )
    .bind::<SqlUuid, _>(draft.org_id)
    .bind::<SqlUuid, _>(draft.branch_id)
    .bind::<Array<SqlUuid>, _>(&unit_ids)
    .bind::<diesel::sql_types::Date, _>(week)
    .bind::<diesel::sql_types::Date, _>(week_end)
    .load::<LivePerson>(conn)
    .map_err(GrowthPlanError::database)?;

    let unknown = unknown_workload(conn, draft, week)?;
    Ok(rows.into_iter().map(to_person_input).map(|mut person| {
        if unknown.contains(&person.user_id) {
            person.working_hours = None;
        }
        person
    }).collect())
}

// A scheduled task lacking an estimate cannot be priced into its week.
// An estimated but unscheduled commitment has no safe allocation week.
pub(super) fn unknown_workload(
    conn: &mut PgConnection,
    draft: &GrowthPlanDraft,
    week: chrono::NaiveDate,
) -> Result<std::collections::HashSet<Uuid>, GrowthPlanError> {
    #[derive(QueryableByName)]
    struct Owner {
        #[diesel(sql_type = SqlUuid)]
        assignee_id: Uuid,
    }
    let (excluded, _) = super::live_bookings::excluded_draft_ids(&draft.work_items);
    let owners = diesel::sql_query(
        "SELECT DISTINCT t.assignee_id FROM tasks t
         JOIN branches b ON b.id = t.branch_id AND b.is_active
         WHERE b.org_id = $1 AND t.branch_id = $2 AND t.assignee_id IS NOT NULL
           AND NOT (t.id = ANY($3))
           AND lower(trim(t.status)) NOT IN ('done','completed','cancelled','canceled','archived')
           AND ((t.due_date IS NULL AND t.estimated_hours > 0)
             OR (t.due_date::date BETWEEN $4 AND $4 + 6
                 AND (t.estimated_hours IS NULL OR t.estimated_hours <= 0
                      OR t.estimated_hours >= 'Infinity'::float8)))",
    )
    .bind::<SqlUuid, _>(draft.org_id)
    .bind::<SqlUuid, _>(draft.branch_id)
    .bind::<Array<SqlUuid>, _>(excluded.into_iter().collect::<Vec<_>>())
    .bind::<diesel::sql_types::Date, _>(week)
    .load::<Owner>(conn)
    .map_err(GrowthPlanError::database)?;
    Ok(owners.into_iter().map(|row| row.assignee_id).collect())
}

fn to_person_input(person: LivePerson) -> PersonInput {
    let working_hours = if person.leave_hours_unknown {
        None
    } else {
        parse_weekly_hours(person.custom_fields.as_deref())
    };
    PersonInput {
        user_id: person.user_id,
        name: person.name,
        active: Some(true),
        in_scope: Some(true),
        role_eligible: Some(
            person.unit_role_eligible && organization_role_eligible(&person.organization_role),
        ),
        unit_ids: person.unit_ids,
        working_hours,
        leave_hours: Some(person.leave_hours.max(0.0)),
        timezone: person.timezone,
        skills: Vec::new(),
    }
}

/// Match the authoritative People custom-field keys used by Tasks.
fn parse_weekly_hours(custom_fields: Option<&str>) -> Option<f64> {
    let value: serde_json::Value = serde_json::from_str(custom_fields?).ok()?;
    for key in ["weekly_hours", "working_hours", "hours_per_week"] {
        let Some(value) = value.get(key) else {
            continue;
        };
        let hours = value
            .as_f64()
            .or_else(|| value.as_str()?.trim().parse::<f64>().ok());
        if let Some(hours) = hours.filter(|hours| hours.is_finite() && *hours > 0.0) {
            return Some(hours);
        }
    }
    None
}

fn organization_role_eligible(role: &str) -> bool {
    !matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "" | "anonymous"
            | "guest"
            | "viewer"
            | "bot_viewer"
            | "observer"
            | "read_only_observer"
            | "restricted_viewer"
    )
}

#[cfg(test)]
mod tests {
    use super::{organization_role_eligible, parse_weekly_hours, to_person_input, LivePerson};
    use uuid::Uuid;

    #[test]
    fn weekly_hours_match_tasks_people_settings_and_unknown_stays_unknown() {
        assert_eq!(
            parse_weekly_hours(Some(r#"{"weekly_hours":40}"#)),
            Some(40.0)
        );
        assert_eq!(
            parse_weekly_hours(Some(r#"{"working_hours":"32.5"}"#)),
            Some(32.5)
        );
        assert_eq!(
            parse_weekly_hours(Some(r#"{"weekly_hours":0,"working_hours":36}"#)),
            Some(36.0)
        );
        assert_eq!(parse_weekly_hours(Some(r#"{"hours_per_week":0}"#)), None);
        assert_eq!(parse_weekly_hours(Some("{}")), None);
        assert_eq!(parse_weekly_hours(None), None);
    }

    #[test]
    fn read_only_organization_roles_are_not_assignment_eligible() {
        for role in ["viewer", "guest", "observer", "restricted_viewer", ""] {
            assert!(!organization_role_eligible(role), "{role}");
        }
        assert!(organization_role_eligible("member"));
        assert!(organization_role_eligible("manager"));
    }

    #[test]
    fn unknown_leave_prevents_capacity_fallback_and_scoped_units_are_retained() {
        let person = to_person_input(LivePerson {
            user_id: Uuid::new_v4(),
            name: Some("Casey Member".into()),
            unit_ids: vec![Uuid::new_v4(), Uuid::new_v4()],
            organization_role: "member".into(),
            unit_role_eligible: true,
            custom_fields: Some(r#"{"weekly_hours":40}"#.into()),
            timezone: Some("America/Sao_Paulo".into()),
            leave_hours: 0.0,
            leave_hours_unknown: true,
        });
        assert_eq!(person.working_hours, None);
        assert_eq!(person.leave_hours, Some(0.0));
        assert_eq!(person.unit_ids.len(), 2);
        assert_eq!(person.timezone.as_deref(), Some("America/Sao_Paulo"));
        assert_eq!(person.active, Some(true));
        assert_eq!(person.in_scope, Some(true));
        assert_eq!(person.role_eligible, Some(true));
    }
}
