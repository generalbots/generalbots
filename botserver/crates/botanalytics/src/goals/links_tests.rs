//! Offline contract tests for the goal picker endpoints (#3218).
//!
//! No database: the parser, the visibility rule and the SQL statement shapes
//! are exercised directly. `entity_links` belongs to migration `6.9.15`, so the
//! attach/unlink round trip is asserted on the two constants the handlers bind
//! with the same parameter order — that is the pair that must agree.

use super::*;

fn goal_id() -> Uuid {
    Uuid::from_u128(0x90a1_b2c3)
}

#[test]
fn compact_and_link_subjects_parse_to_the_same_activity() {
    let compact = parse_subject("ticket:T-42").expect("compact subject");
    let link = parse_subject("gb://ticket/T-42").expect("link subject");
    assert_eq!(compact, link);
    assert_eq!(compact.kind, "ticket");
    assert_eq!(compact.id, "T-42");
    assert_eq!(compact.compact(), "ticket:T-42");
}

#[test]
fn every_first_wave_surface_is_a_supported_subject() {
    for kind in [
        "contact", "person", "deal", "lead", "account", "task", "ticket", "message", "event",
        "document", "sheet", "project", "product", "branch", "supplier",
    ] {
        let subject = parse_subject(&format!("{kind}:abc")).expect("supported kind");
        assert_eq!(subject.kind, kind);
    }
}

#[test]
fn goals_are_not_activities_and_unknown_kinds_are_refused() {
    for raw in [
        "goal:1",
        "key_result:1",
        "objective:1",
        "reminder:1",
        "http://example.test/x",
        "gb://ticket",
        "ticket:",
        "ticket:../etc/passwd",
        "ticket:a b",
        "ticket:ok<script>",
    ] {
        assert!(parse_subject(raw).is_err(), "{raw} must be refused");
    }
    let long = format!("ticket:{}", "a".repeat(MAX_ID_LEN + 1));
    assert!(parse_subject(&long).is_err(), "over-long id refused");
}

#[test]
fn titles_are_clamped_and_never_empty() {
    assert_eq!(stored_title(None, "ticket"), "ticket");
    assert_eq!(stored_title(Some("   "), "task"), "task");
    assert_eq!(stored_title(Some(" Q3 rollout "), "ticket"), "Q3 rollout");
    let long = "x".repeat(MAX_TITLE_LEN * 2);
    assert_eq!(
        stored_title(Some(&long), "ticket").chars().count(),
        MAX_TITLE_LEN
    );
}

#[test]
fn an_attach_request_needs_both_a_subject_and_a_goal() {
    let goal = goal_id().to_string();
    assert!(parse_pair("ticket:T-1", &goal).is_ok());
    assert!(parse_pair("gb://event/evt-1", &goal).is_ok());
    assert!(parse_pair("ticket:T-1", "not-a-uuid").is_err());
    assert!(parse_pair("nope:T-1", &goal).is_err());
}

#[test]
fn a_private_goal_is_never_offered_to_a_colleague() {
    let owner = Uuid::from_u128(0x1111);
    let colleague = Uuid::from_u128(0x2222);
    let owner_ids = [owner];
    let colleague_ids = [colleague];

    assert!(!goal_visible_to(owner, "private", &colleague_ids, false));
    assert!(goal_visible_to(owner, "private", &owner_ids, false));
    // Admin status never grants access to another owner’s private goal.
    assert!(!goal_visible_to(owner, "private", &colleague_ids, true));
    assert!(goal_visible_to(owner, "private", &owner_ids, true));
}

#[test]
fn team_and_organization_goals_are_offered_to_the_branch() {
    let owner = Uuid::from_u128(0x1111);
    let colleague = [Uuid::from_u128(0x2222)];
    assert!(goal_visible_to(owner, "team", &colleague, false));
    assert!(goal_visible_to(owner, "organization", &colleague, false));
}

#[test]
fn upsert_and_unlink_bind_the_same_pair_in_the_same_order() {
    // Attach: $1 org, $2 kind, $3 id, $4 source title, $5 target kind,
    // $6 goal id, $7 goal title, $8 actor.
    for slot in ["$1", "$2", "$3", "$4", "$5", "$6", "$7", "$8"] {
        assert!(
            LINK_UPSERT_SQL.contains(slot),
            "upsert must bind {slot}: {LINK_UPSERT_SQL}"
        );
    }
    assert!(LINK_UPSERT_SQL.contains("ON CONFLICT"));
    assert!(
        LINK_UPSERT_SQL.contains("DO NOTHING"),
        "attach is idempotent"
    );

    // Unlink: the same $2/$3 activity and $4 goal, in either direction.
    assert!(LINK_DELETE_SQL.contains("DELETE FROM entity_links"));
    assert!(LINK_DELETE_SQL.contains("source_kind = $2 AND source_id = $3"));
    assert!(LINK_DELETE_SQL.contains("target_kind = $2 AND target_id = $3"));
    assert!(LINK_DELETE_SQL.contains("target_id = $4"));
    assert!(
        !LINK_DELETE_SQL.contains("okr_") && !LINK_DELETE_SQL.contains("DELETE FROM tasks"),
        "unlink removes only the link row, never the activity"
    );
}

#[test]
fn reads_are_tenant_scoped_and_cover_both_link_directions() {
    assert!(LINKS_FOR_SUBJECT_SQL.contains("org_id = $1"));
    assert!(LINKS_FOR_SUBJECT_SQL.contains("source_kind = $2 AND source_id = $3"));
    assert!(LINKS_FOR_SUBJECT_SQL.contains("target_kind = $2 AND target_id = $3"));
    assert!(LINKS_FOR_SUBJECT_SQL.contains("UNION ALL"));
    assert!(
        LINKS_FOR_SUBJECT_SQL.contains("'goal'"),
        "only goals are chips"
    );
}

#[test]
fn no_sql_constant_interpolates_a_value() {
    for sql in [LINKS_FOR_SUBJECT_SQL, LINK_UPSERT_SQL, LINK_DELETE_SQL] {
        assert!(!sql.contains('{'), "no format interpolation: {sql}");
        assert!(!sql.contains("format!"), "no format interpolation: {sql}");
    }
}

#[test]
#[ignore = "requires GOALS_TEST_DATABASE_URL for temporary PostgreSQL tables"]
fn cached_link_titles_cannot_reveal_private_missing_or_sibling_goals() {
    use diesel::connection::SimpleConnection;
    let url = std::env::var("GOALS_TEST_DATABASE_URL").expect("test database");
    let mut db = diesel::PgConnection::establish(&url).expect("connect");
    db.batch_execute("SET search_path TO pg_temp;
        CREATE TEMP TABLE okr_objectives (
            id uuid, org_id uuid, branch_id uuid, owner_id uuid, visibility text, title text);
        CREATE TEMP TABLE entity_links (
            org_id uuid, source_kind text, source_id text, source_title text,
            target_kind text, target_id text, target_title text, created_at timestamptz DEFAULT NOW());
        INSERT INTO okr_objectives VALUES
            (gen_random_uuid(),gen_random_uuid(),gen_random_uuid(),gen_random_uuid(),'private','Current title');
        INSERT INTO entity_links (org_id,source_kind,source_id,target_kind,target_id,target_title)
            SELECT org_id,'task','T-42','goal',id::text,'Cached title' FROM okr_objectives;
        INSERT INTO entity_links (org_id,source_kind,source_id,source_title,target_kind,target_id)
            SELECT org_id,'goal',gen_random_uuid()::text,'Deleted title','task','T-42' FROM okr_objectives;")
        .expect("temporary link data");
    let (id, org, branch, alice) = okr_objectives::table
        .select((
            okr_objectives::id,
            okr_objectives::org_id,
            okr_objectives::branch_id,
            okr_objectives::owner_id,
        ))
        .first::<(Uuid, Uuid, Uuid, Uuid)>(&mut db)
        .expect("scope");
    let bob = Uuid::new_v4();
    let subject = parse_subject("task:T-42").expect("subject");
    for visibility in ["private", "Private"] {
        diesel::update(okr_objectives::table)
            .set(okr_objectives::visibility.eq(visibility))
            .execute(&mut db)
            .expect("visibility");
        assert!(load_goals(&mut db, &[bob], org, branch, true, &subject)
            .expect("non-owner admin")
            .is_empty());
        assert!(matches!(
            visible_objective_title(&mut db, org, branch, id, &[bob], true),
            Err(GoalsError::NotFound(_))
        ));
    }
    let visible = load_goals(&mut db, &[alice], org, branch, false, &subject).expect("owner");
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].title, "Current title");
    assert!(load_goals(&mut db, &[bob], org, branch, false, &subject)
        .expect("other")
        .is_empty());
    assert!(
        load_goals(&mut db, &[alice], org, Uuid::new_v4(), true, &subject)
            .expect("sibling")
            .is_empty()
    );
    assert!(matches!(
        visible_objective_title(&mut db, org, branch, id, &[bob], false),
        Err(GoalsError::NotFound(_))
    ));
}
