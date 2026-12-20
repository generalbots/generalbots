//! Port of webtest-office-fidelity/101_office_per_user_undo.js (#3210).
//!
//! FOLLOW-UP #3210: the engine is the JS mirror of botsheet/src/collaboration/
//! {merge,undo,anchors,offline}.rs. Two hooks remain outside this slice: the
//! comment resource id (19_notes.js:96) needs a server-side migration of
//! existing thread keys, and the sheet has no row/column insert UI to drive
//! AnchorRegistry.insertRows/deleteRows — both are called from worksheet
//! add/delete today (06_tabs.js).

use super::support::{locale_catalog, read, require_match, require_text, LOCALES};
use super::undo_engine::{AnchorPoint, Change, Engine, HarnessEnv, RemoteOpInput};

const ENGINE: &str = "botui/ui/suite/js/collab-undo.js";
const SHEET_UNDO: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js";
const SHEET_KEYS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js";
const SHEET_API: &str = "botui/ui/suite/sheet/js/constants/05_sheet_api.js";
const SHEET_VERSION: &str = "botui/ui/suite/sheet/js/constants/04b_collab_version.js";
const SLIDES_UNDO: &str = "botui/ui/suite/slides/modules/09_undo.js";
const SHEET_TABS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js";
const SHEET_HTML: &str = "botui/ui/suite/sheet/sheet.html";
const SLIDES_HTML: &str = "botui/ui/suite/slides/slides.html";

fn edit(engine: &mut Engine, env: &mut HarnessEnv, key: &str, value: &str) {
    let before = env.read(key);
    env.apply(key, value);
    engine.note_local(key, &before, value);
}

fn remote(
    engine: &mut Engine,
    env: &mut HarnessEnv,
    key: &str,
    value: &str,
    actor: &str,
    clock: u64,
) {
    env.apply(key, value);
    engine.observe_remote(key, &RemoteOpInput::new(key, actor, clock, value));
}

fn point_of(engine: &Engine, id: u64) -> AnchorPoint {
    match engine.resolve_anchor(id) {
        Some(point) => point,
        None => {
            assert!(false, "anchor {id} did not resolve");
            AnchorPoint {
                space: 0,
                row: 0,
                col: 0,
            }
        }
    }
}

#[test]
fn undo_reverts_only_callers_own_edit_never_peer() {
    let mut engine = Engine::new("alice");
    let mut env = HarnessEnv::new();
    edit(&mut engine, &mut env, "0,0", "alice");
    remote(&mut engine, &mut env, "0,1", "bob", "bob", 10);

    let result = engine.undo(&mut env);
    assert!(result.ok, "the caller's own edit must be undoable");
    assert_eq!(env.read("0,0"), "", "own cell reverted");
    assert_eq!(env.read("0,1"), "bob", "peer cell untouched");
    assert_eq!(engine.undo_depth(Some("bob")), 0, "a peer has no stack");
}

#[test]
fn undo_refuses_once_another_author_overwrote_cell() {
    let mut engine = Engine::new("alice");
    let mut env = HarnessEnv::new();
    edit(&mut engine, &mut env, "2,2", "alice");
    remote(&mut engine, &mut env, "2,2", "bob wins", "bob", 99);

    let result = engine.undo(&mut env);
    assert!(!result.ok, "undo must be refused while a peer wins");
    assert_eq!(result.reason, "overwritten", "reason names peer overwrite");
    assert!(result.applied.is_empty());
    assert_eq!(result.skipped, vec!["2,2".to_string()]);
    assert!(result.retained, "overwritten step stays on the stack");
    assert_eq!(env.read("2,2"), "bob wins", "peer value preserved");
    assert_eq!(env.writes.len(), 0, "no blind write reached transport");
}

#[test]
fn repeated_undo_reverts_full_local_history() {
    let mut engine = Engine::new("alice");
    let mut env = HarnessEnv::new();
    edit(&mut engine, &mut env, "1,1", "first");
    edit(&mut engine, &mut env, "1,1", "second");

    assert!(engine.undo(&mut env).ok, "first undo");
    assert_eq!(env.read("1,1"), "first", "previous text restored");
    assert!(engine.undo(&mut env).ok, "second undo");
    assert_eq!(env.read("1,1"), "", "original edit removed");
    assert!(!engine.undo(&mut env).ok, "third undo runs out of history");

    assert!(engine.redo(&mut env).ok, "redo once");
    assert_eq!(env.read("1,1"), "first", "redo restores the first edit");
}

#[test]
fn bulk_record_undoes_and_redoes_as_one_step() {
    let mut engine = Engine::new("alice");
    let mut env = HarnessEnv::new();
    let record = match engine
        .note_bulk(&[Change::new("3,0", "", "a"), Change::new("3,1", "", "b")])
    {
        Some(record) => record,
        None => {
            assert!(false, "bulk record expected");
            return;
        }
    };
    assert_eq!(record.author, "alice");
    assert_eq!(record.changes.len(), 2);
    env.apply("3,0", "a");
    env.apply("3,1", "b");

    assert!(engine.undo(&mut env).ok, "bulk undo applies");
    assert_eq!(env.read("3,0"), "", "first cell reverted");
    assert_eq!(env.read("3,1"), "", "second cell reverted");
    assert!(engine.redo(&mut env).ok, "bulk redo applies");
    assert_eq!(env.read("3,0"), "a", "first cell redone");
    assert_eq!(env.read("3,1"), "b", "second cell redone");
}

#[test]
fn anchors_survive_insertions_and_orphan_on_delete() {
    let mut engine = Engine::new("alice");
    let id = engine.create_anchor(0, 20, 3);
    for _ in 0..20 {
        engine.insert_rows(0, 0, 1);
    }
    let point = point_of(&engine, id);
    assert_eq!(point.row, 40, "anchor follows its cell down");
    assert_eq!(point.col, 3, "column unchanged");
    assert_eq!(engine.anchor_status(id), Some("live"));

    let other = engine.create_anchor(1, 5, 5);
    engine.insert_columns(0, 0, 4);
    assert_eq!(point_of(&engine, other).col, 5, "other worksheet untouched");

    let column_doomed = engine.create_anchor(1, 5, 2);
    engine.delete_columns(1, 1, 2);
    assert_eq!(engine.anchor_status(column_doomed), Some("orphaned"));

    let doomed = engine.create_anchor(0, 2, 0);
    engine.delete_rows(0, 2, 1);
    assert_eq!(engine.anchor_status(doomed), Some("orphaned"));
    assert_eq!(engine.resolve_anchor(doomed), None);
}

#[test]
fn anchors_persist_per_document_across_reload() {
    let mut engine = Engine::new("alice");
    let id = engine.anchor_at(0, 7, 2);
    assert!(engine.save_anchors("sheet-1"), "anchors persisted");
    engine.reset();
    assert!(engine.load_anchors("sheet-1"), "anchors reloaded");
    assert_eq!(point_of(&engine, id).row, 7, "same anchor id resolves");
}

#[test]
fn offline_intent_survives_reconnect_with_peer_edit() {
    let mut engine = Engine::new("alice");
    let mut env = HarnessEnv::new();
    edit(&mut engine, &mut env, "4,4", "base");
    engine.set_online(false);
    edit(&mut engine, &mut env, "4,4", "alice offline");
    edit(&mut engine, &mut env, "4,4", "alice offline v2");
    edit(&mut engine, &mut env, "9,9", "alice other cell");
    assert_eq!(engine.queue_size(), 2, "one buffered edit per cell");

    let remote_ops = vec![
        RemoteOpInput::new("4,4", "bob", 9, "bob online"),
        RemoteOpInput::new("7,7", "bob", 4, "bob only"),
    ];
    let plan = engine.reconcile(&remote_ops);
    assert_eq!(plan.replay.len(), 2, "both offline cells are replayed");
    assert_eq!(plan.dropped, 1, "superseded duplicate is counted");
    for item in &plan.replay {
        assert!(item.clock > 9, "replay is rebased above observed clock");
    }
    let shared = plan.replay.iter().find(|item| item.key == "4,4");
    match shared {
        Some(item) => assert_eq!(item.value, "alice offline v2"),
        None => assert!(false, "the 4,4 replay is missing"),
    }
    match engine.register("7,7") {
        Some(op) => assert_eq!(op.value, "bob only"),
        None => assert!(false, "remote-only cell is kept"),
    }
}

#[test]
fn flushing_replays_each_queued_edit_once() {
    let mut engine = Engine::new("alice");
    let mut env = HarnessEnv::new();
    engine.set_online(false);
    edit(&mut engine, &mut env, "5,5", "queued value");
    assert_eq!(engine.queue_size(), 1, "edit queued while offline");
    let flushed = engine.flush(&mut env);
    assert_eq!(flushed.synced, 1, "flush resolves one replay");
    assert_eq!(flushed.failed, 0);
    assert_eq!(flushed.dropped, 0);
    assert_eq!(engine.queue_size(), 0, "queue drained before transport");
}

#[test]
fn transport_throw_during_online_undo_keeps_inverse_queued() {
    let mut engine = Engine::new("alice");
    let mut env = HarnessEnv::with_persist_throw();
    edit(&mut engine, &mut env, "6,6", "must survive transport failure");
    assert!(engine.undo(&mut env).ok, "local inverse still applies");
    assert_eq!(env.attempts, 1, "reconnect attempted queued write once");
    assert_eq!(engine.queue_size(), 1, "failed transport retained inverse");
    assert_eq!(env.read("6,6"), "", "local inverse stayed visible");
}

#[test]
fn flush_source_requeues_synchronous_transport_failures() {
    let engine = read(ENGINE);
    assert!(engine.contains("try {\n          result = self.opts.persist"));
    assert!(engine.contains("self.enqueue(item.key, item.value);"));
}

#[test]
fn worksheet_add_delete_shifts_anchors_like_structural_edit() {
    let mut engine = Engine::new("alice");
    let doomed = engine.create_anchor(2, 0, 1);
    let later = engine.create_anchor(4, 3, 3);
    engine.delete_space(2);
    assert_eq!(engine.anchor_status(doomed), Some("orphaned"));
    assert_eq!(point_of(&engine, later).space, 3, "later worksheets shift down");
    engine.insert_space(0);
    assert_eq!(point_of(&engine, later).space, 4, "inserted worksheet shifts right");
}

#[test]
fn both_office_clients_load_shared_per_author_engine() {
    let sheet = read(SHEET_HTML);
    let slides = read(SLIDES_HTML);
    require_text(&sheet, "/suite/js/collab-undo.js", "sheet loads engine");
    require_text(&sheet, "/suite/js/collab-anchors.js", "sheet loads anchors");
    require_text(&slides, "/suite/js/collab-undo.js", "slides loads engine");
    require_text(
        &sheet,
        "/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js",
        "sheet loads extracted key/fill module",
    );
}

#[test]
fn sheet_client_no_longer_persists_whole_snapshot_on_undo() {
    let undo = read(SHEET_UNDO);
    require_text(&undo, "shared.undo()", "undo goes through engine");
    require_text(&undo, "shared.redo()", "redo goes through engine");
    require_text(&undo, "popMine(undoStack)", "undo pops caller entry");
    require_text(&undo, "author: me()", "entries stamped with author");
    require_text(&undo, "applyKey", "inverse ops reach grid via adapter");
    assert!(undo.contains("applySnapshot(entry.old, entry.owner);"));
}

#[test]
fn remote_sheet_ops_win_register_and_failed_writes_queue() {
    require_text(
        &read(SHEET_VERSION),
        "GBUndoEngine.observeRemote",
        "peer op reaches register",
    );
    require_text(
        &read(SHEET_HTML),
        "js/constants/04b_collab_version.js",
        "sheet loads cursor module",
    );
    let api = read(SHEET_API);
    require_text(&api, "GBUndoEngine.enqueue", "offline edit is queued");
    require_text(&api, "queued: true", "caller learns write was queued");
    require_text(
        &read(SHEET_KEYS),
        "document.__saUndoKeysBound",
        "key bindings moved out of 04_undo",
    );
    let tabs = read(SHEET_TABS);
    require_match(
        &tabs,
        concat!(
            r"(?s)await api\(\)\.deleteWorksheet\(target\.index, target\.instance\);\s*",
            r"if \(!result \|\| result\.ok !== true\) \{[^}]*return;\s*\}\s*",
            r#"shiftAnchors\("deleteSpace", target\.index\);"#,
        ),
        "only a successful worksheet deletion shifts anchors at the deleted index",
    );
    require_text(
        &tabs,
        "shiftAnchors(\"insertSpace\", before)",
        "worksheet add shifts anchor registry",
    );
}

#[test]
fn slides_undo_is_per_author_and_refuses_peer_style() {
    let slides = read(SLIDES_UNDO);
    require_text(&slides, "function popMine(stack)", "slides pops caller action");
    require_text(
        &slides,
        "function stillMine(action, expected)",
        "style guard exists",
    );
    require_text(&slides, "notifySkipped()", "skip surfaced to user");
    require_text(&slides, "queueStyle(", "failed persist is queued");
    assert!(!slides.contains("redoStack.pop()"), "slides never pops peer action");
}

#[test]
fn every_locale_carries_new_collaboration_strings() {
    let keys = [
        "collab-undo-skipped",
        "collab-undo-partial",
        "collab-offline-queued",
        "collab-offline-synced",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
        for key in keys {
            require_match(
                &catalog,
                &format!("(?m)^{key}\\s*=\\s*\\S"),
                &format!("{locale} defines {key}"),
            );
        }
    }
}
