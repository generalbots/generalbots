//! Offline checks for the deterministic memory fixture (no DB required).

use super::*;
use crate::import::plan_import;
use crate::store::DedupeCandidate;

#[test]
fn fixture_covers_every_kind_pin_and_branch_scope() {
    let rows = sample_memories();
    assert_eq!(rows.len(), 4);
    let kinds: Vec<&str> = rows.iter().map(|row| row.kind).collect();
    assert_eq!(kinds, vec!["fact", "preference", "goal", "event"]);
    assert_eq!(rows.iter().filter(|row| row.pinned).count(), 1);
    assert_eq!(rows.iter().filter(|row| row.scope == "branch").count(), 1);
    assert!(rows.iter().all(|row| row.content.contains("Sample ")));
}

#[test]
fn ids_are_deterministic_distinct_and_scoped_to_the_sample_branch() {
    let first = sample_memories();
    let second = sample_memories();
    assert_eq!(
        first.iter().map(|row| row.id).collect::<Vec<_>>(),
        second.iter().map(|row| row.id).collect::<Vec<_>>()
    );
    let unique: std::collections::HashSet<Uuid> = first.iter().map(|row| row.id).collect();
    assert_eq!(unique.len(), first.len());
    assert_eq!(
        sample_memory_id("fact"),
        sample_memory_id("fact"),
        "id formula must be stable"
    );
    assert_ne!(sample_memory_id("fact"), sample_memory_id("goal"));
    assert_ne!(SAMPLE_ORG_ID, SAMPLE_BRANCH_ID);
    assert_ne!(SAMPLE_USER_ID, SAMPLE_PEER_USER_ID);
}

#[test]
fn fixture_contains_no_pii_or_secret_like_text() {
    for row in sample_memories() {
        let lowered = row.content.to_lowercase();
        for forbidden in ["@", "password", "token", "secret", "api key"] {
            assert!(
                !lowered.contains(forbidden),
                "fixture row leaked {forbidden:?}: {}",
                row.content
            );
        }
    }
}

#[test]
fn import_fixture_is_valid_and_matches_the_export_shape() {
    let body = sample_import_body().expect("fixture parses");
    assert_eq!(body.items.len(), 4);
    assert!(!body.dry_run);
    let kinds: Vec<&str> = body.items.iter().map(|item| item.kind.as_str()).collect();
    assert_eq!(kinds, vec!["fact", "preference", "goal", "event"]);
    assert_eq!(body.items.iter().filter(|item| item.pinned).count(), 1);
    assert_eq!(
        body.items.iter().filter(|item| item.scope == "branch").count(),
        1
    );
}

#[test]
fn dry_run_projection_on_the_seeded_sample_is_deterministic() {
    let sample_rows: Vec<SampleMemory> = sample_memories()
        .into_iter()
        .filter(|row| row.owner_user_id == SAMPLE_USER_ID)
        .collect();
    let candidates: Vec<DedupeCandidate> = sample_rows
        .iter()
        .map(|row| {
            DedupeCandidate::build(
                row.id,
                row.content,
                row.confidence,
                chrono::Utc::now(),
            )
        })
        .collect();
    let body = sample_import_body().expect("fixture parses");
    let report = plan_import(candidates.clone(), &body.items);
    assert_eq!(report.created, 0, "dry runs never claim written rows");
    assert_eq!(report.would_create, 3, "three new fixture rows");
    assert_eq!(report.skipped, 1, "the fixture fact matches the seeded fact");
    assert_eq!(report.superseded, 0);

    let repeat = plan_import(candidates, &body.items);
    assert_eq!(report, repeat, "dry-run projection is deterministic");
}
