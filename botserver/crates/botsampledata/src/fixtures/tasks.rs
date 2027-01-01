//! Deterministic Tasks redistribution fixture (#4311).
//!
//! Seeds one branch-scoped overdue task (6h estimated, 2h logged -> 4h
//! remaining, requiring `skill:safety`) and four directory candidates with
//! deterministic capacity, skills and leave:
//!
//! * `backup-five` — 5h weekly capacity, `safety` skill, no leave.
//! * `backup-three` — 3h weekly capacity, `safety` skill, no leave.
//! * `on-leave` — 8h weekly capacity, `safety` skill, approved leave today.
//! * `unskilled` — 8h weekly capacity, `design` skill only.
//!
//! The task is assigned to the branch sample actor, who is also linked to the
//! first synthetic Time Clock employee by `bottimeclock::seed_timeclock_fixture`
//! (`timeclock_employee_links`, key `employee-link-1`), so the task inspector
//! can start/switch/stop allocation live. Every row id is a branch-scoped
//! UUIDv5 with `ON CONFLICT (id) DO NOTHING`; no external service is called.

use super::{require_tables, row_id, FixtureRow, FixtureScope};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Text, Uuid as SqlUuid};
use serde_json::json;
use uuid::Uuid;

pub const TABLES: &[&str] = &[
    "people",
    "people_skills",
    "people_person_skills",
    "people_time_off",
    "tasks",
];
pub const PLANNED_ROWS: usize = 12;

pub const TASK_KEY: &str = "redistribution-six-hour";
pub const SKILL_SAFETY: &str = "safety";
pub const SKILL_DESIGN: &str = "design";

struct BackupRole {
    key: &'static str,
    first: &'static str,
    last: &'static str,
    skill: &'static str,
    weekly_hours: i32,
    on_leave: bool,
}

const BACKUP_ROLES: &[BackupRole] = &[
    BackupRole {
        key: "backup-five",
        first: "Sample",
        last: "Backup Five",
        skill: SKILL_SAFETY,
        weekly_hours: 5,
        on_leave: false,
    },
    BackupRole {
        key: "backup-three",
        first: "Sample",
        last: "Backup Three",
        skill: SKILL_SAFETY,
        weekly_hours: 3,
        on_leave: false,
    },
    BackupRole {
        key: "on-leave",
        first: "Sample",
        last: "On Leave",
        skill: SKILL_SAFETY,
        weekly_hours: 8,
        on_leave: true,
    },
    BackupRole {
        key: "unskilled",
        first: "Sample",
        last: "Unskilled",
        skill: SKILL_DESIGN,
        weekly_hours: 8,
        on_leave: false,
    },
];

#[derive(diesel::QueryableByName)]
struct UserRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

fn candidate_users(
    conn: &mut PgConnection,
    org_id: Uuid,
    owner_id: Uuid,
) -> Result<Vec<Uuid>, String> {
    sql_query(
        "SELECT u.id FROM users u \
           JOIN user_organizations m ON m.user_id = u.id \
          WHERE m.org_id = $1 \
            AND u.is_active = true \
            AND u.id <> $2 \
            AND u.email NOT ILIKE 'guest\\_%@anonymous.local' \
          ORDER BY u.id ASC LIMIT 4",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(owner_id)
    .load::<UserRow>(conn)
    .map(|rows| rows.into_iter().map(|row| row.id).collect())
    .map_err(|error| format!("tasks fixture candidate users: {error}"))
}

fn ensure_skill(
    conn: &mut PgConnection,
    scope: &FixtureScope,
    rows: &mut Vec<FixtureRow>,
    key: &str,
    name: &str,
    category: &str,
) -> Result<Uuid, String> {
    let skill_id = row_id(scope.branch_id, "tasks", key);
    sql_query(
        "INSERT INTO people_skills \
         (id, org_id, bot_id, name, category, description, is_active, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, 'Synthetic Tasks redistribution fixture', true, NOW(), $6) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(skill_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(category)
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|error| format!("tasks fixture skill {key}: {error}"))?;
    rows.push(FixtureRow {
        table: "people_skills",
        id: skill_id,
    });
    Ok(skill_id)
}

pub fn seed(conn: &mut PgConnection, scope: &FixtureScope) -> Result<Vec<FixtureRow>, String> {
    require_tables(conn, TABLES)?;
    let branch = scope.branch_id;
    let suffix = crate::branch::branch_suffix(branch);
    let users = candidate_users(conn, scope.org_id, scope.user_id)?;
    let mut rows = Vec::with_capacity(PLANNED_ROWS);

    let safety_skill = ensure_skill(
        conn,
        scope,
        &mut rows,
        "skill-safety",
        SKILL_SAFETY,
        "Operations",
    )?;
    let design_skill = ensure_skill(
        conn,
        scope,
        &mut rows,
        "skill-design",
        SKILL_DESIGN,
        "Design",
    )?;

    for (role, user_id) in BACKUP_ROLES.iter().zip(users.iter().copied()) {
        let person_id = row_id(branch, "tasks", &format!("person-{}", role.key));
        let email = format!("gb-tasks-{}-{}@example.invalid", role.key, suffix);
        let custom_fields = json!({
            "weekly_hours": role.weekly_hours,
            "fixture": "tasks-redistribution"
        })
        .to_string();
        sql_query(
            "INSERT INTO people \
             (id, org_id, bot_id, branch_id, user_id, first_name, last_name, email, phone, \
              job_title, department, office_location, hire_date, timezone, locale, skills, \
              social_links, custom_fields, is_active, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NULL, 'Sample Operations Backup', \
                     'Operations', 'Remote', '2024-03-01', 'UTC', 'en-US', ARRAY[$9]::text[], \
                     '{}'::jsonb, $10::jsonb, true, NOW(), NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(person_id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(user_id)
        .bind::<Text, _>(role.first)
        .bind::<Text, _>(role.last)
        .bind::<Text, _>(&email)
        .bind::<Text, _>(role.skill)
        .bind::<Text, _>(&custom_fields)
        .execute(conn)
        .map_err(|error| format!("tasks fixture person {}: {error}", role.key))?;
        rows.push(FixtureRow {
            table: "people",
            id: person_id,
        });

        let skill_id = if role.skill == SKILL_SAFETY {
            safety_skill
        } else {
            design_skill
        };
        let person_skill_id = row_id(branch, "tasks", &format!("person-skill-{}", role.key));
        sql_query(
            "INSERT INTO people_person_skills \
             (id, person_id, skill_id, proficiency_level, years_experience, created_at) \
             VALUES ($1, $2, $3, 4, 3.0, NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(person_skill_id)
        .bind::<SqlUuid, _>(person_id)
        .bind::<SqlUuid, _>(skill_id)
        .execute(conn)
        .map_err(|error| format!("tasks fixture person skill {}: {error}", role.key))?;
        rows.push(FixtureRow {
            table: "people_person_skills",
            id: person_skill_id,
        });

        if role.on_leave {
            let time_off_id = row_id(branch, "tasks", "time-off-on-leave");
            sql_query(
                "INSERT INTO people_time_off \
                 (id, org_id, bot_id, person_id, time_off_type, status, start_date, end_date, \
                  hours_requested, reason, approved_by, approved_at, notes, created_at, \
                  updated_at, branch_id) \
                 VALUES ($1, $2, $3, $4, 'vacation', 'approved', CURRENT_DATE - 1, \
                         CURRENT_DATE + 7, 40, 'Synthetic approved leave for redistribution UAT', \
                         NULL, NOW(), NULL, NOW(), NOW(), $5) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(time_off_id)
            .bind::<SqlUuid, _>(scope.org_id)
            .bind::<SqlUuid, _>(scope.bot_id)
            .bind::<SqlUuid, _>(person_id)
            .bind::<SqlUuid, _>(branch)
            .execute(conn)
            .map_err(|error| format!("tasks fixture leave {}: {error}", role.key))?;
            rows.push(FixtureRow {
                table: "people_time_off",
                id: time_off_id,
            });
        }
    }

    let task_id = row_id(branch, "tasks", TASK_KEY);
    sql_query(
        "INSERT INTO tasks \
         (id, title, description, status, priority, assignee_id, reporter_id, project_id, \
          due_date, tags, dependencies, estimated_hours, actual_hours, progress, branch_id, \
          created_at, updated_at) \
         VALUES ($1, 'Sample six-hour task with two hours logged', \
                 'Synthetic redistribution UAT task: 4h remaining, requires safety skill; backups have 5h/3h, one approved leave and one missing skill.', \
                 'in_progress', 'high', $2, $2, NULL, NOW() - INTERVAL '3 days', \
                 ARRAY['gb-sample','skill:safety']::text[], ARRAY[]::uuid[], 6, 2, 33, $3, \
                 NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|error| format!("tasks fixture redistribution task: {error}"))?;
    rows.push(FixtureRow {
        table: "tasks",
        id: task_id,
    });

    Ok(rows)
}

/// Pure helper used by offline tests to document the planned candidate shape.
pub fn candidate_roles() -> Vec<(&'static str, i32, bool, &'static str)> {
    BACKUP_ROLES
        .iter()
        .map(|role| (role.key, role.weekly_hours, role.on_leave, role.skill))
        .collect()
}
