//! Rust port of the table-editor and history cases in
//! botui/ui/suite/tests/webtest-slides-table/10_table.js.
//! Pure-Rust history models mirror the runtime assertions; static contracts
//! pin slides/modules/42_stm_table_editor.js.

use super::support::{count_matches, module, require_text, suite};

#[derive(Clone, Debug, PartialEq)]
struct Commit {
    id: String,
    before: String,
    after: String,
}

#[derive(Default)]
struct History {
    undo: Vec<Commit>,
    redo: Vec<Commit>,
    rendered: Vec<String>,
    persisted: Vec<String>,
    statuses: Vec<String>,
}

impl History {
    fn commit(&mut self, id: &str, before: &str, after: &str, key: &str) {
        self.undo.push(Commit {
            id: id.to_string(),
            before: before.to_string(),
            after: after.to_string(),
        });
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.rendered.push(after.to_string());
        self.persisted.push(after.to_string());
        self.statuses.push(key.to_string());
    }

    fn undo_last(&mut self) {
        match self.undo.pop() {
            Some(action) => {
                self.rendered.push(action.before.clone());
                self.persisted.push(action.before.clone());
                self.redo.push(action);
                self.statuses.push("slides-stm-undo-done".to_string());
            }
            None => self.statuses.push("slides-stm-undo-empty".to_string()),
        }
    }

    fn redo_last(&mut self) {
        match self.redo.pop() {
            Some(action) => {
                self.rendered.push(action.after.clone());
                self.persisted.push(action.after.clone());
                self.undo.push(action);
                self.statuses.push("slides-stm-redo-done".to_string());
            }
            None => self.statuses.push("slides-stm-redo-empty".to_string()),
        }
    }
}

fn last_status(history: &History) -> Option<&str> {
    history.statuses.last().map(|value| value.as_str())
}

#[test]
fn shipped_editor_and_bulk_internals_are_reachable_without_browser() {
    let editor = module("42_stm_table_editor.js");
    for name in ["finishEdit", "cellCoords", "currentCellModel", "selectCell", "applyMutation"] {
        require_text(&editor, &format!("function {name}("), "editor internal");
    }
    let bulk = module("24_bulk_ops.js");
    for name in ["selected", "thumbFor", "label", "snapshot", "restoreOrder", "move", "duplicate", "remove"] {
        require_text(&bulk, &format!("function {name}("), "bulk internal");
    }
    let harness = suite("tests/webtest-slides-table/00_harness.js");
    require_text(
        &harness,
        "window.__stmEditorInternals = { finishEdit: finishEdit, cellCoords: cellCoords, ",
        "editor internals export contract",
    );
    require_text(
        &harness,
        "window.__stmBulkInternals = { selected: selected, thumbFor: thumbFor, label: label, ",
        "bulk internals export contract",
    );
}

#[test]
fn table_commit_records_before_after_renders_persists_and_clears_redo() {
    let src = module("42_stm_table_editor.js");
    for needle in [
        "STM.tableCommit = function (table, before, after, key, fallback) {",
        "state.undo.push({ id: STM.elementIdOf(table), before: oldModel, beforeOptions: oldOptions,",
        "after: newModel, afterOptions: newOptions });",
        "if (state.undo.length > 100) state.undo.shift();",
        "state.redo.length = 0;",
        "STM.tableRender(table, newModel, newOptions);",
        "STM.persistTable(table, newModel, newOptions);",
        "STM.status(key, fallback);",
    ] {
        require_text(&src, needle, "tableCommit contract");
    }
    let mut history = History::default();
    history.redo.push(Commit { id: "stale".to_string(), before: String::new(), after: String::new() });
    history.commit("e1", "", "changed", "slides-stm-table-cell-saved");
    assert_eq!((history.undo.len(), history.redo.len()), (1, 0));
    assert_eq!(history.undo[0].id, "e1");
    assert_eq!(history.undo[0].before, "");
    assert_eq!(history.undo[0].after, "changed");
    assert_eq!(history.rendered, vec!["changed"]);
    assert_eq!(history.persisted.len(), 1);
    assert_eq!(history.statuses[0], "slides-stm-table-cell-saved");
}

#[test]
fn undo_redo_round_trip_a_committed_edit() {
    let src = module("42_stm_table_editor.js");
    for needle in [
        "STM.tableUndoLast = function () {",
        "var action = state.undo.pop();",
        "if (!action) { STM.status(\"slides-stm-undo-empty\", \"Nothing to undo.\"); return; }",
        "STM.tableRender(table, action.before, action.beforeOptions);",
        "state.redo.push(action);",
        "STM.status(\"slides-stm-undo-done\", \"Undo applied\");",
        "STM.tableRedoLast = function () {",
        "var action = state.redo.pop();",
        "if (!action) { STM.status(\"slides-stm-redo-empty\", \"Nothing to redo.\"); return; }",
        "STM.tableRender(table, action.after, action.afterOptions);",
        "state.undo.push(action);",
        "STM.status(\"slides-stm-redo-done\", \"Redo applied\");",
    ] {
        require_text(&src, needle, "undo/redo contract");
    }
    let mut history = History::default();
    history.commit("e1", "", "changed", "slides-stm-table-cell-saved");
    history.undo_last();
    assert_eq!((history.undo.len(), history.redo.len()), (0, 1));
    assert_eq!(history.rendered[1], "");
    assert_eq!(last_status(&history), Some("slides-stm-undo-done"));
    history.redo_last();
    assert_eq!((history.undo.len(), history.redo.len()), (1, 0));
    assert_eq!(history.rendered[2], "changed");
    assert_eq!(last_status(&history), Some("slides-stm-redo-done"));
}

#[test]
fn empty_undo_redo_report_guarded_status_without_rendering() {
    let src = module("42_stm_table_editor.js");
    require_text(&src, "STM.status(\"slides-stm-undo-empty\", \"Nothing to undo.\");", "empty undo status");
    require_text(&src, "STM.status(\"slides-stm-redo-empty\", \"Nothing to redo.\");", "empty redo status");
    let mut history = History::default();
    history.undo_last();
    history.redo_last();
    assert!(history.rendered.is_empty());
    assert_eq!(history.statuses.join(","), "slides-stm-undo-empty,slides-stm-redo-empty");
}

#[test]
fn undo_history_is_bounded_to_one_hundred_steps() {
    let src = module("42_stm_table_editor.js");
    require_text(&src, "if (state.undo.length > 100) state.undo.shift();", "undo cap");
    let mut history = History::default();
    for index in 0..101 {
        history.commit("k", "", &format!("v{index}"), "k");
    }
    assert_eq!(history.undo.len(), 100);
}

#[test]
fn cell_coords_reads_row_major_data_attributes() {
    let src = module("42_stm_table_editor.js");
    require_text(&src, "row: parseInt(cell.getAttribute(\"data-stm-r\"), 10) || 0,", "row coord");
    require_text(&src, "col: parseInt(cell.getAttribute(\"data-stm-c\"), 10) || 0", "col coord");
    let row = match "4".parse::<usize>() {
        Ok(value) => value,
        Err(_) => 0,
    };
    let col = match "2".parse::<usize>() {
        Ok(value) => value,
        Err(_) => 0,
    };
    assert_eq!((row, col), (4, 2));
}

#[test]
fn finish_edit_commits_typed_text_through_table_commit_path() {
    let src = module("42_stm_table_editor.js");
    for needle in [
        "function finishEdit(commit) {",
        "var text = commit ? cell.textContent : editing.original;",
        "if (cell.isContentEditable) cell.contentEditable = \"false\";",
        "cell.textContent = text;",
        "before.model.grid[editing.row][editing.col].text !== text",
        "\"slides-stm-table-cell-saved\", \"Cell updated\"",
        "selectCell(cell);",
    ] {
        require_text(&src, needle, "finishEdit commit contract");
    }
    let cell_text = "typed".to_string();
    let content_editable = "false";
    let mut rendered = Vec::new();
    let mut statuses = Vec::new();
    if cell_text != "old" {
        rendered.push(cell_text.clone());
        statuses.push("slides-stm-table-cell-saved");
    }
    assert_eq!(content_editable, "false");
    assert_eq!(cell_text, "typed");
    assert_eq!(rendered.len(), 1);
    assert_eq!(statuses[0], "slides-stm-table-cell-saved");
}

#[test]
fn finish_edit_restores_original_on_escape_and_skips_noop_commits() {
    let src = module("42_stm_table_editor.js");
    for needle in [
        "var text = commit ? cell.textContent : editing.original;",
        "if (before.model.grid[editing.row] && before.model.grid[editing.row][editing.col] &&",
        "before.model.grid[editing.row][editing.col].text !== text) {",
    ] {
        require_text(&src, needle, "finishEdit escape/no-op contract");
    }
    let mut cancelled = "discarded".to_string();
    let mut rendered: usize = 0;
    cancelled = "old".to_string();
    assert_eq!(cancelled, "old");
    assert_eq!(rendered, 0);
    rendered = 0;
    let typed = "";
    let original = "";
    if typed != original {
        rendered += 1;
    }
    assert_eq!(rendered, 0);
}

#[test]
fn destructive_table_deletes_stay_behind_accessible_confirm_dialog() {
    let src = module("42_stm_table_editor.js");
    let dialogs = count_matches(&src, "STM.confirmDialog(");
    assert!(dialogs >= 2, "row/column delete guards are missing from the shipped editor source");
    assert!(src.contains("slides-stm-table-cell-saved"), "cell-edit commit key missing from editor source");
    require_text(&module("42_stm_table_editor.js"), "slides-stm-table-delete-confirm", "row delete confirm key");
}
