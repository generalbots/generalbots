//! Deterministic, idempotent sample fixture for the People MVP and the CSV
//! import template. Every row is keyed by a UUIDv5 derived from the branch id
//! and a stable key, and every lookup is branch-scoped, so a rerun (or a
//! second branch) can never duplicate or cross-tenant rows.

use super::*;
use axum::response::{IntoResponse, Response};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::Uuid as SqlUuid;

use crate::fixture_rows::*;

#[derive(Debug, QueryableByName)]
pub(crate) struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    pub(crate) id: Uuid,
}

#[derive(Debug, QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    id: i64,
}

pub(crate) fn fixture_id(branch_id: Uuid, kind: &str, key: &str) -> Uuid {
    Uuid::new_v5(
        &branch_id,
        format!("gb-people-fixture:{kind}:{key}").as_bytes(),
    )
}

pub(crate) fn db_err(context: &str, error: diesel::result::Error) -> String {
    format!("people fixture {context}: {error}")
}

/// Seed the deterministic People MVP sample rows for one branch.
///
/// Safe to call repeatedly: rows are looked up by branch + natural key or
/// inserted with a branch-derived UUIDv5 under `ON CONFLICT DO NOTHING`.
/// Returns the number of rows inserted by this call.
pub fn seed_people_fixture(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
) -> Result<usize, String> {
    if branch_id.is_nil() {
        return Ok(0);
    }
    conn.transaction::<usize, Box<dyn std::error::Error>, _>(|tx| {
        Ok(seed_rows(tx, org_id, bot_id, branch_id, user_id)?)
    })
    .map_err(|error| error.to_string())
}

// The two link tables inherit their branch from the parent row.
fn count_rows(conn: &mut PgConnection, branch_id: Uuid) -> Result<i64, String> {
    sql_query(
        "SELECT (SELECT count(*) FROM people WHERE branch_id = $1) +
                (SELECT count(*) FROM people_departments WHERE branch_id = $1) +
                (SELECT count(*) FROM people_skills WHERE branch_id = $1) +
                (SELECT count(*) FROM people_teams WHERE branch_id = $1) +
                (SELECT count(*) FROM people_team_members m JOIN people_teams t ON t.id = m.team_id
                 WHERE t.branch_id = $1) +
                (SELECT count(*) FROM people_org_chart WHERE branch_id = $1) +
                (SELECT count(*) FROM people_person_skills s JOIN people p ON p.id = s.person_id
                 WHERE p.branch_id = $1) +
                (SELECT count(*) FROM people_time_off WHERE branch_id = $1) +
                (SELECT count(*) FROM xrm_contacts WHERE branch_id = $1) +
                (SELECT count(*) FROM xrm_activities WHERE branch_id = $1) AS id",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<CountRow>(conn)
    .map(|row| row.id)
    .map_err(|error| db_err("count rows", error))
}

fn seed_rows(
    conn: &mut PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
) -> Result<usize, String> {
    let before = count_rows(conn, branch_id)?;
    let alice = ensure_person(
        conn, org_id, bot_id, branch_id, user_id, "alice", "Alice", "Sample",
        "alice@sample.com", "People Operations Lead", "Engineering", None,
    )?;
    let bruno = ensure_person(
        conn, org_id, bot_id, branch_id, user_id, "bruno", "Bruno", "Demo",
        "bruno@sample.com", "Product Manager", "Marketing", Some(alice),
    )?;
    let carla = ensure_person(
        conn, org_id, bot_id, branch_id, user_id, "carla", "Carla", "Test",
        "carla@sample.com", "Designer", "Engineering", Some(alice),
    )?;

    let _ = ensure_department(
        conn, org_id, bot_id, branch_id, "engineering", "Engineering", "ENG", Some(alice),
    )?;
    let _ = ensure_department(
        conn, org_id, bot_id, branch_id, "marketing", "Marketing", "MKT", Some(bruno),
    )?;

    let rust = ensure_skill(conn, org_id, bot_id, branch_id, "rust", "Rust", "Engineering")?;
    let leadership = ensure_skill(
        conn, org_id, bot_id, branch_id, "leadership", "Team Leadership", "Management",
    )?;
    let product = ensure_skill(
        conn, org_id, bot_id, branch_id, "product", "Product Discovery", "Product",
    )?;

    let platform = ensure_team(
        conn, org_id, bot_id, branch_id, "platform", "Platform",
        "Engineering platform team", Some(alice), "#2563EB",
    )?;
    let growth = ensure_team(
        conn, org_id, bot_id, branch_id, "growth", "Growth",
        "Marketing and product growth team", Some(bruno), "#059669",
    )?;
    ensure_team_member(conn, branch_id, platform, alice, "Lead", true, "platform-alice")?;
    ensure_team_member(conn, branch_id, platform, carla, "Member", false, "platform-carla")?;
    ensure_team_member(conn, branch_id, growth, bruno, "Lead", true, "growth-bruno")?;

    ensure_chart_entry(conn, org_id, bot_id, branch_id, "alice", alice, None, "People Operations Lead", 1, 0)?;
    ensure_chart_entry(conn, org_id, bot_id, branch_id, "bruno", bruno, Some(alice), "Product Manager", 2, 1)?;
    ensure_chart_entry(conn, org_id, bot_id, branch_id, "carla", carla, Some(alice), "Designer", 2, 2)?;

    ensure_person_skill(conn, branch_id, alice, leadership, "alice-leadership")?;
    ensure_person_skill(conn, branch_id, bruno, product, "bruno-product")?;
    ensure_person_skill(conn, branch_id, carla, rust, "carla-rust")?;

    ensure_time_off(conn, org_id, bot_id, branch_id, "bruno-vacation", bruno, "pending", None)?;
    // approved_by references people.id, whereas activity owners reference users.id.
    ensure_time_off(conn, org_id, bot_id, branch_id, "carla-vacation", carla, "approved", Some(alice))?;

    // The legacy xrm_contacts.org_id foreign key points to branches.id.
    // Activity rows still reference organizations.org_id.
    let john = ensure_contact(
        conn, branch_id, bot_id, branch_id, user_id, "john", "John", "Doe",
        "john.doe@sample1.example.com", "Sample1 Company", "CTO",
    )?;
    let jane = ensure_contact(
        conn, branch_id, bot_id, branch_id, user_id, "jane", "Jane", "Roe",
        "jane.roe@sample2.example.com", "Sample2 Company", "Head of Ops",
    )?;

    ensure_activity(
        conn, org_id, bot_id, branch_id, user_id, "email-john", john, "email",
        "Follow up on proposal", "Sent the proposal summary.",
        None, Some("2026-08-12T15:30:00Z"), Some("Replied"),
    )?;
    ensure_activity(
        conn, org_id, bot_id, branch_id, user_id, "call-john", john, "call",
        "Discovery call", "Discussed rollout timeline.",
        None, Some("2026-08-05T10:00:00Z"), Some("Interested"),
    )?;
    ensure_activity(
        conn, org_id, bot_id, branch_id, user_id, "meeting-jane", jane, "meeting",
        "Product demo", "Demo the People workspace.",
        Some("2026-08-20T14:00:00Z"), None, None,
    )?;
    ensure_activity(
        conn, org_id, bot_id, branch_id, user_id, "note-jane", jane, "note",
        "Pilot scope", "Pilot starts with two teams.",
        None, Some("2026-08-08T09:15:00Z"), Some("Done"),
    )?;

    let after = count_rows(conn, branch_id)?;
    Ok((after - before).max(0) as usize)
}

/// Deterministic CSV template accepted by the People import flow.
pub const SAMPLE_IMPORT_CSV: &str = "first_name,last_name,email,phone,company,job_title\r\n\
Ada,Example,ada.example@example.invalid,+1 555 0101,Example Co,Analyst\r\n\
Linus,Example,linus.example@example.invalid,+1 555 0102,Example Co,Engineer\r\n";

/// `GET /api/people/import-sample.csv` — downloadable import fixture.
pub async fn import_sample_csv() -> Response {
    (
        [
            (
                axum::http::header::CONTENT_TYPE,
                "text/csv; charset=utf-8".to_string(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"people-import-sample.csv\"".to_string(),
            ),
        ],
        SAMPLE_IMPORT_CSV,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_ids_are_deterministic_and_branch_scoped() {
        let branch = Uuid::new_v4();
        let other = Uuid::new_v4();
        assert_eq!(fixture_id(branch, "team", "platform"), fixture_id(branch, "team", "platform"));
        assert_ne!(fixture_id(branch, "team", "platform"), fixture_id(other, "team", "platform"));
        assert_ne!(fixture_id(branch, "team", "platform"), fixture_id(branch, "skill", "platform"));
    }

    #[test]
    fn sample_csv_has_header_and_rows() {
        let lines: Vec<&str> = SAMPLE_IMPORT_CSV.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("first_name,last_name,email"));
        assert!(lines[1].contains("ada.example@example.invalid"));
    }
}
