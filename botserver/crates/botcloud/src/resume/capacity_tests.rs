//! PostgreSQL coverage for signup capacity accounting (#4653).
use super::active_plan_accounts;
use diesel::{connection::SimpleConnection, Connection, PgConnection};

#[test]
#[ignore = "requires a disposable SIGNUP_TEST_DATABASE_URL"]
fn branch_only_contracts_count_once_and_default_org_is_excluded() {
    let url = std::env::var("SIGNUP_TEST_DATABASE_URL").expect("disposable PostgreSQL URL");
    let mut conn = PgConnection::establish(&url).expect("connect to test database");
    conn.batch_execute(
        "CREATE TEMP TABLE organizations(org_id uuid PRIMARY KEY);
         CREATE TEMP TABLE branches(id int PRIMARY KEY, org_id uuid);
         CREATE TEMP TABLE billing_recurring(org_id uuid, branch_id int, status text, plan_key text);
         INSERT INTO organizations SELECT lpad(i::text,32,'0')::uuid FROM generate_series(0,4)i;
         INSERT INTO branches SELECT 1,org_id FROM organizations ORDER BY org_id LIMIT 1 OFFSET 1;
         INSERT INTO billing_recurring VALUES
             (NULL,1,'trialing','standard'),(NULL,1,'active','shared');",
    )
    .expect("create session-local fixtures");
    assert_eq!(active_plan_accounts(&mut conn), Ok((3, 1)));
    conn.batch_execute(
        "INSERT INTO billing_recurring SELECT org_id,1,'active','standard' FROM branches;
         INSERT INTO billing_recurring VALUES
             ('00000000-0000-0000-0000-000000000000',NULL,'active','shared');",
    )
    .expect("add duplicate and default organization");
    assert_eq!(active_plan_accounts(&mut conn), Ok((3, 1)));
    conn.batch_execute(
        "UPDATE billing_recurring SET status='cancelled';
         INSERT INTO billing_recurring VALUES
             ('00000000-0000-0000-0000-000000000002',1,'active','standard');",
    )
    .expect("explicit organization takes precedence over a mismatched branch");
    assert_eq!(active_plan_accounts(&mut conn), Ok((3, 1)));
}
