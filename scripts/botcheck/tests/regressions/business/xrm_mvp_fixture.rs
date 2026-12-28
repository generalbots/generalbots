//! Offline regression for #4791.
//!
//! The boot-time sample tenant must expose the three XRM MVP flows with a
//! deterministic, branch-scoped fixture. This is intentionally source-only:
//! live browser evidence is collected by the parent with Lightpanda.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(path: &str) -> String {
    let full = root().join(path);
    fs::read_to_string(&full).unwrap_or_else(|error| panic!("read {}: {error}", full.display()))
}

fn has(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing {label}: {needle}");
}

#[test]
fn boot_fixture_covers_all_xrm_mvp_entities() {
    let seed = read("botserver/crates/botsampledata/src/db/seed_people.rs");
    for table in [
        "xrm_accounts",
        "xrm_contacts",
        "xrm_pipelines",
        "xrm_pipeline_stages",
        "xrm_leads",
        "xrm_deals",
        "xrm_activities",
        "xrm_notes",
        "xrm_tasks",
        "xrm_attachments",
    ] {
        has(&seed, &format!("INSERT INTO {table}"), table);
    }
    for marker in [
        "Sample1 Company",
        "Sample2 Company",
        "john.doe@sample1.example.com",
        "jane.roe@sample2.example.com",
        "deal-open",
        "deal-won",
        "deal-lost",
        "(\"won\", \"Won\"",
        "(\"lost\", \"Lost\"",
        "task-follow-up",
        "attachment-proposal",
    ] {
        has(&seed, marker, "deterministic fixture key");
    }
}

#[test]
fn fixture_is_deterministic_idempotent_and_branch_scoped() {
    let seed = read("botserver/crates/botsampledata/src/db/seed_people.rs");
    has(&seed, "crate::branch::row_id(s.branch_id, \"xrm\", key)", "branch-derived ids");
    assert!(seed.matches("ON CONFLICT").count() >= 10, "fixture writes must be idempotent");
    for marker in [
        ".bind::<SqlUuid, _>(s.branch_id)",
        "WHERE branch_id = $1",
        "xrm/{deal_id}/sample-proposal.pdf",
    ] {
        has(&seed, marker, "branch scope");
    }
}

#[test]
fn fixture_has_no_external_side_effects_and_documents_the_contract() {
    let seed = read("botserver/crates/botsampledata/src/db/seed_people.rs");
    assert!(!seed.contains("reqwest"), "fixture must not call external services");
    assert!(!seed.contains("smtp"), "fixture must not send mail");
    let book = read("botbook/src/07-user-interface/apps/crm.md");
    for marker in ["Sample business pipeline", "won", "lost", "activities", "attachments"] {
        has(&book, marker, "BotBook XRM contract");
    }
}
