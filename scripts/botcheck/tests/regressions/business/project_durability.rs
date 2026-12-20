//! Offline Rust botcheck contract for #4273: acknowledge Project schedule
//! imports and edits only after durable storage succeeds.
//!
//! Source contract over the staged write, revision comparison, idempotent
//! import replay, delete conflict, error propagation and UI draft/retry
//! contracts. The executable isolated-store durability suite (failure
//! injection, concurrent editors, reversed writes, restart/reload, large-plan
//! byte recording) lives in `botserver/crates/botproject/src/service/
//! durability_*_tests.rs` and is checked by the runtime test below. No server,
//! database, browser, Node or Python process is started here.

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

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn staged_commit_persists_before_publish_and_propagates_every_storage_error() {
    let durable = read("botserver/crates/botproject/src/service/durable.rs");
    let with_pool = read("botserver/crates/botproject/src/service/with_pool.rs");
    let service_mod = read("botserver/crates/botproject/src/service/mod.rs");
    let forbidden = read("botserver/crates/botproject/src/handlers/forbidden.rs");

    contains(&durable, "pub(super) async fn commit_staged", "staged mutation entry");
    contains(
        &durable,
        "F: FnOnce(&mut Maps) -> Result<(T, bool), ProjectStoreError>",
        "staged closure reports changed replay",
    );
    contains(&durable, "if !changed {", "idempotent replay skips write");
    contains(&durable, "if project.revision != expected", "revision precondition");
    contains(&durable, "ProjectStoreError::Conflict", "conflict error propagation");
    contains(&durable, "self.persist_staged_org(&staged, org_id).await?;", "persist before publish");
    contains(&durable, "self.publish_staged(staged).await;", "publish only after durable write");
    contains(&durable, "Self::snapshot_org(staged, org_id, next_revision)", "affected org snapshot only");

    contains(&with_pool, "conn.transaction::<usize, ProjectStoreError, _>", "atomic snapshot transaction");
    contains(
        &with_pool,
        "WHERE COALESCE((project_snapshots.payload->>'revision')::bigint, 0) < $3",
        "conditional revision upsert",
    );
    contains(&with_pool, "if affected == 0 {", "stale snapshot rejected");
    contains(&with_pool, "ProjectStoreError::StaleSnapshot", "stale snapshot comparison");
    contains(&with_pool, "ProjectStoreError::TransientStorage", "transient storage identified");
    contains(&with_pool, "snapshot serialization failed", "serialization error propagated");
    contains(&with_pool, "project snapshot worker failed", "worker error propagated");
    contains(&with_pool, "project snapshot write completed org_rows=", "write telemetry");
    contains(&with_pool, "written_bytes={joined}", "bytes written recorded");
    assert!(!with_pool.contains("pub async fn persist_all(&self)"), "silent persist_all removed");
    assert!(!with_pool.contains("persist_all().await"), "no caller may swallow persist errors");
    contains(&with_pool, "SELECT org_id, payload FROM project_snapshots", "restart reload keeps org revisions");

    contains(&service_mod, "pub enum ProjectStoreError", "typed store error");
    contains(&service_mod, "TransientStorage(String)", "explicit transient storage error");
    contains(&service_mod, "impl From<diesel::result::Error> for ProjectStoreError", "SQL error conversion");
    contains(&service_mod, "pub fn is_durable(&self) -> bool", "durability reported explicitly");

    contains(&forbidden, "code\": \"revision_conflict\"", "conflict response code");
    contains(&forbidden, "expected_revision", "conflict comparison expected");
    contains(&forbidden, "current_revision", "conflict comparison current");
    contains(&forbidden, "code\": \"storage_error\"", "storage error response code");
    contains(&forbidden, "durable\": false", "failure is not durable");
    contains(&forbidden, "code\": \"transient_storage\"", "transient response code");
    contains(&forbidden, "transient\": true", "transient marker");

    for source in [&durable, &with_pool, &service_mod, &forbidden] {
        assert!(!source.contains(".unwrap("), "no production unwrap");
        assert!(!source.contains(".expect("), "no production expect");
        assert!(!source.contains("panic!("), "no production panic");
        assert!(!source.contains("#[allow"), "no lint suppression");
    }
}

#[test]
fn imports_and_edits_are_idempotent_revision_checked_and_acknowledged_only_after_commit() {
    let durable = read("botserver/crates/botproject/src/service/durable.rs");
    let add_dependency = read("botserver/crates/botproject/src/service/add_dependency.rs");
    let tracking_service = read("botserver/crates/botproject/src/service/tracking.rs");
    let tracking_handler = read("botserver/crates/botproject/src/handlers/tracking.rs");
    let forbidden = read("botserver/crates/botproject/src/handlers/forbidden.rs");
    let timeline = read("botserver/crates/botproject/src/handlers/get_timeline.rs");
    let tracking = read("botserver/crates/botproject/src/tracking.rs");
    let publish_build = read("botserver/src/project/planning/publish_build.rs");
    let types = read("botserver/crates/botproject/src/types.rs");

    contains(&durable, "pub async fn import_data_durable_checked", "checked durable import");
    contains(&durable, "import_key.as_deref() == Some(key)", "idempotency key lookup");
    contains(&durable, "let mut replay = result;", "replay stored snapshot");
    contains(&durable, "replay.project = existing;", "replay keeps existing project");
    contains(&durable, "return Ok(replay);", "replay returns without write");
    contains(&durable, "old_task_ids", "replace swaps all children atomically");
    contains(&durable, "maps.1.retain(|_, task| task.project_id != project_id)", "old tasks removed in stage");
    contains(&durable, "maps.2.retain(|_, resource| resource.project_id != project_id)", "old resources removed in stage");
    contains(&durable, "maps.3", "assignments remain in stage");
    contains(&timeline, "object.insert(\"durable\".to_string()", "import response acknowledges durable commit");
    contains(&timeline, "object.insert(\"revision\".to_string()", "import response returns committed revision");
    contains(&publish_build, "import_data_durable_checked(", "publish checks source revision at commit");
    contains(&publish_build, "existing_project.as_ref().map(|project| project.revision)", "publish binds expected revision");

    assert!(!add_dependency.contains("persist_all"), "legacy service path no longer persists all orgs");
    assert!(!tracking_service.contains("let _ = self.update"), "tracking never ignores a failed write");
    assert!(!tracking_service.contains("self.update_task("), "tracking writes through staged commit");
    assert!(!tracking_service.contains("self.update_project("), "project updates write through staged commit");
    contains(&tracking_service, "update_task_tracking_durable", "durable tracking task update");
    contains(&tracking_service, "reschedule_remaining_work_durable", "durable remaining-work move");
    contains(&tracking_service, "set_project_status_date_durable", "durable status date");
    contains(&tracking_service, "self.commit_staged(project_id, expected_revision, move |maps|", "tracking stages atomically");
    contains(&tracking, "pub fn reschedule_remaining_work(", "pure schedule helper stays pure");

    contains(&tracking_handler, "update_project_durable(updated, req.base_revision)", "baseline approval durable");
    contains(&tracking_handler, "set_project_status_date_durable(project_id, req.status_date, req.base_revision)", "status date checked");
    contains(&tracking_handler, "update_task_tracking_durable(task.project_id, task_id, &req, req.base_revision)", "actuals checked");
    contains(&tracking_handler, "reschedule_remaining_work_durable(", "reschedule checked");
    contains(&tracking_handler, "TrackingServiceError::Storage(error) => Err(store_error(error))", "tracking storage errors surfaced");

    contains(&forbidden, "create_task_durable(task, req.base_revision)", "task insert checked");
    contains(&forbidden, "update_project_durable(project, req.base_revision)", "project status/update checked");
    contains(&forbidden, "update_task_progress_durable(task_id, req.percent_complete, req.base_revision)", "progress checked");
    contains(&forbidden, "add_dependency_durable(", "dependency checked");
    contains(&timeline, "update_task_durable(task, req.base_revision)", "task edit checked");
    contains(&timeline, "remove_dependency_durable(task_id, req.predecessor_id, req.base_revision)", "dependency removal checked");
    contains(&timeline, "create_resource_durable(resource, req.base_revision)", "resource insert checked");
    contains(&timeline, "assign_resource_durable(", "assignment checked");

    contains(&durable, "pub async fn delete_project_durable", "durable project delete");
    contains(&durable, "pub async fn delete_task_durable", "durable task delete");
    contains(&durable, "pub async fn delete_resource_durable", "durable resource delete");
    contains(&durable, "self.commit_staged(project_id, expected_revision, move |maps|", "delete commits with expected revision");
    contains(&types, "pub struct DeleteRevisionQuery", "delete revision query");
    contains(&types, "pub base_revision: Option<u64>", "delete carries base_revision");
    contains(&timeline, "Query(query): Query<DeleteRevisionQuery>", "delete handlers extract revision");
    contains(&timeline, "delete_task_durable(task_id, query.base_revision)", "task delete checked");
    contains(&timeline, "delete_resource_durable(resource_id, query.base_revision)", "resource delete checked");
    contains(&forbidden, "delete_project_durable(project_id, query.base_revision)", "project delete checked");
    assert!(!tracking_handler.contains(".update_project("), "handler never uses non-durable update");
    assert!(!forbidden.contains(".persist_all("), "handler never bulk persists");
    assert!(!timeline.contains(".persist_all("), "import handler never bulk persists");

    for request in [
        "pub struct UpdateProjectStatusRequest",
        "pub struct CreateTaskRequest",
        "pub struct UpdateProgressRequest",
        "pub struct AddDependencyRequest",
        "pub struct UpdateTaskRequest",
        "pub struct RemoveDependencyRequest",
        "pub struct CreateResourceRequest",
        "pub struct AssignResourceRequest",
        "pub struct CreateBaselineRequest",
        "pub struct UpdateTaskTrackingRequest",
        "pub struct SetStatusDateRequest",
        "pub struct RescheduleRemainingRequest",
        "pub struct DeleteRevisionQuery",
    ] {
        let start = types
            .find(request)
            .unwrap_or_else(|| panic!("missing request struct {request}"));
        let rest = &types[start..];
        let end = rest.find('}').unwrap_or(rest.len());
        assert!(
            rest[..end].contains("base_revision"),
            "{request} carries base_revision"
        );
    }
}

#[test]
fn project_ui_keeps_drafts_and_offers_retry_after_conflicts_and_storage_failures() {
    let import = read("botui/ui/suite/project/project-import.js");
    let state_a = read("botui/ui/suite/project/project-state_a.js");
    let state_b = read("botui/ui/suite/project/project-state_b.js");
    let status_panel = read("botui/ui/suite/project/project-status-panel.js");
    let inspector = read("botui/ui/suite/project/project-task-inspector.js");
    let sheet = read("botui/ui/suite/project/project-task-sheet-edit.js");
    let actuals = read("botui/ui/suite/project/project-tracking-actuals.js");
    let tracking_ui = read("botui/ui/suite/project/project-tracking-ui.js");

    contains(&import, "Idempotency-Key", "import retry key");
    contains(&import, "result.durable === false", "does not acknowledge non-durable response");
    contains(&import, "project-import-unsaved", "unsaved import state");
    contains(&import, "retryNotice", "retry notice helper");
    contains(&import, "action-retry", "retry action offered");
    contains(&import, "action: 'retry'", "retry action wired");
    contains(&import, "typeof projectMutationBody === 'function'", "import uses revision helper");
    contains(&import, "projectMutationBody({ percent_complete: requested })", "progress edit carries revision");
    contains(&import, "projectMutationBody(payload)", "task insert carries revision");
    contains(&import, "projectConflictMessage(data)", "import conflict comparison shown");

    contains(&state_a, "function projectMutationBody(payload)", "mutation body revision helper");
    contains(&state_a, "function projectConflictMessage(data)", "conflict comparison message");
    contains(&state_a, "project-edit-conflict-revisions", "revision comparison catalog key");
    contains(&state_a, "project-edit-conflict", "draft kept conflict message");
    contains(&state_a, "body: JSON.stringify(projectMutationBody({ status }))", "status carries revision");
    contains(&state_b, "projectMutationBody({", "dependency carries revision");
    contains(&status_panel, "body.base_revision", "status panel carries revision");
    contains(&status_panel, "The status change was rejected: {error}. The project and its tasks are unchanged.", "rejected status keeps project");
    contains(&status_panel, "window.projectConflictMessage(data)", "status conflict comparison");

    contains(&inspector, "payload.base_revision", "inspector carries revision");
    contains(&inspector, "window.projectConflictMessage(result.data)", "scheduling conflict comparison");
    contains(&sheet, "function withRevision(payload)", "sheet revision helper");
    contains(&sheet, "withRevision(patch)", "task edit carries revision");
    contains(&sheet, "withRevision(payload)", "task insert carries revision");
    contains(&sheet, "withRevision({", "dependency edit carries revision");
    contains(&sheet, "revision_conflict", "sheet conflict detection");
    contains(&sheet, "Your draft is kept; reload before saving.", "sheet draft kept");
    contains(&sheet, "?base_revision=", "task delete carries revision");
    contains(&actuals, "body.base_revision", "actuals carry revision");
    contains(&actuals, "window.projectConflictMessage(result.data)", "actuals conflict comparison");
    contains(&tracking_ui, "base_revision: project() && project().revision != null", "tracking writes carry revision");
    contains(&tracking_ui, "revision_conflict", "tracking conflict detection");
    assert!(!sheet.contains(".unwrap("), "sheet script stays panic-free");
}

#[test]
fn runtime_durability_tests_inject_failures_concurrency_restart_and_large_plan() {
    let service_mod = read("botserver/crates/botproject/src/service/mod.rs");
    let test_store = read("botserver/crates/botproject/src/service/test_store.rs");
    let support = read("botserver/crates/botproject/src/service/durability_test_support.rs");
    let failures = read("botserver/crates/botproject/src/service/durability_failure_tests.rs");
    let concurrency = read("botserver/crates/botproject/src/service/durability_concurrency_tests.rs");
    let large = read("botserver/crates/botproject/src/service/durability_large_plan_tests.rs");

    contains(&service_mod, "mod test_store;", "isolated snapshot store seam");
    contains(&service_mod, "mod durability_failure_tests;", "failure injection tests wired");
    contains(&service_mod, "mod durability_concurrency_tests;", "concurrency tests wired");
    contains(&service_mod, "mod durability_large_plan_tests;", "large-plan tests wired");
    contains(&test_store, "pub(crate) enum InjectedFailure", "failure injection modes");
    contains(&test_store, "BeforeCommit", "failure before commit");
    contains(&test_store, "DuringCommit", "failure during commit");
    contains(&test_store, "TransientBeforeCommit", "transient storage simulation");
    contains(&test_store, "if existing.revision >= revision", "conditional revision upsert");
    contains(&test_store, "injected SQL failure during commit", "transaction rollback on SQL error");
    contains(&test_store, "state.last_written_bytes = total_bytes", "bytes written recorded");

    contains(&failures, "injected_commit_failures_keep_last_acknowledged_snapshot_and_reload", "failure-before/during test");
    contains(&failures, "InjectedFailure::BeforeCommit", "before-commit injection");
    contains(&failures, "InjectedFailure::DuringCommit", "during-commit injection");
    contains(&failures, "ProjectStoreError::TransientStorage", "transient error propagated");
    contains(&failures, "load_from_db()", "restart reload");
    contains(&failures, "import_retries_are_idempotent_and_leave_no_partial_revision", "idempotent retry test");
    contains(&failures, "Some(777)", "replay ignores stale expected revision");

    contains(&concurrency, "concurrent_editors_conflict_and_reversed_write_completion_keeps_newest", "concurrent editor test");
    contains(&concurrency, "ProjectStoreError::Conflict", "stale edit conflict comparison");
    contains(&concurrency, "ProjectStoreError::StaleSnapshot", "late snapshot rejection");
    contains(&concurrency, "stale_delete_operations_conflict_and_keep_project_intact", "stale delete test");
    contains(&concurrency, "delete_task_durable(task_id, Some(0))", "stale task delete rejected");
    contains(&concurrency, "delete_resource_durable(resource_id, Some(1))", "stale resource delete rejected");
    contains(&concurrency, "delete_project_durable(imported.project.id, Some(2))", "stale project delete rejected");

    contains(&large, "large_plan_edit_rewrites_only_affected_org_and_records_bytes", "large-plan test");
    contains(&large, "bytes_written", "large-plan bytes recorded");
    contains(&large, "unrelated organization snapshot must not be rewritten", "unrelated org untouched");

    contains(&support, "source_uid", "task UIDs compared");
    contains(&support, "WBS for task", "WBS compared");
    contains(&support, "start_date", "dates compared");
    contains(&support, "end_date", "finish dates compared");
    contains(&support, "links for task", "links compared");
    contains(&support, "resource count", "resources compared");
    contains(&support, "assignment count", "assignment counts compared");
}

#[test]
fn conflict_and_import_strings_are_localized_in_every_catalog() {
    let expected = [
        "project-edit-conflict",
        "project-edit-conflict-revisions",
        "project-import-unsaved",
    ];
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in expected {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale} missing {key}"
            );
        }
    }
    let pt = read("botlib/locales/pt-BR/ui-apps-runtime.ftl");
    assert!(pt.contains("project-edit-conflict-revisions = Revisão esperada"));
    assert!(pt.contains("project-import-unsaved = A importação não foi salva"));
    let ja = read("botlib/locales/ja/ui-apps-runtime.ftl");
    assert!(ja.contains("project-import-unsaved = インポートは永続的に保存されませんでした。"));
}
