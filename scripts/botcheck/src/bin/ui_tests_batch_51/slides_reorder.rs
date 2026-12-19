//! Rust port of `issue_3806_slides_reorder_multi_offline.js`.
//!
//! #3806 — moving adjacent selected slides must not undo itself; undo/redo
//! keeps node identity, titles and selection; delete/undo/redo and cancel are
//! single history steps; edge/no-op moves record nothing; a failed restore
//! keeps the history entry for a retry.

use super::common::{read_repo, Checks};
use super::slides_model::SlidesModel;

const SHARED_REL: &str = "botui/ui/suite/slides/modules/20_outline_shared.js";
const BULK_REL: &str = "botui/ui/suite/slides/modules/24_bulk_ops.js";

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

fn fresh() -> SlidesModel {
    let mut model = SlidesModel::new_reorder_fixture(&["A", "B", "C", "D"]);
    model.open_panel();
    model
}

pub fn check() -> Result<(), String> {
    let shared = read_repo(SHARED_REL)?;
    let bulk = read_repo(BULK_REL)?;
    let mut checks = Checks::new();

    checks.contains(&shared, "function soPeekHistory", "history entries are peeked before mutation");
    checks.contains(&shared, "soUndoStack.pop()", "undo pops only after success");
    checks.contains(&shared, "soRedoStack.push(action)", "redo pushes after success");
    checks.contains(&shared, "slides-outline-undo-failed", "undo failure is reported");
    checks.contains(&shared, "slides-outline-nothing-to-redo", "empty redo stack is reported");
    checks.contains(&bulk, "sameOrder", "bulk move detects unchanged edge blocks");
    checks.contains(&bulk, "restoreOrderOrThrow", "restore failures throw");
    checks.contains(&bulk, "Nothing changed", "edge no-op reports Nothing changed");
    checks.contains(&bulk, "Could not change the slide order", "rejected order reports a reason");
    checks.contains(&bulk, "Moved to positions", "move names the resulting positions");
    checks.contains(&bulk, "Slide {n} — {title}", "panel rows carry slide number and title");
    checks.contains(&bulk, "data-i18n-params", "row labels keep translation params");
    checks.contains(&bulk, "data-bulk-key", "selection is restored by thumb key");
    checks.contains(&bulk, "reselect(host, entries)", "panel rows reselect the moved entries");
    checks.contains(&bulk, "slides-outline-bulk-deleted", "delete status is described");
    checks.contains(&bulk, "slides-outline-bulk-move-down", "bulk panel exposes move down");
    checks.contains(&bulk, "slides-outline-bulk-move-up", "bulk panel exposes move up");
    checks.contains(&bulk, "slides-outline-bulk-delete", "bulk panel exposes delete");
    checks.contains(&bulk, "GBSlidesThumbWindow", "bulk actions support the windowed rail");

    let mut model = fresh();
    checks.check(model.order_string() == "ABCD", "initial order");
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "ADBC", "adjacent pair moved down together");
    checks.check(model.status() == "Moved to positions 3, 4", "success names the resulting positions");
    checks.check(!model.undo_disabled(), "one undo entry recorded");
    model.undo();
    checks.check(model.order_string() == "ABCD", "undo restores the exact previous order");
    checks.check(model.row_count() == 4, "panel list rebuilt");
    model.undo();
    checks.check(model.order_string() == "ABCD", "the move recorded exactly one undo entry");

    let mut model = fresh();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-move-up");
    checks.check(model.order_string() == "BCAD", "ascending order for an upward move");
    checks.check(model.status() == "Moved to positions 1, 2", "the upward outcome names its positions");
    model.undo();
    checks.check(model.order_string() == "ABCD", "undo restores the upward move");

    let mut model = fresh();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-move-down");
    model.undo();
    checks.check(model.order_string() == "ABCD", "undo before redo");
    model.redo();
    checks.check(model.order_string() == "ADBC", "redo replays the computed order");

    let mut model = fresh();
    model.select(&[2, 3]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "ABCD", "edge block did not split");
    checks.check(model.undo_disabled(), "no undo entry for an unchanged order");

    let mut model = fresh();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-delete");
    model.confirm_delete();
    checks.check(model.order_string() == "AD", "pair removed");
    model.undo();
    checks.check(model.order_string() == "ABCD", "undo reinserts the removed pair");
    checks.check(model.row_count() == 4, "panel list restored");

    let mut model = fresh();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-delete");
    model.confirm_delete();
    checks.check(model.order_string() == "AD", "pair removed before the cycles");
    model.undo();
    checks.check(model.order_string() == "ABCD", "first undo restores both slides");
    model.redo();
    checks.check(model.order_string() == "AD", "redo removes the same pair again");
    model.undo();
    checks.check(model.order_string() == "ABCD", "second undo restores both slides again");
    checks.check(model.row_count() == 4, "panel list follows the pair");
    model.redo();
    checks.check(model.row_count() == 2, "redo rebuilds two rows");

    let mut model = fresh();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-delete");
    model.cancel_delete();
    checks.check(model.order_string() == "ABCD", "a cancelled delete keeps every slide");
    checks.check(model.undo_disabled(), "a cancelled delete records no history");
    checks.check(model.row_count() == 4, "panel list unchanged");
    checks.check(model.checked_keys() == strings(&["1", "2"]), "the selection survives cancellation");

    let mut model = fresh();
    model.select(&[0]);
    model.run_action("slides-outline-bulk-move-up");
    checks.check(model.order_string() == "ABCD", "the first slide stays first");
    checks.check(model.status() == "Nothing changed", "first-edge no-op is reported");
    model.select(&[3]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "ABCD", "the last slide stays last");
    checks.check(model.undo_disabled(), "edge no-ops record no history");

    let mut model = fresh();
    model.select(&[0, 2]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "BADC", "A and C each pass their unselected neighbour");
    checks.check(model.status() == "Moved to positions 2, 4", "non-adjacent positions are named");
    checks.check(model.checked_keys() == strings(&["0", "2"]), "the same two slides stay selected");
    model.undo();
    checks.check(model.order_string() == "ABCD", "one undo restores the non-adjacent pair");

    let mut model = fresh();
    model.select(&[0, 1, 2, 3]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "ABCD", "a full selection cannot move down");
    model.run_action("slides-outline-bulk-move-up");
    checks.check(model.order_string() == "ABCD", "a full selection cannot move up");
    checks.check(model.undo_disabled(), "no history entry for either edge");

    let mut model = fresh();
    let before = model.node_order();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-move-down");
    let moved = model.node_order();
    checks.check(
        moved == vec![before[0], before[3], before[1], before[2]],
        "the same thumb nodes move, in the computed order",
    );
    let moved_labels = strings(&["Slide 1 — A", "Slide 4 — D", "Slide 2 — B", "Slide 3 — C"]);
    let natural_labels = strings(&["Slide 1 — A", "Slide 2 — B", "Slide 3 — C", "Slide 4 — D"]);
    checks.check(
        model.panel_labels() == moved_labels,
        "panel rows show the real titles in the new order",
    );
    for _ in 0..3 {
        model.undo();
        checks.check(model.node_order() == before, "undo restores identity");
        checks.check(model.panel_labels() == natural_labels, "undo restores the titles");
        checks.check(model.checked_keys() == strings(&["1", "2"]), "undo keeps B+C selected");
        model.redo();
        checks.check(model.node_order() == moved, "redo replays identity");
        checks.check(model.panel_labels() == moved_labels, "redo replays the titles");
        checks.check(model.checked_keys() == strings(&["1", "2"]), "redo keeps B+C selected");
    }

    let mut model = fresh();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "ADBC", "pair moved before the failure");
    model.set_sidebar_present(false);
    model.undo();
    checks.check(model.status() == "Undo failed", "the failure is reported");
    checks.check(!model.undo_disabled(), "the history entry survives the failure");
    model.redo();
    checks.check(model.status() == "Nothing to redo", "nothing moved to the redo stack");
    model.set_sidebar_present(true);
    model.undo();
    checks.check(model.order_string() == "ABCD", "a retried undo restores the pair");
    checks.check(model.undo_disabled(), "the entry left the undo stack on success");
    model.redo();
    checks.check(model.order_string() == "ADBC", "the entry reached the redo stack only after success");

    checks.finish("issue_3806_slides_reorder_multi")
}
