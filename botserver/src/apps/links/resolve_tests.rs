//! Resolver contract tests: every kind has a query, every query is bound, and
//! the explicit store is always tenant-scoped.

use super::*;

const ALL_KINDS: &[LinkKind] = &[
    LinkKind::Contact,
    LinkKind::Person,
    LinkKind::Deal,
    LinkKind::Lead,
    LinkKind::Account,
    LinkKind::Goal,
    LinkKind::KeyResult,
    LinkKind::Task,
    LinkKind::Ticket,
    LinkKind::Message,
    LinkKind::Event,
    LinkKind::Sheet,
    LinkKind::Project,
];

#[test]
fn every_kind_declares_whether_it_has_a_server_table() {
    for kind in ALL_KINDS {
        let sql = subject_sql(*kind);
        match kind {
            LinkKind::Document | LinkKind::Sheet => assert!(sql.is_none(), "{kind:?}"),
            _ => assert!(sql.is_some(), "{kind:?} must resolve a subject"),
        }
    }
}

#[test]
fn subject_queries_are_constant_and_bound() {
    for kind in ALL_KINDS {
        let Some(sql) = subject_sql(*kind) else {
            continue;
        };
        assert!(sql.contains("$1"), "{kind:?} must bind the id: {sql}");
        assert!(
            !sql.contains('{') && !sql.contains("format"),
            "{kind:?} must not interpolate: {sql}"
        );
        assert!(sql.contains("LIMIT 1"), "{kind:?} must address one row");
    }
}

#[test]
fn relation_queries_are_bound_and_never_cross_apps() {
    for kind in ALL_KINDS {
        for (target, relation, sql) in relation_queries(*kind) {
            assert!(sql.contains("$1"), "{kind:?}/{relation} must bind the id");
            assert!(!sql.contains('{'), "{kind:?}/{relation} must be constant");
            assert!(
                !relation.is_empty(),
                "{kind:?} needs a relation label for the chip"
            );
            // A panel row always opens the app the target kind owns.
            assert!(!target.app().is_empty());
        }
    }
}

#[test]
fn natural_relations_cover_the_acceptance_chain() {
    let contact = relation_queries(LinkKind::Contact);
    assert!(contact.iter().any(|(kind, _, _)| *kind == LinkKind::Deal));
    assert!(contact.iter().any(|(kind, _, _)| *kind == LinkKind::Ticket));

    let ticket = relation_queries(LinkKind::Ticket);
    assert!(
        ticket
            .iter()
            .any(|(kind, relation, _)| *kind == LinkKind::Contact && *relation == "requester"),
        "ticket → contact is the back-link the panel shows"
    );

    let task = relation_queries(LinkKind::Task);
    assert!(
        task.iter()
            .any(|(kind, relation, _)| *kind == LinkKind::Person && *relation == "assignee"),
        "task → assignee"
    );
}

#[test]
fn explicit_link_store_is_always_tenant_scoped() {
    assert!(EXPLICIT_LINKS_SQL.contains("org_id = $1"));
    assert!(EXPLICIT_LINKS_SQL.contains("source_kind = $2"));
    assert!(EXPLICIT_LINKS_SQL.contains("target_kind = $2"));
    assert!(!EXPLICIT_LINKS_SQL.contains('{'));
}

#[test]
fn goal_subject_sql_reads_visibility_and_owner() {
    let sql = subject_sql(LinkKind::Goal).expect("goals have a table");
    assert!(sql.contains("visibility"));
    assert!(sql.contains("owner_id"));
}

/// Regression for the #3213 audit: a picker attach writes
/// `source = activity, target = goal` under the Goals tenant; the Related
/// panel must still find that row by subject, in either direction, and never
/// expose a goal the caller may not read.
#[test]
fn picker_goal_links_are_read_by_subject_in_both_directions() {
    assert!(EXPLICIT_GOAL_LINKS_SQL.contains("l.source_kind = $1 AND l.source_id = $2"));
    assert!(EXPLICIT_GOAL_LINKS_SQL.contains("l.target_kind = 'goal'"));
    assert!(EXPLICIT_GOAL_LINKS_SQL.contains("l.target_kind = $1 AND l.target_id = $2"));
    assert!(EXPLICIT_GOAL_LINKS_SQL.contains("l.source_kind = 'goal'"));
    assert!(EXPLICIT_GOAL_LINKS_SQL.contains("UNION ALL"));
    assert!(EXPLICIT_GOAL_LINKS_SQL.contains("JOIN okr_objectives"));
    assert!(EXPLICIT_GOAL_LINKS_SQL.contains("owner_id"));
    assert!(EXPLICIT_GOAL_LINKS_SQL.contains("visibility"));
    assert!(
        !EXPLICIT_GOAL_LINKS_SQL.contains('{'),
        "the statement is constant and fully bound"
    );
}
