//! Offline Rust botcheck regression for #4270.
//!
//! Verifies the milestone link/gate contract without running Node, Python,
//! Cargo sub-builds, a server or a browser: the reversible migration, the
//! single Diesel schema home, the append-only event idempotency, the shared
//! Goals/Project picker, the review gate surface and all ten locale catalogs.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const KEYS: [&str; 74] = [
    "goals-milestone-title",
    "goals-milestone-link-action",
    "goals-milestone-project",
    "goals-milestone-objective",
    "goals-milestone-key-result",
    "goals-milestone-select-objective",
    "goals-milestone-select-key-result",
    "goals-milestone-project-revision",
    "goals-milestone-loading",
    "goals-milestone-load-failed",
    "goals-milestone-no-milestones",
    "goals-milestone-wbs",
    "goals-milestone-baseline-finish",
    "goals-milestone-forecast-finish",
    "goals-milestone-owner",
    "goals-milestone-driving-predecessor",
    "goals-milestone-signoff",
    "goals-milestone-state-scheduled",
    "goals-milestone-state-work-complete",
    "goals-milestone-state-awaiting-acceptance",
    "goals-milestone-state-accepted",
    "goals-milestone-state-rejected",
    "goals-milestone-state-reopened",
    "goals-milestone-state-blocked",
    "goals-milestone-state-deleted",
    "goals-milestone-state-inaccessible",
    "goals-milestone-state-missing-evidence",
    "goals-milestone-state-stale-evidence",
    "goals-milestone-mode",
    "goals-milestone-mode-evidence",
    "goals-milestone-mode-accepted",
    "goals-milestone-mode-committed",
    "goals-milestone-criteria",
    "goals-milestone-approver",
    "goals-milestone-approver-unset",
    "goals-milestone-preview",
    "goals-milestone-numerator",
    "goals-milestone-ratio",
    "goals-milestone-effect-current",
    "goals-milestone-effect-measured",
    "goals-milestone-effect-changes",
    "goals-milestone-effect-unchanged",
    "goals-milestone-conflict",
    "goals-milestone-conflict-metric",
    "goals-milestone-conflict-autotask",
    "goals-milestone-link-selected",
    "goals-milestone-unlink",
    "goals-milestone-accept",
    "goals-milestone-reject",
    "goals-milestone-reopen",
    "goals-milestone-submit",
    "goals-milestone-evidence",
    "goals-milestone-evidence-placeholder",
    "goals-milestone-accept-requires-evidence",
    "goals-milestone-saved",
    "goals-milestone-save-failed",
    "goals-milestone-preview-failed",
    "goals-milestone-event-saved",
    "goals-milestone-event-replayed",
    "goals-milestone-event-failed",
    "goals-milestone-changes",
    "goals-milestone-events",
    "goals-milestone-no-events",
    "goals-milestone-none-linked",
    "goals-milestone-project-links",
    "goals-milestone-not-authorized",
    "goals-milestone-stale-revision",
    "goals-milestone-reason-missed",
    "goals-milestone-reason-blocked",
    "goals-milestone-reason-project-inaccessible",
    "goals-milestone-reason-milestone-deleted",
    "goals-milestone-reason-missing-evidence",
    "goals-milestone-reason-stale-evidence",
    "goals-milestone-review-title",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn production_rust_files() -> Vec<PathBuf> {
    let dir = root().join("botserver/crates/botanalytics/src/goals");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => panic!("read dir {}: {error}", dir.display()),
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if name.starts_with("milestone_") && name.ends_with(".rs") {
            files.push(path);
        }
    }
    files
}

#[test]
fn milestone_migration_and_schema_are_reversible_and_owned_by_botschema() {
    let up = read("botserver/migrations/6.10.6-goal-milestone-acceptance/up.sql");
    let down = read("botserver/migrations/6.10.6-goal-milestone-acceptance/down.sql");
    contains(&up, "CREATE TABLE IF NOT EXISTS goal_milestone_links", "links table");
    contains(&up, "CREATE TABLE IF NOT EXISTS goal_milestone_events", "events table");
    contains(
        &up,
        "CHECK (measurement_mode IN ('evidence_only', 'accepted', 'committed'))",
        "measurement mode constraint",
    );
    contains(
        &up,
        "CHECK (event_type IN ('submitted', 'accepted', 'rejected', 'reopened'))",
        "event type constraint",
    );
    contains(
        &up,
        "ON goal_milestone_links (org_id, branch_id, key_result_id, project_id, milestone_id)",
        "durable link pair unique index",
    );
    contains(
        &up,
        "ON goal_milestone_events (org_id, branch_id, link_id, idempotency_key)",
        "event idempotency unique index",
    );
    contains(&down, "DROP TABLE IF EXISTS goal_milestone_events", "events down");
    contains(&down, "DROP TABLE IF EXISTS goal_milestone_links", "links down");

    let schema = read("botschema/src/goals.rs");
    contains(&schema, "goal_milestone_links (id)", "links schema");
    contains(&schema, "goal_milestone_events (id)", "events schema");
    contains(&schema, "measurement_mode -> Varchar", "mode column");
    contains(&schema, "milestone_source_uid -> Nullable<BigInt>", "durable source uid");
    let analytics_schema = read("botserver/crates/botanalytics/src/schema.rs");
    contains(&analytics_schema, "pub use botschema::goal_milestone_links;", "links re-export");
    contains(&analytics_schema, "pub use botschema::goal_milestone_events;", "events re-export");
}

#[test]
fn milestone_routes_permissions_and_idempotent_evidence_contracts_exist() {
    let routes = read("botserver/crates/botanalytics/src/goals/routes.rs");
    for route in [
        "/api/goals/key-results/:id/milestones",
        "/api/goals/key-results/:id/milestones/preview",
        "/api/goals/key-results/:id/milestones/:link_id",
        "/api/goals/key-results/:id/milestones/:link_id/events",
        "/api/goals/milestones",
    ] {
        contains(&routes, route, "milestone route");
    }

    let service = read("botserver/crates/botanalytics/src/goals/milestone_service.rs");
    contains(&service, "super::target_visible(", "goal permission gate");
    contains(&service, "super::writable_objective(", "archived goal write gate");
    contains(&service, "can_manage_milestone(", "authorized owner rule");
    contains(&service, "project_revision_stale", "committed revision conflict");
    contains(&service, "measurement_conflict", "exclusive metric/AutoTask conflict");

    let gate_handlers = read("botserver/crates/botanalytics/src/goals/milestone_gate_handlers.rs");
    contains(&gate_handlers, "find_event_by_id(", "event id replay");
    contains(&gate_handlers, "find_event_by_idempotency(", "idempotency replay");
    contains(&gate_handlers, "evidence_required", "accept requires evidence");
    contains(&gate_handlers, "project_revision: project.revision", "records committed revision");
    contains(&gate_handlers, "replayed: false", "new decision marks replayed false");
    contains(&gate_handlers, "service::activity_type_for_gate", "audited gate event");
    let replay_service = read("botserver/crates/botanalytics/src/goals/milestone_service.rs");
    contains(&replay_service, "replayed: true", "replayed decision");

    let store = read("botserver/crates/botanalytics/src/goals/milestone_store.rs");
    contains(&store, "INSERT INTO goal_milestone_events", "append-only event insert");
    contains(
        &store,
        "ON CONFLICT (org_id, branch_id, key_result_id, project_id, milestone_id)",
        "durable pair upsert",
    );
    contains(&store, "SET active = FALSE", "unlink keeps history");
    let tracking = read("botserver/crates/botanalytics/src/goals/milestone_tracking_store.rs");
    contains(&tracking, "INSERT INTO okr_checkins", "measurement check-in");
    contains(&tracking, "'milestone'", "milestone check-in source");
    contains(&tracking, "source = 'milestone'", "milestone change counter");

    let snapshot = read("botserver/crates/botanalytics/src/goals/milestone_snapshot.rs");
    contains(&snapshot, "apply_tracking_change", "measurement application");
    contains(&snapshot, "recompute_objective", "objective score refresh");
    contains(&snapshot, "count_milestone_changes", "change history count");
    let model = read("botserver/crates/botanalytics/src/goals/milestone_model.rs");
    contains(&model, "GateState::Accepted", "formal acceptance state");
    contains(&model, "MeasurementMode::Committed", "committed measurement");
    contains(&model, "let denominator = gates.len() as u32;", "full denominator");
    contains(&model, "pub fn compute_measurement", "pure numerator/denominator rule");
    contains(&model, "pub fn measurement_conflicts", "metric source/AutoTask exclusivity");
    contains(&model, "pub fn gate_state", "scheduled/work/acceptance distinction");
    contains(&model, "pub fn evidence_review_state", "deleted/inaccessible/stale evidence");
    let types = read("botserver/crates/botanalytics/src/goals/milestone_snapshot_types.rs");
    contains(&types, "resolve_milestone_task", "durable task resolution");
    contains(&types, "source_uid", "durable source UID");
    contains(&types, "task_work_complete", "work completion rule");
    contains(&types, "latest_approved_baseline_finish", "approved baseline");

    let review = read("botserver/crates/botanalytics/src/goals/milestone_review.rs");
    contains(&review, "load_milestone_gates_for_review", "review gate loader");
    contains(&review, "driving_predecessor", "driving predecessor");
    contains(&review, "missed_gate", "missed gate reason");
    contains(&review, "blocked_gate", "blocked gate reason");
    let review_handler = read("botserver/crates/botanalytics/src/goals/review.rs");
    contains(&review_handler, "milestone_gates", "weekly review surface");
}

#[test]
fn milestone_sources_use_rust_botcheck_hygiene_and_no_panics() {
    for path in production_rust_files() {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("milestone");
        let source = read(&format!(
            "botserver/crates/botanalytics/src/goals/{name}"
        ));
        assert!(!source.contains(".unwrap()"), "{name}: unwrap() is forbidden");
        assert!(!source.contains(".expect("), "{name}: expect() is forbidden");
        assert!(!source.contains("panic!("), "{name}: panic! is forbidden");
        assert!(!source.contains("#[allow("), "{name}: #[allow] is forbidden");
    }
}

#[test]
fn shared_picker_and_review_ui_are_wired_in_goals_and_project() {
    let goals_html = read("botui/ui/suite/goals/goals.html");
    let project_html = read("botui/ui/suite/project/project.html");
    for html in [&goals_html, &project_html] {
        contains(html, "/suite/css/milestone-links.css", "shared picker CSS");
        contains(html, "/suite/js/milestone-links.js", "shared picker JS");
    }
    contains(&goals_html, "20_milestone_links.js", "Goals picker entry point");
    contains(&goals_html, "17e_review_milestone_gates.js", "Review gate entry point");
    contains(&project_html, "project-milestones.js", "Project picker entry point");

    let objectives = read("botui/ui/suite/goals/modules/03_objectives.js");
    contains(&objectives, "data-kr-milestone-link", "Goals key result link action");
    let goals_entry = read("botui/ui/suite/goals/modules/20_milestone_links.js");
    contains(&goals_entry, "GBMilestoneLinks.mount", "Goals mounts the shared picker");
    let project_entry = read("botui/ui/suite/project/project-milestones.js");
    contains(&project_entry, "GBMilestoneLinks.mount", "Project mounts the shared picker");
    contains(&project_entry, "panel.render = function", "Project follows its status render");
    contains(&project_entry, "ProjectStatusPanel", "Project status panel integration");

    let picker = read("botui/ui/suite/js/milestone-links.js");
    contains(&picker, "/api/goals/milestones?project_id=", "project milestone candidates");
    contains(&picker, "/milestones/preview", "preview request");
    contains(&picker, "/events", "gate event request");
    contains(&picker, "measurement_mode", "measurement choice");
    contains(&picker, "evidence_only", "evidence-only default");
    contains(&picker, "data-ms-event", "gate decision controls");
    contains(&picker, "project_revision", "committed revision sent");

    let review_ui = read("botui/ui/suite/goals/modules/17e_review_milestone_gates.js");
    contains(&review_ui, "milestone_gates", "review gate data");
    contains(&review_ui, "driving_predecessor", "review driving predecessor");
    contains(&review_ui, "data-milestone-review-open", "authorized drill-down action");

    let css = read("botui/ui/suite/css/milestone-links.css");
    contains(&css, "var(--id-ink", "design token text");
    contains(&css, "var(--id-surface-solid", "design token surface");
    contains(&css, "var(--id-line", "design token border");
}

#[test]
fn milestone_keys_exist_in_every_locale_catalog() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/goals.ftl"));
        for key in KEYS {
            contains(&catalog, &format!("{key} ="), &format!("{locale} locale key"));
        }
    }
}
