//! Offline tests for the alignment tree (#3220): nesting, weighted rollup and
//! the cycle guard. No database — the builder under test is pure.

use super::super::alignment::ALIGNMENT_TREE_SQL;
use super::super::alignment_edge::ALIGNMENT_CYCLE_SQL;
use super::*;
use crate::goals_types::{Objective, ObjectiveStatus, ScoreSource, StatusSource, Visibility};
use chrono::Utc;
use std::collections::HashSet;
use uuid::Uuid;

fn objective(id: u128, parent: Option<u128>, progress: f32, weight: f32) -> AlignmentNode {
    let now = Utc::now();
    AlignmentNode {
        objective: Objective {
            id: Uuid::from_u128(id),
            organization_id: Uuid::nil(),
            owner_id: Uuid::nil(),
            owner_name: None,
            parent_id: parent.map(Uuid::from_u128),
            title: format!("objective {id}"),
            description: String::new(),
            period: "q4-2026".to_string(),
            period_start: None,
            period_end: None,
            status: ObjectiveStatus::Active,
            progress,
            visibility: Visibility::Team,
            weight,
            tags: Vec::new(),
            created_at: now,
            updated_at: now,
            archived_at: None,
            level: crate::goals_types::HierarchyLevel::Individual,
            department_id: None,
            team_id: None,
            score: progress / 100.0,
            score_source: ScoreSource::Derived,
            status_source: StatusSource::Derived,
            pace: None,
            grade: None,
        },
        key_results: Vec::new(),
        children: Vec::new(),
    }
}

fn title_of(node: &AlignmentNode) -> &str {
    &node.objective.title
}

fn flatten(nodes: &[AlignmentNode]) -> Vec<(Uuid, f32)> {
    let mut collected = Vec::new();
    let mut stack: Vec<&AlignmentNode> = nodes.iter().collect();
    while let Some(node) = stack.pop() {
        collected.push((node.objective.id, node.objective.progress));
        stack.extend(node.children.iter());
    }
    collected.sort_by_key(|(id, _)| *id);
    collected
}

#[test]
fn a_three_level_tree_returns_nested_children() {
    let forest = build_alignment_forest(vec![
        objective(1, None, 0.0, 1.0),
        objective(2, Some(1), 0.0, 1.0),
        objective(3, Some(2), 60.0, 1.0),
    ]);

    assert_eq!(forest.len(), 1, "only the company objective is a root");
    let company = &forest[0];
    assert_eq!(title_of(company), "objective 1");
    assert_eq!(company.children.len(), 1);

    let department = &company.children[0];
    assert_eq!(title_of(department), "objective 2");
    assert_eq!(department.children.len(), 1);
    assert_eq!(title_of(&department.children[0]), "objective 3");
}

#[test]
fn parent_progress_is_the_weighted_rollup_of_its_children() {
    // root ─ department (weight 1, rolled to 40 from 20 and 60)
    //      └ division   (weight 3, leaf at 100)
    let forest = build_alignment_forest(vec![
        objective(1, None, 0.0, 1.0),
        objective(2, Some(1), 0.0, 1.0),
        objective(4, Some(2), 20.0, 1.0),
        objective(5, Some(2), 60.0, 1.0),
        objective(3, Some(1), 100.0, 3.0),
    ]);

    let root = &forest[0];
    let department = &root.children[0];

    // (20*1 + 60*1) / 2 = 40 exactly
    assert_eq!(department.objective.progress, 40.0);
    // (40*1 + 100*3) / 4 = 85 exactly
    assert_eq!(root.objective.progress, 85.0);
}

#[test]
fn weight_changes_the_rollup() {
    let forest = build_alignment_forest(vec![
        objective(1, None, 0.0, 1.0),
        objective(2, Some(1), 50.0, 1.0),
        objective(3, Some(1), 100.0, 3.0),
    ]);

    // (50*1 + 100*3) / 4 = 87.5 exactly
    assert_eq!(forest[0].objective.progress, 87.5);
}

#[test]
fn a_non_positive_weight_counts_as_one() {
    let forest = build_alignment_forest(vec![
        objective(1, None, 0.0, 1.0),
        objective(2, Some(1), 10.0, 0.0),
        objective(3, Some(1), 20.0, 1.0),
    ]);

    // (10*1 + 20*1) / 2 = 15 exactly
    assert_eq!(forest[0].objective.progress, 15.0);
}

#[test]
fn a_leaf_keeps_its_stored_progress() {
    let forest = build_alignment_forest(vec![objective(1, None, 33.0, 1.0)]);
    assert_eq!(forest[0].objective.progress, 33.0);
    assert!(forest[0].children.is_empty());
}

#[test]
fn a_two_node_cycle_is_cut_instead_of_hanging() {
    // A → B → A. Neither node has a null parent, so the SQL CTE never reaches
    // them; the builder must still return both, once, without recursing forever.
    let forest = build_alignment_forest(vec![
        objective(1, Some(2), 10.0, 1.0),
        objective(2, Some(1), 20.0, 1.0),
    ]);

    let flat = flatten(&forest);
    assert_eq!(flat.len(), 2, "both cycle members survive");
    assert_eq!(
        flat.iter()
            .map(|(id, _)| *id)
            .collect::<HashSet<Uuid>>()
            .len(),
        2
    );
}

#[test]
fn an_objective_parented_to_itself_becomes_a_root() {
    let forest = build_alignment_forest(vec![objective(1, Some(1), 10.0, 1.0)]);

    assert_eq!(forest.len(), 1);
    assert_eq!(flatten(&forest).len(), 1);
}

#[test]
fn an_orphan_becomes_a_root() {
    // The parent is not part of the forest (deleted or another workspace).
    let forest = build_alignment_forest(vec![objective(7, Some(99), 25.0, 1.0)]);

    assert_eq!(forest.len(), 1);
    assert_eq!(forest[0].objective.progress, 25.0);
}

#[test]
fn the_recursive_queries_carry_a_cycle_guard() {
    for query in [ALIGNMENT_TREE_SQL, ALIGNMENT_CYCLE_SQL] {
        assert!(
            query.contains("WITH RECURSIVE"),
            "query must recurse over parent_id"
        );
        assert!(
            query.contains("= ANY(") && query.contains("path"),
            "query must skip ids already on the branch path"
        );
        assert!(
            query.contains("depth <"),
            "query must cap the recursion depth"
        );
    }
}
