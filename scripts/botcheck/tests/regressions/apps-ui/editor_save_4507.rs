//! Offline Rust botcheck regression for issue #4507.
//!
//! Executes the shipped shared Editor modules (04_editor_changes.js and
//! 05_editor_save.js) inside QuickJS with a minimal DOM, draft store and
//! controllable API. No JavaScript test file, Node or browser is used.

use rquickjs::{Context, Runtime};
use std::fs;
use std::path::Path;

const DIFF_JS: &str =
    include_str!("../../../../../botui/ui/suite/editor/modules/03b_editor_diff.js");
const CHANGES_JS: &str =
    include_str!("../../../../../botui/ui/suite/editor/modules/04_editor_changes.js");
const SAVE_JS: &str =
    include_str!("../../../../../botui/ui/suite/editor/modules/05_editor_save.js");
const MAX_JOBS: usize = 20_000;


#[path = "editor_save_4507/harness.rs"]
#[path = "editor_save_4507/harness.rs"]
mod harness;


fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root");
    fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

fn run_scenario(scenario: &str) -> String {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let script = format!(
        "var __checks = 0;\n\
         function check(condition, message) {{\n\
             if (!condition) throw new Error('check failed: ' + message);\n\
             __checks += 1;\n\
         }}\n\
         (async function () {{\n{scenario}\n}})().then(function () {{\n\
             globalThis.__RESULT__ = 'OK:' + __checks;\n\
         }}, function (error) {{\n\
             globalThis.__RESULT__ = 'FAIL:' + (error && error.stack ? error.stack : String(error));\n\
         }});"
    );
    context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(harness::HARNESS_JS)
            .map_err(|error| format!("load harness: {error}"))?;
        ctx.eval::<(), _>(DIFF_JS)
            .map_err(|error| format!("load diff: {error}"))?;
        ctx.eval::<(), _>(CHANGES_JS)
            .map_err(|error| format!("load changes: {error}"))?;
        ctx.eval::<(), _>(SAVE_JS)
            .map_err(|error| format!("load save: {error}"))?;
        ctx.eval::<(), _>(script.as_str())
            .map_err(|error| format!("load scenario: {error}"))?;
        Ok(())
    })
    .expect("quickjs setup");
    let mut jobs = 0usize;
    while runtime.is_job_pending() {
        assert!(jobs < MAX_JOBS, "scenario exceeded its Promise job budget");
        if let Err(error) = runtime.execute_pending_job() {
            panic!("scenario raised inside a Promise job: {error}");
        }
        jobs += 1;
    }
    context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"))
        .expect("read scenario result")
}

#[test]
fn normal_same_project_save_sends_verified_revision_and_clears_draft() {
    let result = run_scenario(r#"
        window.__setFetchHandler(function (req) {
            if (req.method === "GET" && req.project === "A" && req.path === "README.md") {
                return Promise.resolve(makeResponse(200, {
                    success: true, content: "A base", revision: "revA1"
                }));
            }
            if (req.method === "POST" && req.project === "A" && req.path === "README.md") {
                return Promise.resolve(makeResponse(200, { success: true, path: "README.md", revision: "revA2" }));
            }
            return Promise.resolve(makeResponse(500, { success: false }));
        });
        var a = await openProjectFile("A", "README.md");
        check(!!a && a.project === "A" && a.path === "README.md", "A buffer identity");
        editBuffer(a, "A edited");
        check(draftOf("A", "README.md") && draftOf("A", "README.md").c === "A edited",
            "A draft written");
        var beforeReq = __REQUESTS__.length;
        var beforeNotes = __NOTIFICATIONS__.length;
        var pending = window.GBEditorChanges.saveBuffer(a, false);
        await pending;
        await flush();
        var writes = __REQUESTS__.slice(beforeReq);
        check(writes.length === 2, "verify then write: " + JSON.stringify(writes));
        check(writes[0].method === "GET" && writes[0].project === "A" &&
            writes[0].path === "README.md", "verification targets A");
        check(writes[1].method === "POST" && writes[1].project === "A" &&
            writes[1].path === "README.md", "write targets A");
        check(writes[1].body.content === "A edited", "write carries buffer value");
        check(writes[1].body.expected_revision === "revA1",
            "write carries the verified revision: " + JSON.stringify(writes[1].body));
        check(a.saved === "A edited" && a.server === "A edited", "buffer marked saved");
        check(!draftOf("A", "README.md"), "A draft cleared after clean save");
        check(__NOTIFICATIONS__.slice(beforeNotes).some(function (note) {
            return note && note.successful === true;
        }), "success notification reported");
        check(document.getElementById("editor-change-state").textContent === "Saved.",
            "saved state shown");
    "#);
    assert!(result.starts_with("OK:"), "{result}");
}

#[test]
fn in_flight_edit_stays_unsaved_and_in_draft() {
    let result = run_scenario(r#"
        var writeStarted = deferred();
        window.__setFetchHandler(function (req) {
            if (req.method === "GET" && req.project === "A") {
                return Promise.resolve(makeResponse(200, {
                    success: true, content: "A base", revision: "revA1"
                }));
            }
            if (req.method === "POST" && req.project === "A") {
                return writeStarted.promise;
            }
            return Promise.resolve(makeResponse(500, { success: false }));
        });
        var a = await openProjectFile("A", "README.md");
        editBuffer(a, "first edit");
        var pending = window.GBEditorChanges.saveBuffer(a, false);
        await flush();
        check(__REQUESTS__.filter(function (r) { return r.method === "POST"; }).length === 1,
            "write is in flight");
        editBuffer(a, "second edit during save");
        writeStarted.resolve(makeResponse(200, { success: true, path: "README.md", revision: "revA2" }));
        await pending;
        await flush();
        check(a.saved === "first edit", "only submitted value is recorded as saved");
        check(a.value === "second edit during save", "newer edit remains in the buffer");
        check(draftOf("A", "README.md") && draftOf("A", "README.md").c === "second edit during save",
            "newer edit remains in A draft");
        check(document.getElementById("editor-change-state").textContent.indexOf(
            "Newer edits remain unsaved") !== -1, "save-ahead state shown");
    "#);
    assert!(result.starts_with("OK:"), "{result}");
}

#[test]
fn project_switch_during_verification_aborts_and_keeps_draft() {
    let result = run_scenario(r#"
        var verifyRead = deferred();
        var reads = 0;
        window.__setFetchHandler(function (req) {
            if (req.method === "GET" && req.project === "A" && req.path === "README.md") {
                reads += 1;
                if (reads === 1) {
                    return Promise.resolve(makeResponse(200, {
                        success: true, content: "A base", revision: "revA1"
                    }));
                }
                return verifyRead.promise;
            }
            if (req.method === "POST") {
                return Promise.resolve(makeResponse(200, { success: true, path: "README.md", revision: "revA2" }));
            }
            return Promise.resolve(makeResponse(500, { success: false }));
        });
        var a = await openProjectFile("A", "README.md");
        editBuffer(a, "A pending edit");
        var beforeReq = __REQUESTS__.length;
        var pending = window.GBEditorChanges.saveBuffer(a, false);
        await flush();
        var beforeSwitch = __REQUESTS__.slice(beforeReq);
        check(beforeSwitch.length === 1 && beforeSwitch[0].method === "GET" &&
            beforeSwitch[0].project === "A", "verification starts on A");
        window.vibeProjectId = "B";
        verifyRead.resolve(makeResponse(200, {
            success: true, content: "A base", revision: "revA1"
        }));
        await pending;
        await flush();
        var afterSwitch = __REQUESTS__.slice(beforeReq);
        check(afterSwitch.length === 1, "no write after project switch: " + JSON.stringify(afterSwitch));
        check(a.saved === "A base", "A buffer is not marked saved");
        check(draftOf("A", "README.md") && draftOf("A", "README.md").c === "A pending edit",
            "A draft survives the switch");
        check(!draftOf("B", "README.md"), "B has no synthetic draft");
        check(__REQUESTS__.every(function (r) { return r.project !== "B"; }),
            "no request silently targets B");
    "#);
    assert!(result.starts_with("OK:"), "{result}");
}

#[test]
fn switch_before_queued_retry_and_late_response_cannot_save_other_buffer() {
    let result = run_scenario(r#"
        var firstWrite = deferred();
        window.__setFetchHandler(function (req) {
            if (req.method === "GET" && req.project === "A") {
                return Promise.resolve(makeResponse(200, {
                    success: true, content: "A base", revision: "revA1"
                }));
            }
            if (req.method === "POST" && req.project === "A") {
                return firstWrite.promise;
            }
            if (req.method === "GET" && req.project === "B") {
                return Promise.resolve(makeResponse(200, {
                    success: true, content: "B base", revision: "revB1"
                }));
            }
            return Promise.resolve(makeResponse(500, { success: false }));
        });
        var a = await openProjectFile("A", "README.md");
        editBuffer(a, "A first");
        var first = window.GBEditorChanges.saveBuffer(a, false);
        await flush();
        editBuffer(a, "A second");
        var queued = window.GBEditorChanges.saveBuffer(a, false);
        var b = await openProjectFile("B", "README.md");
        check(!!b && b !== a && b.project === "B", "B has its own buffer");
        check(window.GBEditorChanges.buffers["README.md"] === b,
            "current project path resolves B buffer");
        editBuffer(b, "B edited");
        var beforeNotes = __NOTIFICATIONS__.length;
        document.getElementById("editor-change-state").textContent = "B state";
        var postsBefore = __REQUESTS__.filter(function (r) { return r.method === "POST"; }).length;
        firstWrite.resolve(makeResponse(200, { success: true, path: "README.md", revision: "revA2" }));
        await first;
        await queued;
        await flush();
        check(__REQUESTS__.filter(function (r) { return r.method === "POST"; }).length === postsBefore,
            "queued retry sends no write after the switch");
        check(__REQUESTS__.every(function (r) {
            return !(r.project === "B" && r.method === "POST");
        }), "no request silently changes target to B");
        check(a.saved === "A first", "A records only the value it wrote");
        check(draftOf("A", "README.md") && draftOf("A", "README.md").c === "A second",
            "A keeps the newer queued draft");
        check(b.saved === "B base" && b.value === "B edited", "B buffer is untouched by A response");
        check(draftOf("B", "README.md") && draftOf("B", "README.md").c === "B edited",
            "B draft is untouched by A response");
        check(!__NOTIFICATIONS__.slice(beforeNotes).some(function (note) {
            return note && note.successful === true;
        }), "late A success is not reported as B saved");
        check(document.getElementById("editor-change-state").textContent === "B state",
            "late A response leaves B status unchanged");
    "#);
    assert!(result.starts_with("OK:"), "{result}");
}

#[test]
fn reopen_other_project_resolves_conflict_with_bound_identity() {
    let result = run_scenario(r#"
        var phase = "openA";
        var forceBodies = [];
        window.__setFetchHandler(function (req) {
            if (req.method === "GET" && req.project === "A") {
                if (phase === "openA") {
                    return Promise.resolve(makeResponse(200, {
                        success: true, content: "A base", revision: "revA1"
                    }));
                }
                return Promise.resolve(makeResponse(200, {
                    success: true, content: "A disk", revision: "revA2"
                }));
            }
            if (req.method === "GET" && req.project === "B") {
                if (phase === "openB") {
                    return Promise.resolve(makeResponse(200, {
                        success: true, content: "B base", revision: "revB1"
                    }));
                }
                return Promise.resolve(makeResponse(200, {
                    success: true, content: "B disk", revision: "revB2"
                }));
            }
            if (req.method === "POST" && req.project === "A") {
                forceBodies.push(req.body);
                return Promise.resolve(makeResponse(200, { success: true, path: "README.md", revision: "revA3" }));
            }
            if (req.method === "POST" && req.project === "B") {
                return Promise.resolve(makeResponse(500, { success: false }));
            }
            return Promise.resolve(makeResponse(500, { success: false }));
        });
        var a = await openProjectFile("A", "README.md");
        editBuffer(a, "A mine");
        phase = "saveA";
        var reqBeforeA = __REQUESTS__.length;
        await window.GBEditorChanges.saveBuffer(a, false);
        await flush();
        var conflictReqs = __REQUESTS__.slice(reqBeforeA);
        check(conflictReqs.every(function (r) { return r.method === "GET"; }),
            "conflict preflight writes nothing");
        check(a.conflict && a.conflict.project === "A" && a.conflict.revision === "revA2",
            "A conflict bound to A and its disk revision");
        check(draftOf("A", "README.md") && draftOf("A", "README.md").c === "A mine",
            "A draft survives conflict");

        phase = "openB";
        var b = await openProjectFile("B", "README.md");
        check(b !== a && b.project === "B" && b.value === "B base",
            "reopening project B opens B's own buffer");
        editBuffer(b, "B mine");
        phase = "saveB";
        await window.GBEditorChanges.saveBuffer(b, false);
        await flush();
        check(b.conflict && b.conflict.project === "B" && b.conflict.revision === "revB2",
            "B conflict bound to B");
        check(draftOf("B", "README.md") && draftOf("B", "README.md").c === "B mine",
            "B draft survives conflict");
        check(a.conflict && a.conflict.project === "A", "B conflict leaves A conflict intact");
        click("[data-editor-use-disk]");
        check(b.value === "B disk" && b.saved === "B disk" && !b.conflict,
            "resolving B conflict uses B disk version");
        check(!draftOf("B", "README.md"), "B draft cleared after using disk");
        check(a.value === "A mine" && a.conflict && a.conflict.project === "A",
            "B resolution does not touch A");

        phase = "backA";
        await openProjectFile("A", "README.md");
        check(window.GBEditorChanges.buffers["README.md"] === a,
            "reopening project A restores A's buffer");
        click("[data-editor-keep-mine]");
        await flush();
        check(forceBodies.length === 1, "only A receives the keep-mine write");
        check(forceBodies[0].path === "README.md" && forceBodies[0].content === "A mine",
            "A write carries A content");
        check(forceBodies[0].expected_revision === "revA2",
            "A write compares against the conflict disk revision");
        check(a.saved === "A mine" && !a.conflict, "A conflict resolved by writing A");
        check(!draftOf("A", "README.md"), "A draft cleared after resolving conflict");
        check(b.saved === "B disk" && b.value === "B disk",
            "B file version remains the disk version resolved earlier");
        check(__REQUESTS__.every(function (r) {
            return !(r.method === "POST" && r.project === "B");
        }), "no write silently targets B");
    "#);
    assert!(result.starts_with("OK:"), "{result}");
}

#[test]
fn write_time_revision_conflict_keeps_draft_and_targets_buffer() {
    let result = run_scenario(r#"
        window.__setFetchHandler(function (req) {
            if (req.method === "GET" && req.project === "A") {
                return Promise.resolve(makeResponse(200, {
                    success: true, content: "A base", revision: "revA1"
                }));
            }
            if (req.method === "POST" && req.project === "A") {
                return Promise.resolve(makeResponse(409, {
                    success: false, path: "README.md", content: "A disk",
                    revision: "revA2", error: "file changed on disk; write rejected"
                }));
            }
            return Promise.resolve(makeResponse(500, { success: false }));
        });
        var a = await openProjectFile("A", "README.md");
        editBuffer(a, "A mine");
        var beforeReq = __REQUESTS__.length;
        var beforeNotes = __NOTIFICATIONS__.length;
        await window.GBEditorChanges.saveBuffer(a, false);
        await flush();
        var writes = __REQUESTS__.slice(beforeReq);
        check(writes.length === 2 && writes[1].method === "POST" &&
            writes[1].body.expected_revision === "revA1",
            "write sends the verified revision: " + JSON.stringify(writes));
        check(a.saved === "A base" && a.value === "A mine", "conflict does not mark buffer saved");
        check(a.conflict && a.conflict.project === "A" &&
            a.conflict.revision === "revA2" && a.server === "A disk",
            "conflict adopts the returned disk version");
        check(draftOf("A", "README.md") && draftOf("A", "README.md").c === "A mine",
            "draft survives a write-time revision conflict");
        check(!__NOTIFICATIONS__.slice(beforeNotes).some(function (note) {
            return note && note.successful === true;
        }), "write conflict is not reported as saved");
    "#);
    assert!(result.starts_with("OK:"), "{result}");
}

#[test]
fn server_compares_expected_revision_at_write_time() {
    let harness = read("botserver/crates/botvibe/src/harness/conditional_write.rs");
    let serve = read("botserver/crates/botvibe/src/projects_api/workspace_serve.rs");
    let files = read("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
    let workspace = read("botserver/crates/botvibe/src/projects_api/workspace.rs");
    assert!(harness.contains("WORKSPACE_WRITE_LOCK"));
    assert!(harness.contains("content_revision"));
    assert!(harness.contains("write_rel_file_checked"));
    assert!(harness.contains("if current_revision != expected"));
    assert!(harness.contains("WriteRelFileOutcome::Conflict"));
    assert!(workspace.contains("expected_revision"));
    assert!(workspace.contains("revision: Option<String>"));
    assert!(files.contains("harness::content_revision(&bytes)"));
    assert!(serve.contains("expected_revision"));
    assert!(serve.contains("harness::write_rel_file_checked"));
    assert!(serve.contains("StatusCode::CONFLICT"));
    assert!(serve.contains("WriteRelFileOutcome::Conflict"));
    assert!(serve.find("current_revision != expected").is_some()
        || harness.find("if current_revision != expected").is_some());
}

#[test]
fn new_editor_save_strings_exist_in_all_ten_locales() {
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        assert!(catalog.contains("editor-save-project-changed = "), "{locale} missing project-changed copy");
        assert!(catalog.contains("editor-save-buffer-invalid = "), "{locale} missing buffer-invalid copy");
    }
    let save = read("botui/ui/suite/editor/modules/05_editor_save.js");
    assert!(save.contains("expected_revision: expectedRevision"));
    assert!(save.contains("editor-save-project-changed"));
    assert!(save.contains("editor-save-buffer-invalid"));
}
