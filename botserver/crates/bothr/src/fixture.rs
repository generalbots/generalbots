//! #4747 — deterministic, idempotent HR sample fixture scoped to one branch.
//!
//! The fixture uses reserved example.com contacts and contains no real PII,
//! outbound sends, payments, VM starts or paid model calls. Re-running only
//! fills missing rows; natural keys prevent duplicates within the branch.

use crate::fixture_rows::{
    ensure_application, ensure_attendance, ensure_benefit, ensure_employee, ensure_goal,
    ensure_onboarding, ensure_participant, ensure_time_off, ensure_vacancy, find_id,
    ParticipantSeed,
};
use crate::review_progress::ensure_review_schema_on;
use diesel::RunQueryDsl;
use uuid::Uuid;

pub(crate) const SAMPLE_EMPLOYEES: [(&str, &str, &str, &str, &str, &str, &str); 5] = [
    ("Alex Morgan", "alex.morgan@example.com", "engineering", "Engineering Manager", "active", "remote", "full-time"),
    ("Jordan Lee", "jordan.lee@example.com", "engineering", "Software Engineer", "active", "sao-paulo", "full-time"),
    ("Taylor Brooks", "taylor.brooks@example.com", "sales", "Account Executive", "active", "rio", "full-time"),
    ("Casey Rivera", "casey.rivera@example.com", "sales", "Sales Manager", "active", "new-york", "full-time"),
    ("Morgan Patel", "morgan.patel@example.com", "sales", "Sales Analyst", "on_leave", "remote", "part-time"),
];

pub(crate) const SAMPLE_VACANCY: (&str, &str) = ("Sample Product Analyst", "engineering");
pub(crate) const SAMPLE_APPLICATIONS: [(&str, &str, &str); 2] = [
    ("Jamie Carter", "jamie.carter@example.com", "received"),
    ("Riley Chen", "riley.chen@example.com", "screening"),
];

fn employee_at(employees: &[Uuid], index: usize) -> Result<Uuid, String> {
    employees
        .get(index)
        .copied()
        .ok_or_else(|| format!("fixture employee {} missing", index + 1))
}

/// Seed (or complete) the deterministic HR sample fixture for one branch.
pub fn seed_sample_fixture(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<(), String> {
    ensure_review_schema_on(conn).map_err(|error| error.1)?;
    let mut employees = Vec::with_capacity(SAMPLE_EMPLOYEES.len());
    for spec in &SAMPLE_EMPLOYEES {
        employees.push(ensure_employee(conn, branch, spec)?);
    }
    let vacancy = ensure_vacancy(conn, branch)?;
    let first = employee_at(&employees, 0)?;
    let second = employee_at(&employees, 1)?;
    let third = employee_at(&employees, 2)?;
    let fourth = employee_at(&employees, 3)?;
    let fifth = employee_at(&employees, 4)?;
    for spec in &SAMPLE_APPLICATIONS {
        ensure_application(conn, branch, vacancy, spec)?;
    }
    for employee in employees.iter().take(3) {
        ensure_attendance(conn, branch, *employee)?;
    }
    ensure_time_off(conn, branch, fifth)?;
    ensure_benefit(conn, branch)?;
    ensure_onboarding(conn, branch, second)?;

    let cycle_name = "Sample Review Cycle";
    let cycle = match find_id(
        conn,
        "SELECT id FROM hr_review_cycles WHERE branch_id = $1 AND name = $2 LIMIT 1",
        branch,
        cycle_name,
    )? {
        Some(id) => id,
        None => {
            let id = Uuid::new_v4();
            diesel::sql_query(
                "INSERT INTO hr_review_cycles
                    (id, name, start_date, end_date, status, completed, total, branch_id, updated_at)
                 VALUES ($1, $2, CURRENT_DATE - 30, CURRENT_DATE + 60, 'active', 0, 5, $3, NOW())",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Text, _>(cycle_name)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .execute(conn)
            .map_err(|error| error.to_string())?;
            id
        }
    };
    let participants = [
        ParticipantSeed {
            employee: first,
            stage: "manager_review",
            self_text: "Delivered onboarding improvements and mentored the team.",
            feedback_text: "Strong cross-team impact this cycle.",
            self_rating: Some(4),
            manager_rating: Some(4),
            agreement: "none",
            acknowledge: false,
            revision: false,
        },
        ParticipantSeed {
            employee: second,
            stage: "completed",
            self_text: "Shipped the billing integration.",
            feedback_text: "Outstanding delivery and quality.",
            self_rating: Some(4),
            manager_rating: Some(5),
            agreement: "agree",
            acknowledge: true,
            revision: false,
        },
        ParticipantSeed {
            employee: third,
            stage: "revision_requested",
            self_text: "Expanded key accounts.",
            feedback_text: "",
            self_rating: Some(3),
            manager_rating: None,
            agreement: "none",
            acknowledge: false,
            revision: true,
        },
        ParticipantSeed {
            employee: fourth,
            stage: "self_assessment",
            self_text: "",
            feedback_text: "",
            self_rating: None,
            manager_rating: None,
            agreement: "none",
            acknowledge: false,
            revision: false,
        },
        ParticipantSeed {
            employee: fifth,
            stage: "manager_review",
            self_text: "Improved weekly pipeline reporting.",
            feedback_text: "Clear analysis and reliable follow-through.",
            self_rating: Some(4),
            manager_rating: Some(4),
            agreement: "none",
            acknowledge: false,
            revision: false,
        },
    ];
    for seed in &participants {
        ensure_participant(conn, branch, cycle, seed)?;
    }
    diesel::sql_query(
        "UPDATE hr_review_cycles c SET
            completed = (SELECT count(*) FROM hr_review_participants p
                          WHERE p.branch_id = c.branch_id AND p.cycle_id = c.id
                            AND p.stage = 'completed'),
            total = (SELECT count(*) FROM hr_employees e
                      WHERE e.branch_id = c.branch_id AND e.status IN ('active', 'on_leave')),
            updated_at = NOW()
         WHERE c.branch_id = $1 AND c.id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(cycle)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    ensure_goal(
        conn,
        branch,
        first,
        "Sample onboarding goal",
        60,
        60,
    )?;
    ensure_goal(
        conn,
        branch,
        third,
        "Sample hiring goal",
        30,
        90,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn sample_fixture_covers_the_mvp_shape_without_duplicates() {
        assert_eq!(SAMPLE_EMPLOYEES.len(), 5);
        let departments: BTreeSet<&str> = SAMPLE_EMPLOYEES
            .iter()
            .map(|row| row.2)
            .collect();
        assert_eq!(departments.len(), 2);
        assert_eq!(SAMPLE_APPLICATIONS.len(), 2);
        let emails: BTreeSet<&str> = SAMPLE_EMPLOYEES
            .iter()
            .map(|row| row.1)
            .chain(SAMPLE_APPLICATIONS.iter().map(|row| row.1))
            .collect();
        assert_eq!(emails.len(), 7);
        assert!(emails.iter().all(|email| email.ends_with("@example.com")));
        assert_eq!(SAMPLE_VACANCY.1, "engineering");
    }
}
