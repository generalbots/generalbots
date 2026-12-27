//! Offline Rust contracts for #4306 (canceled/paused overdue exclusion and
//! bounded risk pagination), #4310 (campaign recovery/idempotency), #4311
//! (redistribution preview/handoff) and #4313 (revision-safe task edits).
//! Reads the shipped sources without spawning node or python.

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

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: must not contain `{needle}`");
}

#[test]
fn canceled_and_paused_work_is_excluded_from_counts_and_risk_views() {
    let rules = repo_file("botserver/crates/bottasks/src/task_api/deadline_rules.rs");
    assert_contains(&rules, "\"canceled\",\n    \"cancelled\",", "both canceled spellings");
    assert_contains(&rules, "PAUSED_STATUSES", "paused status set");
    assert_contains(&rules, "RISK_EXCLUDED_STATUS_SQL", "shared SQL status list");
    assert_contains(&rules, "needs_owner_followup", "blocked work is distinct from silence");
    assert_contains(&rules, "due <= now + Duration::hours(DUE_SOON_HOURS)", "inclusive due-soon window");

    let stats = repo_file("botserver/crates/bottasks/src/task_api/stats.rs");
    assert_contains(&stats, "deadline_rules::RISK_EXCLUDED_STATUS_SQL", "stats use shared rule");
    assert_absent(&stats, "status NOT IN ('done','complete','completed','resolved')", "stats exclude canceled");

    let fragments = repo_file("botserver/crates/bottasks/src/task_api/ui_fragments.rs");
    assert_contains(&fragments, "RISK_EXCLUDED_STATUS_SQL", "list uses shared rule");
    assert_contains(&fragments, "pub offset: Option<i64>", "bounded pagination offset");
    assert_contains(&fragments, "pub limit: Option<i64>", "bounded pagination limit");
    assert_contains(&fragments, "due_date ASC NULLS LAST, id ASC", "risk sort by deadline and immutable id");
    assert_contains(&fragments, "ORDER BY {order} LIMIT {limit_placeholder} OFFSET {offset_placeholder}", "bounded SQL pagination");
    assert_contains(&fragments, "SELECT count(*) AS n FROM tasks", "total count for visibility");
    assert_contains(&fragments, "Showing {shown_from}–{shown_to} of {total}", "visible out of total");
    assert_contains(&fragments, "due_bucket(&task.status, task.due_date, now)", "card badge uses shared bucket");
    assert_contains(&fragments, "if risk_filter {", "risk views keep deadline order");

    let filters = repo_file("botui/ui/suite/tasks/tasks-scoped-filters.js");
    assert_contains(&filters, "listRequestSeq", "stale list response guard");
    assert_contains(&filters, "if (seq !== listRequestSeq) return;", "late response ignored");
    assert_contains(&filters, "applyTaskListSelection();", "selection preserved after refresh");
    assert_contains(&filters, "syncTaskFilters", "combined filters refresh");
    let filter_state = repo_file("botui/ui/suite/tasks/tasks-filter-state.js");
    assert_contains(&filter_state, "task-filter-owner", "owner filter");
    assert_contains(&filter_state, "task-filter-priority", "priority filter");
    assert_contains(&filter_state, "task-filter-stage", "stage filter");
    assert_contains(&filter_state, "data-gb-task-page", "pagination controls");
    let html = repo_file("botui/ui/suite/tasks/tasks.html");
    assert_contains(&html, "id=\"task-filter-owner\"", "owner select in page");
    assert_contains(&html, "id=\"task-filter-priority\"", "priority select in page");
    assert_contains(&html, "id=\"task-filter-stage\"", "stage select in page");
}

#[test]
fn task_edits_are_bound_to_editor_instance_and_revision() {
    let types = repo_file("botserver/crates/bottasks/src/types.rs");
    assert_contains(&types, "pub expected_updated_at: Option<DateTime<Utc>>", "revision in PATCH contract");
    let engine = repo_file("botserver/crates/bottasks/src/task_api/engine.rs");
    assert_contains(&engine, "pub(crate) const TASK_CONFLICT", "conflict sentinel");
    assert_contains(&engine, "if current.updated_at != Some(expected)", "pre-check revision");
    assert_contains(&engine, "target = target.filter(updated_at.eq(Some(expected)))", "atomic conditional update");
    assert_contains(&engine, "TASK_CONFLICT.to_string()", "race maps to conflict");
    let handlers = repo_file("botserver/crates/bottasks/src/task_api/handlers.rs");
    assert_contains(&handlers, "StatusCode::CONFLICT", "409 conflict response");
    assert_contains(&handlers, "\"message\": \"conflict\"", "conflict JSON message");

    let save = repo_file("botui/ui/suite/tasks/tasks-edit-save.js");
    assert_contains(&save, "isSameTaskEdit(taskId, instance)", "submission bound to task and editor instance");
    assert_contains(&save, "expected_updated_at: expectedRevision", "PATCH sends expected revision");
    assert_contains(&save, "if (!result.ok)", "HTTP failure never shows success");
    assert_contains(&save, "readTaskResponse", "empty/invalid response handling");
    assert_contains(&save, "if (TasksState.savingTaskEdit) return", "double click submits once");
    assert_contains(&save, "fetchTaskForEdit(taskId)", "preflight failure keeps draft");
    assert_contains(&save, "String(latest.updated_at) !== String(revision)", "stale preflight conflict");
    assert_contains(&save, "if (!isSameTaskEdit(taskId, instance)) return false;", "late response does not close another draft");
    assert_contains(&save, "tasks-edit-conflict-latest", "latest owner/date shown beside draft");
    assert_contains(&save, "if (!overwrite || !isSameTaskEdit(taskId, instance)) return false;", "explicit overwrite choice");
    let decisions = repo_file("botui/ui/suite/tasks/tasks-scoped-decisions.js");
    assert_contains(&decisions, "editingTaskInstance = openInstance", "editor instance token on open");
    assert_contains(&decisions, "TasksState.editingTaskInstance = (TasksState.editingTaskInstance || 0) + 1;", "close invalidates late responses");
}

#[test]
fn redistribution_preview_and_delegated_handoff_are_revision_safe() {
    let model = repo_file("botserver/crates/bottasks/src/task_api/redistribution.rs");
    assert_contains(&model, "pub fn evaluate_redistribution", "pure redistribution evaluation");
    assert_contains(&model, "pub fn remaining_hours", "remaining effort from estimate minus actual");
    assert_contains(&model, "candidate.on_leave", "leave excluded");
    assert_contains(&model, "recent.contains(&candidate.user_id)", "cooldown prior owners");
    assert_contains(&model, "candidate.circular_handoff", "circular handoff risk");
    assert_contains(&model, "before_deadline", "prefer candidate before recovery deadline");
    assert_contains(&model, "free_after", "new free capacity shown");
    assert_contains(&model, "requires_review", "unknown facts require review");
    assert_contains(&model, "policy.moves_in_window >= policy.max_moves", "maximum moves enforced");
    let types = repo_file("botserver/crates/bottasks/src/task_api/redistribution_types.rs");
    assert_contains(&types, "missing_skill", "skills enforced");
    assert_contains(&types, "unknown_skills", "unknown skills require review");
    assert_contains(&types, "unknown_availability", "unknown work is not free");
    assert_contains(&types, "current_owner", "current owner excluded");
    assert_contains(&types, "recent_owner", "cooldown prior owners");
    assert_contains(&types, "insufficient_capacity", "capacity enforced");
    assert_contains(&types, "blocked_by_dependency", "incomplete predecessor routes exception");
    assert_contains(&types, "circular_handoff", "circular handoff risk");
    assert_contains(&types, "max_moves_reached", "maximum moves enforced");
    assert_contains(&types, "pub fn is_automatic_authorized", "active delegation required");
    assert_contains(&types, "pub fn has_automatic_facts", "all required facts present");
    assert_contains(&types, "permitted_team_ids", "permitted team configured");
    assert_contains(&types, "permitted_project_ids", "permitted project configured");
    assert_contains(&types, "backup_pool", "backup pool configured");
    assert_contains(&types, "max_moves", "maximum moves configured");
    assert_contains(&types, "cooldown_days", "cooldown configured");
    assert_contains(&types, "authorized_by", "policy authorizer configured");

    let candidates = repo_file("botserver/crates/bottasks/src/task_api/redistribution_candidates.rs");
    assert_contains(&candidates, "load_branch_tasks", "authoritative branch tasks");
    assert_contains(&candidates, "remaining_hours(row.estimated_hours, row.actual_hours)", "recomputed workload");
    assert_contains(&candidates, "recent_owners", "cooldown history");
    assert_contains(&candidates, "moved_in_window", "move cap history");
    let people = repo_file("botserver/crates/bottasks/src/task_api/redistribution_people.rs");
    assert_contains(&people, "people_person_skills", "authoritative skills");
    assert_contains(&people, "people_time_off", "authoritative leave");
    assert_contains(&people, "project_members", "authoritative project membership");
    assert_contains(&people, "weekly_hours: None", "unknown availability starts unknown");
    assert_absent(&people, "Some(40.0)", "no fabricated 40h default availability");
    assert_contains(&candidates, "all_active_users(conn, branch_id)?", "branch-scoped expansion");
    assert_contains(&people, "u.id <> '00000000-0000-0000-0000-000000000000'", "nil user excluded");
    assert_contains(&people, "NOT ILIKE 'guest\\\\_%@anonymous.local'", "anonymous guests excluded");
    assert_absent(&candidates, "unwrap_or(40.0)", "unknown weekly hours not defaulted to 40");
    assert_absent(&candidates, "or(Some(40.0))", "candidate input never invents capacity");
    assert_contains(&candidates, "parse_weekly_hours(person.custom_fields_text.as_deref())", "weekly hours from person record only");
    assert_contains(&candidates, "is_directory_excluded_user(user_id, email.as_deref())", "client hints cannot introduce guests or nil users");
    assert_contains(&candidates, "let email = user_email(conn, user_id)?;", "explicit hints resolve authoritative email");
    assert_contains(&people, "pub(crate) fn is_guest_email", "guest predicate is unit tested");
    assert_contains(&people, "pub(crate) fn is_directory_excluded_user", "nil and guest exclusion predicate");
    assert_contains(&people, "p.branch_id = $1", "directory expansion is branch scoped");
    assert_contains(&people, "AND u.is_active = true", "only active directory users expand");
    assert_absent(&types, "default_weekly_hours", "candidate hint default removed");

    let handlers = repo_file("botserver/crates/bottasks/src/task_api/redistribution_handlers.rs");
    let support = repo_file("botserver/crates/bottasks/src/task_api/redistribution_support.rs");
    let preview = repo_file("botserver/crates/bottasks/src/task_api/redistribution_preview.rs");
    assert_contains(&support, "MAX_CANDIDATE_HINTS", "candidate hints are bounded");
    assert_contains(&support, "StatusCode::PAYLOAD_TOO_LARGE", "oversized hints return 413");
    assert_contains(&support, "payload_too_large", "413 has a stable error code");
    assert_contains(&support, "pub(crate) fn rejection_response", "JSON rejection is translated to JSON");
    assert_contains(&support, "validate_candidate_hints", "candidate hint validation helper");
    assert_contains(&handlers, "Result<Json<RedistributionExecuteRequest>, JsonRejection>", "execute handles body limit rejection");
    assert_contains(&handlers, "validate_candidate_hints(&payload.candidates)", "execute validates hints before storage");
    assert_contains(&preview, "Result<Json<RedistributionPreviewRequest>, JsonRejection>", "preview handles body limit rejection");
    assert_contains(&preview, "validate_candidate_hints(&payload.candidates)", "preview validates hints before storage");
    let delivery = repo_file("botserver/crates/bottasks/src/deadline_delivery.rs");
    assert_contains(&delivery, "load_authoritative_candidates(", "automatic worker uses authoritative candidates");
    assert_contains(&delivery, "remaining_hours(task.estimated_hours, task.actual_hours)", "automatic worker keeps unknown effort unknown");
    assert_absent(&delivery, "free_hours: (40.0 - committed)", "automatic worker never invents 40h");
    assert_absent(&delivery, "Some(1.0)", "automatic worker never invents effort");
    assert_contains(&support, "Only the authorized lead can run this policy", "automatic policy authorization");
    assert_contains(&support, "policy_inactive", "paused policy blocks stale automatic move");
    assert_contains(&support, "notify_party_once", "both parties notified once");
    assert_contains(&handlers, "pg_advisory_xact_lock", "consistent concurrent transfer reservation");
    assert_contains(&handlers, "if snapshot.updated_at != Some(expected)", "stale move blocked");
    assert_contains(&handlers, "expected_updated_at is required", "revision required for execute");
    assert_contains(&handlers, "UPDATE tasks SET assignee_id = $1, updated_at = NOW()", "only owner changes once");
    assert_contains(&handlers, "WHERE id = $2 AND branch_id = $3 AND updated_at = $4", "atomic expected revision update");
    assert_contains(&handlers, "task_redistribution_events", "decision audit trail");
    assert_contains(&handlers, "insert(\"deduped\".to_string(), json!(true))", "replay same request id harmless");
    assert_contains(&handlers, "owner_replied", "reply after preview blocks stale move");
    assert_contains(&handlers, "suppress_pending_jobs", "old owner reminders cancelled");
    assert_contains(&handlers, "reconcile_task_reminders", "new owner receives future reminders");
    assert_contains(&handlers, "notify_party_once", "both parties notified once");
    assert_contains(&handlers, "decision == \"defer\" || decision == \"reject\"", "lead can defer or reject");
    assert_contains(&handlers, "expected_last_owner_response_at", "reply revision revalidated");

    let lib = repo_file("botserver/crates/bottasks/src/lib.rs");
    assert_contains(&lib, "TASKS_REDISTRIBUTION_PREVIEW", "preview route");
    assert_contains(&lib, "TASKS_REDISTRIBUTION_EXECUTE", "execute route");
    let migration = repo_file("botserver/migrations/6.10.3-task-redistribution/up.sql");
    assert_contains(&migration, "CREATE UNIQUE INDEX IF NOT EXISTS uq_task_redistribution_request", "idempotent event key");
    let ui = repo_file("botui/ui/suite/tasks/tasks-redistribution.js");
    assert_contains(&ui, "/redistribution-preview", "preview makes zero writes");
    assert_contains(&ui, "/redistribution-execute", "explicit execution");
    assert_contains(&ui, "approved: true", "lead approval flag");
    assert_contains(&ui, "expected_updated_at: state.task.updated_at", "UI sends revision");
    assert_contains(&ui, "if (state.busy ||", "double accept guard");
    assert_contains(&ui, "request_id: state.requestId", "retry reuses request id");
    assert_contains(&ui, "backup_id: state.selectedBackupId", "lead can change proposed owner");
    assert_contains(&ui, "previewed_at: state.previewedAt", "preview revision sent");
    assert_contains(&ui, "deferTaskRedistribution", "lead can defer");
    assert_contains(&ui, "rejectTaskRedistribution", "lead can reject");
    assert_contains(&ui, "task-redistribute-backup", "candidate selection explained");
    assert_absent(&ui, "/api/directory/users", "redistribution never loads the full directory");
    assert_contains(&ui, "addLabel(person.user_id", "labels derived from scoped people");
    let data = repo_file("botui/ui/suite/tasks/tasks-redistribution-data.js");
    assert_contains(&data, "return [];", "client sends no directory-sized candidate list");
    assert_absent(&data, "GBTasksCapacity", "client does not synthesize candidate capacity");
    let html = repo_file("botui/ui/suite/tasks/tasks.html");
    assert_contains(&html, "task-redistribute-modal", "redistribution modal included");
    assert_contains(&html, "tasks-redistribution.js", "redistribution module loaded");
    for field in [
        "task-redistribute-trigger",
        "task-redistribute-grace",
        "task-redistribute-skills",
        "task-redistribute-teams",
        "task-redistribute-projects",
        "task-redistribute-pool",
        "task-redistribute-max-moves",
        "task-redistribute-cooldown",
    ] {
        assert_contains(&html, field, "policy field rendered");
    }
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = repo_file(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        for key in [
            "tasks-redistribute-reason = ",
            "tasks-redistribute-backup = ",
            "tasks-redistribute-trigger = ",
            "tasks-redistribute-grace = ",
            "tasks-redistribute-cooldown = ",
            "tasks-redistribute-notify-old-title = ",
            "tasks-redistribute-notify-new-body = ",
        ] {
            assert_contains(&catalog, key, "redistribution catalog key in all locales");
        }
    }
}

#[test]
fn campaign_recovery_hides_denied_data_and_publish_intent_is_idempotent() {
    let state = repo_file("botui/ui/suite/js/campaigns/01_state.js");
    assert_contains(&state, "function campaignApiError(message, status)", "API errors carry HTTP status");
    assert_contains(&state, "campaignApiError(\"Failed to list campaigns: \" + resp.status, resp.status)", "list denial status");
    let monitor = repo_file("botui/ui/suite/js/campaigns/04_monitor.js");
    assert_contains(&monitor, "st.igCampaigns = [];", "denial clears Instagram rows");
    assert_contains(&monitor, "throw e;", "list failure stops Instagram render");
    let recovery = repo_file("botui/ui/suite/campaigns/campaigns-recovery.js");
    assert_contains(&recovery, "studio.state.campaigns = [];", "denial clears campaign data");
    assert_contains(&recovery, "if (publishPending) return Promise.resolve();", "two clicks one pending publication");
    let actions = repo_file("botui/ui/suite/js/campaigns/05_actions.js");
    assert_contains(&actions, "intentFingerprint", "key bound to publication intent");
    assert_contains(&actions, "st.publishIntentFingerprint !== intentFingerprint", "changed intent gets fresh key");
    assert_contains(&actions, "campaignsPublishKey()", "retry keeps idempotency key");
    let audience = repo_file("botui/ui/suite/js/campaigns/08_audience.js");
    assert_contains(&audience, "this.selected = metrics.list_id || \"\";", "saved audience restored with draft");
    let server = repo_file("botserver/crates/botmarketing/src/publish_support.rs");
    assert_contains(&server, "marketing_publish_keys::table", "durable publish ledger");
    assert_contains(&server, "object.insert(\"deduped\".to_string(), json!(true));", "retry replays stored result");
    let migration = repo_file("botserver/migrations/6.9.61-campaign-publish-idempotency/up.sql");
    assert_contains(&migration, "UNIQUE (campaign_id, idempotency_key)", "unique publish key");
}
