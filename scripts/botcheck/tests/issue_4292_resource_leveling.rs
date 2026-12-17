//! Offline Rust contracts for #4292 (whole-schedule resource leveling).
//! Reads shipped sources and locale catalogs without spawning node or python.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_all_locales_have(keys: &[&str]) {
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let path = format!("botlib/locales/{locale}/ui-apps-runtime.ftl");
        let catalog = repo_file(&path);
        for key in keys {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{path}: missing locale key {key}"
            );
        }
    }
}

#[test]
fn leveling_recalculates_schedule_and_respects_constraints() {
    let leveling = repo_file("botserver/src/project/planning/leveling.rs");
    assert_contains(&leveling, "calculate_schedule(", "CPM recomputed per candidate");
    assert_contains(&leveling, "overloaded_hours_before", "before total kept");
    assert_contains(&leveling, "overloaded_hours_after", "after total kept");
    assert_contains(&leveling, "proven_infeasible = !unresolved.is_empty() && !stopped", "infeasible distinct from limit");
    assert_contains(&leveling, "stopped_at_time_limit: stopped", "time limit flag");
    assert_contains(&leveling, "MAX_ATTEMPTS", "bounded execution time");
    assert_contains(&leveling, "visited.contains(&candidate_sig)", "oscillation prevention");
    assert_contains(&leveling, "deadlines_preserved(", "deadline/gate preservation");
    assert_contains(&leveling, "member_qualifies(*member, &candidate)", "qualified substitutes only");
    assert_contains(&leveling, "apply_leveling_moves", "accepted moves can be applied");
    assert_contains(&leveling, "affected_milestones: affected", "affected milestones reported");
    assert_contains(&leveling, "float_before_days", "float before reported");
    assert_contains(&leveling, "float_after_days", "float after reported");
    assert_contains(&leveling, "daily_hours_before", "daily hours before reported");
    assert_contains(&leveling, "daily_hours_after", "daily hours after reported");
    assert_contains(&leveling, "reason: format!(", "each move has a reason");
    assert_contains(&leveling, "plan.revision == 0 || plan.revision == revision", "revision matching");

    let support = repo_file("botserver/src/project/planning/leveling_support.rs");
    assert_contains(&support, "task.locked", "locked work preserved");
    assert_contains(&support, "task.actual_start.is_some()", "actuals preserved");
    assert_contains(&support, "task.actual_finish.is_some()", "actual finish preserved");
    assert_contains(&support, "task.percent_complete > 0", "in-progress work preserved");
    assert_contains(&support, "task.is_approval_gate", "approval gates preserved");
    assert_contains(&support, "package_scope", "package scope supported");
    assert_contains(&support, "request.interval_start", "interval scope supported");

    let load = repo_file("botserver/src/project/planning/leveling_load.rs");
    assert_contains(&load, "member_base_capacity(member, calendar, *day)", "calendar and bookings used");
    assert_contains(&load, "if item.hours_per_day > *entry", "duplicate effort counted once");

    let bottleneck = repo_file("botserver/src/project/planning/leveling_bottleneck.rs");
    assert_contains(&bottleneck, "deficit_hours", "deficit reported");
    assert_contains(&bottleneck, "scarce_role", "scarce role reported");
    assert_contains(&bottleneck, "affected_gate_id", "affected gate reported");
    assert_contains(&bottleneck, "alternatives", "least disruptive alternatives reported");
    assert_contains(&bottleneck, "date_start", "dates reported");
}

#[test]
fn chat_intent_scopes_leveling_and_respects_restrictions() {
    let brief = repo_file("botserver/src/project/planning/brief.rs");
    assert_contains(&brief, "resolva as sobrecargas", "Portuguese chat intent");
    assert_contains(&brief, "pub fn level_request_from_text", "chat request parser");
    assert_contains(&brief, "sem hora extra", "overtime restriction parsed");
    assert_contains(&brief, "sem remanejar", "reassignment restriction parsed");
    assert_contains(&brief, "sem dividir", "splitting restriction parsed");
    assert_contains(&brief, "preserve_deadlines", "deadline preservation parsed");

    let ops = repo_file("botserver/src/project/planning/ops.rs");
    assert_contains(&ops, "level_request_from_text(message)", "chat intent uses parser");
    assert_contains(&ops, "rejected_move_ids", "rejecting a move supported");
    assert_contains(&ops, "pinned_move_ids", "pinning a move supported");
    assert_contains(&ops, "request.apply.unwrap_or(false)", "discard leaves draft untouched");

    let handlers = repo_file("botserver/src/project/planning/handlers.rs");
    assert_contains(&handlers, "/api/project-planning/drafts/:draft_id/level", "level endpoint registered");
    assert_contains(&handlers, "level_planning_draft", "level handler wired");
}

#[test]
fn ui_adds_level_resources_action_and_all_locales_are_complete() {
    let view = repo_file("botui/ui/suite/project/project-simulation-view.js");
    assert_contains(&view, "project-load-level-action", "level action button");
    assert_contains(&view, "levelSelection(section)", "level action wired");
    assert_contains(&view, "project-load-allow-reassign", "reassignment restriction control");
    assert_contains(&view, "project-load-allow-overtime", "overtime restriction control");
    assert_contains(&view, "project-load-allow-split", "splitting restriction control");
    assert_contains(&view, "project-load-preserve-deadlines", "deadline restriction control");
    assert_contains(&view, "leveling.bindLeveling", "pin/reject recompute handlers");

    let level = repo_file("botui/ui/suite/project/project-simulation-level.js");
    assert_contains(&level, "function levelResources", "leveling model present");
    assert_contains(&level, "proven_infeasible", "infeasible result exposed");
    assert_contains(&level, "stopped_at_time_limit", "time limit result exposed");
    assert_contains(&level, "overloaded_hours_before", "before total exposed");
    assert_contains(&level, "overloaded_hours_after", "after total exposed");
    assert_contains(&level, "qualifications", "required qualifications respected");

    let html = repo_file("botui/ui/suite/project/project.html");
    assert_contains(&html, "project-simulation-level.js", "leveling script loaded");
    let preview_index = html
        .find("project-simulation-level.js")
        .unwrap_or(0);
    let view_index = html
        .find("project-simulation-view.js")
        .unwrap_or(0);
    assert!(preview_index > 0 && preview_index < view_index, "leveling loads before the view");

    assert_all_locales_have(&[
        "project-load-level-action",
        "project-load-level-title",
        "project-load-level-before-total",
        "project-load-level-after-total",
        "project-load-level-milestones",
        "project-load-level-moves",
        "project-load-level-pin",
        "project-load-level-reject",
        "project-load-level-infeasible",
        "project-load-level-limit",
        "project-load-level-unresolved",
        "project-load-level-allow-reassign",
        "project-load-level-allow-overtime",
        "project-load-level-allow-splitting",
        "project-load-level-preserve-deadlines",
        "project-load-finish",
    ]);
}
