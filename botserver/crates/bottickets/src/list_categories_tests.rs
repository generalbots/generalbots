//! #3515 — the SLA policy read must select the branch column and filter it.
//!
//! Prod returned `column ticket_sla_policies.branch_id does not exist` because
//! the Rust model selected `branch_id` while the database never got it. These
//! tests pin two things without a database: the generated SELECT really lists
//! `branch_id` (so schema and model cannot drift again silently), and the WHERE
//! clause binds the caller's branch plus `is_active`.

use super::*;

fn where_clause(sql: &str) -> String {
    sql.split("WHERE").nth(1).unwrap_or("").to_string()
}

fn select_clause(sql: &str) -> String {
    sql.split(" FROM ").next().unwrap_or("").to_string()
}

#[test]
fn sla_policy_select_lists_the_branch_column() {
    let branch_id = Uuid::new_v4();
    let sql = diesel::debug_query::<diesel::pg::Pg, _>(
        &scoped_sla_policies(branch_id).select(ticket_sla_policies::all_columns),
    )
    .to_string();

    assert!(
        select_clause(&sql).contains("\"ticket_sla_policies\".\"branch_id\""),
        "the model selects branch_id, so the migration must add that column: {sql}"
    );
}

#[test]
fn sla_policy_select_filters_on_branch_and_active() {
    let branch_id = Uuid::new_v4();
    let sql = diesel::debug_query::<diesel::pg::Pg, _>(
        &scoped_sla_policies(branch_id).select(ticket_sla_policies::all_columns),
    )
    .to_string();

    let where_sql = where_clause(&sql);
    assert!(
        where_sql.contains("\"ticket_sla_policies\".\"branch_id\" = $1"),
        "the SLA read lost its tenant predicate: {sql}"
    );
    assert!(
        where_sql.contains("\"ticket_sla_policies\".\"is_active\" = $2"),
        "the SLA read lost its is_active predicate: {sql}"
    );
    assert!(
        sql.contains(&branch_id.to_string()),
        "the caller branch must be a bind parameter: {sql}"
    );
}

/// Two callers produce two statements: a policy from another branch can never
/// match the predicate, so the endpoint no longer leaks cross-tenant rows.
#[test]
fn sla_policy_select_binds_the_caller_branch() {
    let own = Uuid::new_v4();
    let foreign = Uuid::new_v4();

    let own_sql = diesel::debug_query::<diesel::pg::Pg, _>(&scoped_sla_policies(own)).to_string();
    let foreign_sql =
        diesel::debug_query::<diesel::pg::Pg, _>(&scoped_sla_policies(foreign)).to_string();

    assert!(own_sql.contains(&own.to_string()));
    assert!(!own_sql.contains(&foreign.to_string()));
    assert!(foreign_sql.contains(&foreign.to_string()));
    assert!(!foreign_sql.contains(&own.to_string()));
}

#[test]
fn categories_tags_and_canned_responses_bind_the_caller_branch() {
    use crate::change_status::scoped_canned_responses;

    let own = Uuid::new_v4();
    let queries = [
        diesel::debug_query::<diesel::pg::Pg, _>(
            &scoped_categories(own).select(ticket_categories::all_columns),
        )
        .to_string(),
        diesel::debug_query::<diesel::pg::Pg, _>(
            &scoped_tags(own).select(ticket_tags::all_columns),
        )
        .to_string(),
        diesel::debug_query::<diesel::pg::Pg, _>(
            &scoped_canned_responses(own).select(ticket_canned_responses::all_columns),
        )
        .to_string(),
    ];
    for sql in queries {
        let where_sql = where_clause(&sql);
        assert!(where_sql.contains("branch_id"), "missing branch scope: {sql}");
        assert!(sql.contains(&own.to_string()), "branch must be a bind: {sql}");
    }
}
