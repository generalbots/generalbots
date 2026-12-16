//! Static offline contracts for QA verification issues #4357–#4361.
//! These assertions run through Rust `botcheck` (suite-tools) without node,
//! a browser, a server or a database.

use std::fs;
use std::path::PathBuf;

fn read_repo(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative)).unwrap_or_default()
}

fn function_slice<'a>(source: &'a str, marker: &str, end_marker: &str) -> &'a str {
    let Some(start) = source.find(marker) else {
        return "";
    };
    let rest = &source[start..];
    match rest.find(end_marker) {
        Some(end) if end > 0 => &rest[..end],
        _ => rest,
    }
}

#[test]
fn workspace_page_switch_binds_saves_and_status_to_the_original_page() {
    let inline = read_repo("botui/ui/suite/workspace/workspace-inline.js");
    assert!(!inline.is_empty(), "workspace-inline.js is readable");
    for needle in [
        "var saveChain = Promise.resolve();",
        "var request = saveChain.then(send, send);",
        "if (targetPageId === currentPageId) status(wsT(\"workspace-saved\", \"Saved\"));",
        "title.dataset.pageId = pageId;",
        "var targetPageId = title.dataset.pageId || currentPageId;",
        "savePage({ favorite: next }, targetPageId)",
        "pendingSave = { pageId: pageId, blocks: collectBlocks() };",
        "savePage({ blocks: save.blocks }, save.pageId)",
        "return saveChain;",
        "if (ticket !== pageRequestSeq) return;",
    ] {
        assert!(inline.contains(needle), "workspace save binding missing {needle:?}");
    }
    let save_page = function_slice(&inline, "function savePage(", "function scheduleBlockSave");
    assert!(
        save_page.contains("if (targetPageId === currentPageId) status("),
        "a stale save completion must not mark another page as saved"
    );
    assert!(
        save_page.contains("saveChain.then(send, send)"),
        "page writes are serialized so a newer draft cannot be overwritten out of order"
    );

    let members = read_repo("botui/ui/suite/workspace/workspace-members.js");
    assert!(!members.is_empty(), "workspace-members.js is readable");
    let stale_guard = "seq !== parts.requestSeq || seq !== parts.root.__workspaceMembersSeq";
    assert_eq!(
        members.matches(stale_guard).count(),
        3,
        "all member request continuations guard both the parts and root workspace sequence"
    );
    assert!(
        members.contains("parts.requestSeq = root.__workspaceMembersSeq"),
        "sequence allocation stays shared on the root app instance"
    );
}

#[test]
fn database_csv_import_preserves_quotes_and_pins_the_start_table() {
    let actions = read_repo("botui/ui/suite/database/modules/04_actions.js");
    assert!(!actions.is_empty(), "database 04_actions.js is readable");
    for needle in [
        "cell += '\"';",
        "afterQuote",
        "Unexpected content after a quoted CSV field",
        "The CSV contains an unclosed quoted field.",
        "The CSV contains duplicate header:",
        "has ' + values.length + ' columns; expected ' + headers.length",
        "if (!file || !job || !job.table || job.canceled || job.running) return;",
        "if (DB.importJob && !DB.importJob.completed) DB.importJob.canceled = true;",
    ] {
        assert!(actions.contains(needle), "CSV import contract missing {needle:?}");
    }
    let process_import = function_slice(&actions, "processImport: async function", "showNewTableModal");
    assert!(
        process_import.contains("encodeURIComponent(job.table) + '/row'"),
        "import row writes use the table captured by the import job"
    );
    let loop_start = process_import.find("for (var i = 0; i < job.rows.length").unwrap_or(0);
    let loop_end = process_import
        .find("if (!isCurrentJob()) return;")
        .unwrap_or(process_import.len());
    if loop_start < loop_end {
        let write_loop = &process_import[loop_start..loop_end];
        assert!(
            !write_loop.contains("DB.currentTable"),
            "changing the selected table must never redirect pending import rows"
        );
    }
}

#[test]
fn editor_save_freezes_project_and_keeps_newer_edits_unsaved() {
    let save = read_repo("botui/ui/suite/editor/modules/05_editor_save.js");
    assert!(!save.is_empty(), "editor 05_editor_save.js is readable");
    for needle in [
        "var submittedValue = buffer.value;",
        "var submittedPath = buffer.path;",
        "var submittedProject = buffer.project || E.projectId();",
        "body: JSON.stringify({ path: submittedPath, content: submittedValue })",
        "buffer.saved = submittedValue;",
        "var stillCurrent = buffer.value === submittedValue;",
        "Saved. Newer edits remain unsaved.",
        "Save failed: {error}. Your draft is kept.",
        "E.persistDraft(buffer);",
    ] {
        assert!(save.contains(needle), "editor save contract missing {needle:?}");
    }
    assert!(
        save.contains("encodeURIComponent(submittedProject) + \"/files\""),
        "the POST must target the project frozen when the buffer was submitted"
    );
    assert!(
        !save.contains("encodeURIComponent(E.projectId()) + \"/files\""),
        "the POST must not re-read the active project after switching files"
    );
}

#[test]
fn migration_resume_review_shows_per_surface_checkpoints_and_revisions() {
    let review = read_repo("botui/ui/suite/migration/modules/07e2_resume_review.js");
    assert!(!review.is_empty(), "migration resume review module is readable");
    for needle in [
        "surface.checkpoint_at",
        "confirmed: count(surface.confirmed)",
        "unresolved: count(surface.unresolved)",
        "untouched: count(surface.untouched)",
        "queued_retries",
        "projection.newly_discovered",
        "M.execApi.resumePreview()",
        "checkpoint_revision: projection.revision",
        "plan_revision: projection.plan_revision",
        "reviewed.scope !== scope()",
        "M.execControls.resume(versions)",
    ] {
        assert!(review.contains(needle), "resume review contract missing {needle:?}");
    }
    let open_body = function_slice(&review, "function open()", "function close(");
    assert!(open_body.contains("M.execApi.resumePreview()"));
    assert!(
        !open_body.contains("execApi.resume(") && !open_body.contains("execControls.resume("),
        "opening or refreshing the review never sends an execution request"
    );
    let close_body = function_slice(&review, "function close(", "function confirm(");
    assert!(
        !close_body.contains("execApi") && !close_body.contains("execControls"),
        "canceling the review never sends an execution request"
    );

    let store = read_repo("botserver/src/main_module/migration/engine_store.rs");
    for needle in [
        "COUNT(*) FILTER (WHERE i.payload->>'status' = 'done') AS confirmed",
        "COUNT(*) FILTER (WHERE i.payload->>'status' = 'error') AS unresolved",
        "payload ? 'retry_staged'",
        "'checkpoint_at', c.updated_at",
        "'confirmed', l.confirmed",
        "'unresolved', l.unresolved",
        "'queued_retries', l.queued_retries",
        "FULL OUTER JOIN checkpoints c USING (surface)",
    ] {
        assert!(store.contains(needle), "migration checkpoint projection missing {needle:?}");
    }
    let routes = read_repo("botserver/src/main_module/migration/engine_routes.rs");
    assert!(routes.contains("resume_preview"));
    assert!(routes.contains("projection[\"newly_discovered\"] = json!(0)"));
}

#[test]
fn vault_review_plan_keeps_expiry_separate_and_scopes_workspaces() {
    let plan = read_repo("botui/ui/suite/vault/modules/06_review_plan.js");
    assert!(!plan.is_empty(), "vault review plan module is readable");
    for needle in [
        "if (!item || !item.id || item.status === \"archived\") return;",
        "if (row.status === \"completed\") return \"completed\";",
        "if (!row.dueDate) return \"unscheduled\";",
        "if (!row.owner) return \"unassigned\";",
        "dueDate: plan && plan.dueDate ? String(plan.dueDate) : seededDue(item),",
        "expiry: item.expires_at ? String(item.expires_at) : \"\",",
        "keyOf: function (workspace, recordId, cycleId)",
        "return [workspace, recordId, cycleId].join(\"/\");",
    ] {
        assert!(plan.contains(needle), "vault review plan contract missing {needle:?}");
    }
    let render = read_repo("botui/ui/suite/vault/modules/07_review_plan_render.js");
    assert!(!render.is_empty(), "vault review render module is readable");
    for needle in [
        "if (row.workspace !== workspace) return;",
        "plan.completedAt = at;",
        "plan.history.push({ action: \"completed\"",
        "plan.history.push({ action: \"rescheduled\"",
        "if (state().reviewPending) setRetry(true);",
        "state().reviewPending = { key: key, row: row, mutate: mutate, successMessage: successMessage };",
    ] {
        assert!(render.contains(needle), "vault review render contract missing {needle:?}");
    }
    let render_commit = function_slice(&render, "function commit(", "function completeReview(");
    assert!(
        render_commit.contains("showError(") && render_commit.contains("renderAgenda();"),
        "a failed review save keeps the confirmed schedule rendered with a retry path"
    );
    assert!(
        !render_commit.contains("state().reviewPlans = all;")
            || render_commit.find("planner.store.save(all)").unwrap_or(usize::MAX)
                < render_commit.find("state().reviewPlans = all;").unwrap_or(0),
        "the in-memory plan advances only after the confirmed store write succeeds"
    );
    let html = read_repo("botui/ui/suite/vault/vault.html");
    assert!(html.contains("id=\"vault-review-panel\"") && html.contains("06_review_plan.js"));
}
