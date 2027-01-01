//! PostgreSQL concurrency coverage for signup owner membership (#4651).
//!
//! The test uses a disposable database URL and an isolated schema so the two
//! connections share real tables while leaving the rest of the database
//! untouched.

use super::allocation::ensure_owner_membership_for;
use diesel::connection::SimpleConnection;
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Uuid as SqlUuid};
use std::sync::{Arc, Barrier};
use uuid::Uuid;

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

fn open_in_schema(url: &str, schema: &str) -> PgConnection {
    let mut conn = PgConnection::establish(url).expect("connect to test database");
    conn.batch_execute(&format!("SET search_path TO {schema}"))
        .expect("set search path");
    conn
}

#[test]
#[ignore = "requires a disposable SIGNUP_TEST_DATABASE_URL"]
fn concurrent_last_user_seat_allows_only_one_owner_membership() {
    let url = std::env::var("SIGNUP_TEST_DATABASE_URL").expect("disposable PostgreSQL URL");
    let schema = format!("b3_owner_{}", Uuid::new_v4().simple());
    let mut admin = PgConnection::establish(&url).expect("connect to test database");
    admin
        .batch_execute(&format!(
            "CREATE SCHEMA {schema};
             SET search_path TO {schema};
             CREATE TABLE users(id uuid PRIMARY KEY);
             CREATE TABLE user_organizations(user_id uuid, org_id uuid, role text,
               is_default boolean, joined_at timestamptz);
             CREATE TABLE organization_invitations(org_id uuid, status text, expires_at timestamptz);
             CREATE TABLE branches(id uuid PRIMARY KEY, org_id uuid, is_active boolean,
               created_at timestamptz);
             CREATE TABLE billing_recurring(id uuid, org_id uuid, branch_id uuid, plan_key text,
               description text, amount numeric, status text, updated_at timestamptz,
               created_at timestamptz);"
        ))
        .expect("create isolated schema");

    let org_id = Uuid::new_v4();
    let branch_id = Uuid::new_v4();
    let user_a = Uuid::new_v4();
    let user_b = Uuid::new_v4();
    admin
        .batch_execute(&format!(
            "INSERT INTO users(id) VALUES ('{user_a}'), ('{user_b}');
             INSERT INTO branches(id, org_id, is_active, created_at) \
             VALUES ('{branch_id}', '{org_id}', true, now());"
        ))
        .expect("seed users and branch");

    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = [user_a, user_b]
        .into_iter()
        .map(|user_id| {
            let url = url.clone();
            let schema = schema.clone();
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                let mut conn = open_in_schema(&url, &schema);
                barrier.wait();
                ensure_owner_membership_for(&mut conn, user_id, org_id, Some(branch_id))
            })
        })
        .collect();
    let results: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().expect("membership thread"))
        .collect();
    let winners = results.iter().filter(|result| result.is_ok()).count();
    let losers = results.iter().filter(|result| result.is_err()).count();
    assert_eq!(
        (winners, losers),
        (1, 1),
        "Free plan has one user seat: {results:?}"
    );

    let winner = if results[0].is_ok() { user_a } else { user_b };
    let count: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS n FROM user_organizations WHERE org_id = $1",
    )
    .bind::<SqlUuid, _>(org_id)
    .get_result(&mut admin)
    .expect("count memberships");
    assert_eq!(count.n, 1);

    let mut replay = open_in_schema(&url, &schema);
    ensure_owner_membership_for(&mut replay, winner, org_id, Some(branch_id))
        .expect("replaying the winning owner membership stays idempotent");
    let count: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS n FROM user_organizations WHERE org_id = $1",
    )
    .bind::<SqlUuid, _>(org_id)
    .get_result(&mut admin)
    .expect("count memberships after replay");
    assert_eq!(count.n, 1);

    admin
        .batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
        .expect("drop isolated schema");
}
