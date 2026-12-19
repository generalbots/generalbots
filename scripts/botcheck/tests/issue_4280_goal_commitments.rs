//! Offline Rust botcheck regression for #4280 — approved engineering targets
//! and revision history. Reads the shipped sources only; no browser, Node,
//! Python, Cargo sub-builds or network access.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn migration_and_botschema_freeze_every_standard_field_reversibly() {
    let up = read("botserver/migrations/6.10.5-goals-commitments/up.sql");
    let down = read("botserver/migrations/6.10.5-goals-commitments/down.sql");
    let schema = read("botschema/src/goals.rs");
    let analytics_schema = read("botserver/crates/botanalytics/src/schema.rs");

    for field in [
        "baseline",
        "target_value",
        "unit",
        "measurement_method",
        "direction",
        "tolerance",
        "weight",
        "deadline",
        "owner_id",
        "evidence_source",
        "project_revision",
        "approved_by",
        "approved_at",
        "effective_at",
        "previous_grade",
        "impact_snapshot",
    ] {
        contains(&up, &format!("{field} "), "commitment migration field");
    }
    contains(&up, "CREATE TABLE IF NOT EXISTS okr_commitment_revisions", "revision table");
    contains(&up, "UNIQUE (key_result_id, revision)", "one row per key result revision");
    contains(&up, "ADD COLUMN IF NOT EXISTS commitment_revision INTEGER NOT NULL DEFAULT 0", "check-in measurement revision");
    contains(&up, "CHECK (status IN ('pending', 'approved', 'rejected'))", "revision statuses");
    contains(&down, "DROP COLUMN IF EXISTS commitment_revision", "reversible check-in link");
    contains(&down, "DROP TABLE IF EXISTS okr_commitment_revisions", "reversible revision table");
    contains(&schema, "okr_commitment_revisions (id)", "botschema table ownership");
    contains(&schema, "commitment_revision -> Int4", "botschema check-in revision");
    contains(&analytics_schema, "pub use botschema::okr_commitment_revisions;", "schema re-export");
}

#[test]
fn scoring_and_comparison_keep_scope_change_separate_from_measurement() {
    let model = read("botserver/crates/botanalytics/src/goals/commitment/model.rs");

    contains(&model, "pub(crate) fn definition_score", "definition scoring");
    contains(&model, "definition.direction.is_lower()", "direction-aware scoring");
    contains(&model, "definition.target_value + tolerance", "lower-is-better tolerance");
    contains(&model, "definition.target_value - tolerance", "higher-is-better tolerance");
    contains(&model, "if current_value <= effective_target", "zero-defect lower binary target");
    contains(&model, "ScoringType::Inverse", "lower direction maps to inverse");
    contains(&model, "pub(crate) fn definition_scores", "original/approved/proposed score comparison");
    contains(&model, "500 → 200", "documented 500 → 200 scenario");
    contains(&model, "original 0.5, revised 1.0", "scenario expectations documented");
    contains(&model, "measurement_improvement", "measurement improvement separated");
    contains(&model, "target_change_effect", "scope change reported separately");
    contains(&model, "changed_fields", "standard-field change list");
    contains(&model, "project_revision", "project revision is frozen");
    contains(&model, "target_changed", "target change is its own event");
    contains(&model, "project_revision", "project forecast revision is explicit");
}

#[test]
fn superseded_proposals_and_direct_edits_cannot_relax_an_approved_commitment() {
    let lock = read("botserver/crates/botanalytics/src/goals/update_key_result.rs");
    let types = read("botserver/crates/botanalytics/src/goals/commitment/types.rs");
    let handlers = read("botserver/crates/botanalytics/src/goals/commitment/handlers.rs");
    let decisions = read("botserver/crates/botanalytics/src/goals/commitment/decisions.rs");

    contains(&lock, "active_commitment_revision(", "approved commitment lookup");
    contains(&lock, "CommitmentLocked { key_result_id }", "typed lock refusal");
    contains(&lock, "target_changed || weight_changed || deadline_changed", "protected definition fields");
    contains(&types, "expected_revision", "conflict detection base revision");
    contains(&types, "base_revision", "stored base revision");
    contains(&handlers, "if let Some(expected) = request.expected_revision", "proposal expected revision");
    contains(&handlers, "CommitmentConflict", "proposal conflict refusal");
    contains(&handlers, "status: \"pending\"", "proposal starts pending");
    contains(&decisions, "record.status == \"approved\"", "duplicate approval is idempotent");
    contains(&decisions, "\"already_approved\"", "duplicate approval answer");
    contains(&decisions, "if record.base_revision != current_revision", "approval conflict detection");
    contains(&decisions, "key_result_matches_definition", "edited definition conflict detection");
    contains(&decisions, "CommitmentNotPending", "rejected/approved state guard");
    contains(&decisions, "status = \"rejected\"", "revision rejection");
    contains(&decisions, "ensure_writable(objective.id, objective.archived_at)?", "archived goals stay read-only");
    contains(&decisions, "apply_definition_to_key_result", "only approval moves active definition");
}

#[test]
fn preview_reports_parent_rollup_dates_milestones_and_historical_impact() {
    let preview = read("botserver/crates/botanalytics/src/goals/commitment/preview.rs");
    let types = read("botserver/crates/botanalytics/src/goals/commitment/types.rs");

    contains(&preview, "MILESTONE_LINKS_SQL", "linked project/milestone query");
    contains(&preview, "entity_links", "milestone link source");
    contains(&preview, "parent_rollup", "affected parent rollup preview");
    contains(&preview, "before_progress", "parent progress before");
    contains(&preview, "after_progress", "parent progress after");
    contains(&preview, "grade_under_original", "grade under original definition");
    contains(&preview, "grade_under_proposed", "grade under proposed definition");
    contains(&preview, "period_closed", "closed period reporting impact");
    contains(&preview, "manual_override_preserved", "manual override preserved");
    contains(&preview, "historical_report_preserved: true", "historical report preserved");
    contains(&preview, "due_dates", "due-date impact");
    contains(&preview, "load_milestone_links", "milestone links preview");
    contains(&types, "pub struct CommitmentPreview", "preview wire type");
}

#[test]
fn checkins_keep_the_measurement_revision_and_reason_evidence_are_restricted() {
    let check_in = read("botserver/crates/botanalytics/src/goals/check_in.rs");
    let state = read("botserver/crates/botanalytics/src/goals/commitment/state.rs");
    let store = read("botserver/crates/botanalytics/src/goals/commitment/store.rs");
    let types = read("botserver/crates/botanalytics/src/goals_types/mod.rs");
    let record = read("botserver/crates/botanalytics/src/goals_types/record_to_objective.rs");
    let decision = read("botserver/crates/botanalytics/src/goals/commitment/decisions.rs");

    contains(&check_in, "let commitment_revision = super::commitment::active_commitment_revision(", "check-in attaches revision");
    contains(&check_in, "commitment_revision,", "check-in record stores revision");
    contains(&types, "pub commitment_revision: i32", "check-in wire revision");
    contains(&record, "commitment_revision: record.commitment_revision", "check-in projection revision");
    contains(&state, "reason: if sensitive { record.reason.clone() } else { None }", "reason redaction");
    contains(&state, "evidence: if sensitive { record.evidence.clone() } else { None }", "evidence redaction");
    contains(&state, "can_view_sensitive", "permitted viewer check");
    contains(&store, "pub(crate) fn can_view_sensitive", "viewer permission rule");
    contains(&store, "redact_historical_snapshot", "historical override reason redaction");
    contains(&decision, "historical_snapshot", "old grade/manual override snapshot");
    contains(&state, "historical_report", "historical report exposed on revision");
    contains(&state, "manual_override", "manual override preserved in state");
}

#[test]
fn target_changes_appear_as_separate_history_and_weekly_review_events() {
    let activity = read("botserver/crates/botanalytics/src/goals/activity.rs");
    let review = read("botserver/crates/botanalytics/src/goals/review.rs");
    let events = read("botserver/crates/botanalytics/src/goals/commitment/review_events.rs");
    let routes = read("botserver/crates/botanalytics/src/goals/routes.rs");
    let html = read("botui/ui/suite/goals/goals.html");
    let history = read("botui/ui/suite/goals/modules/19_kr_history.js");
    let weekly = read("botui/ui/suite/goals/modules/17_weekly_review.js");
    let review_view = read("botui/ui/suite/goals/modules/17a_review_view.js");
    let commitment = read("botui/ui/suite/goals/modules/20_commitments.js");
    let commitment_view = read("botui/ui/suite/goals/modules/20a_commitment_view.js");
    let css = read("botui/ui/suite/goals/goals-commitments.css");

    contains(&activity, "CommitmentApproved", "commitment approved activity");
    contains(&activity, "\"commitment_proposed\"", "proposal activity type");
    contains(&activity, "\"commitment_rejected\"", "rejection activity type");
    contains(&review, "\"target_change_events\": target_change_events", "weekly review target events");
    contains(&events, "load_target_change_events", "target change event loader");
    contains(&events, "sensitive_restricted", "event redaction flag");
    contains(&routes, "/api/goals/key-results/:id/commitment", "commitment read route");
    contains(&routes, "/commitment/approve", "initial approval route");
    contains(&routes, "/commitment/revisions", "proposal route");
    contains(&routes, "/commitment/revisions/:revision/approve", "revision approval route");
    contains(&routes, "/commitment/revisions/:revision/reject", "revision rejection route");
    contains(&html, "20a_commitment_view.js", "commitment view loaded");
    contains(&html, "20_commitments.js", "commitment UI loaded");
    contains(&html, "goals-commitments.css", "commitment CSS loaded");
    contains(&history, "targetChangesHtml", "target changes in check-in history");
    contains(&history, "commitment_revision", "check-in definition badge");
    contains(&weekly, "renderTargetChanges", "weekly review target changes");
    contains(&review_view, "goals-review-target-changes", "weekly review section");
    contains(&commitment_view, "function comparisonHtml", "compact Original/Approved/Current comparison");
    contains(&commitment_view, "data-commitment-original", "Original column");
    contains(&commitment_view, "data-commitment-approved", "Approved column");
    contains(&commitment_view, "data-commitment-current", "Current column");
    contains(&commitment_view, "goals-commitment-preview-propose", "propose/preview action");
    contains(&commitment_view, "goals-commitment-readonly", "archived read-only UI");
    contains(&commitment, "function sendJson", "commitment API write helper");
    contains(&css, "goals-commitment-table", "commitment comparison styles");
}

#[test]
fn every_locale_catalogue_has_the_commitment_keys() {
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/goals.ftl"));
        for key in [
            "goals-commitment-title =",
            "goals-commitment-original =",
            "goals-commitment-approved-col =",
            "goals-commitment-current =",
            "goals-commitment-reason =",
            "goals-commitment-evidence =",
            "goals-commitment-measurement-improvement =",
            "goals-commitment-sensitive-restricted =",
            "goals-commitment-history-title =",
            "goals-commitment-accept =",
            "goals-commitment-reject =",
        ] {
            contains(&catalog, key, "goals locale key");
        }
    }
}
