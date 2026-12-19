//! Rust port of `issue_3806_slides_bulk_rail_structure_offline.js`.
//!
//! #3806 — bulk move must survive the server's `.sl-thumb-rail` wrapper,
//! persist model order, restore the selection and panel rows, and support a
//! windowed rail whose model owns the order source.

use super::common::{read_repo, Checks};
use super::slides_model::SlidesModel;

const SHARED_REL: &str = "botui/ui/suite/slides/modules/20_outline_shared.js";
const BULK_REL: &str = "botui/ui/suite/slides/modules/24_bulk_ops.js";
const BRIDGE_REL: &str = "botserver/crates/botslides/src/ui_fragments/get_bridge.rs";

fn keys(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

fn fresh() -> SlidesModel {
    let mut model = SlidesModel::new_rail_fixture();
    model.open_panel();
    model
}

pub fn check() -> Result<(), String> {
    let shared = read_repo(SHARED_REL)?;
    let bulk = read_repo(BULK_REL)?;
    let bridge = read_repo(BRIDGE_REL)?;
    let mut checks = Checks::new();

    checks.contains(&bridge, "class=\"sl-thumb-rail\"", "server thumbnails keep the rail wrapper");
    checks.contains(&shared, "function soPeekHistory", "outline kit peeks history before moving entries");
    checks.contains(&shared, "closest(\".sl-thumb\")", "outline kit resolves wrapped thumbs");
    checks.contains(&shared, "soUndoStack.pop()", "undo pops only after a successful restore");
    checks.contains(&shared, "soRedoStack.push(action)", "redo pushes after a successful restore");
    checks.contains(&shared, "slides-outline-undo-failed", "undo failure is reported");
    checks.contains(&shared, "slides-outline-nothing-to-redo", "empty redo stack is reported");
    checks.contains(&bulk, "closest(\".sl-thumb\")", "bulk actions resolve wrapped thumbs via closest");
    checks.contains(&bulk, ".sl-thumb-rail", "bulk actions resolve the rail wrapper");
    checks.contains(&bulk, "api.setOrder(host, ordered)", "windowed rail restores through setOrder");
    checks.contains(&bulk, "restoreOrderOrThrow", "failed restore fails the history entry");
    checks.contains(&bulk, "Nothing changed", "edge no-op reports Nothing changed");
    checks.contains(&bulk, "Could not change the slide order", "rejected move is reported");
    checks.contains(&bulk, "Moved to positions", "move names the resulting positions");
    checks.contains(&bulk, "renderRows(host)", "move rebuilds the panel rows");
    checks.contains(&bulk, "reselect(host, entries)", "move restores the selection");
    checks.contains(&bulk, "data-bulk-key", "row selection is restored by thumb key");
    checks.contains(&bulk, "slides-outline-bulk-move-down", "bulk panel has Move down");
    checks.contains(&bulk, "slides-outline-bulk-move-up", "bulk panel has Move up");
    checks.contains(&bulk, "slides-outline-bulk-delete", "bulk panel has Delete");
    checks.contains(&bulk, "GBSlidesThumbWindow", "bulk actions use the windowed rail API");
    checks.check(shared.lines().count() <= 450, "outline shared module stays under 450 lines");
    checks.check(bulk.lines().count() <= 450, "bulk ops module stays under 450 lines");

    let mut model = fresh();
    checks.check(model.order_string() == "ABCD", "initial order");
    checks.check(model.row_count() == 4, "four panel rows");
    let pushes_before = model.history_pushes();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "ADBC", "adjacent pair moved down through the rail");
    checks.check(
        model.history_pushes() == pushes_before + 1,
        "exactly one undo entry",
    );
    checks.check(model.sidebar_direct_thumbs() == 0, "thumbs stay inside the .sl-thumb-rail wrapper");
    checks.check(model.rail_child_count() == 4, "the wrapper still holds four thumbs");
    checks.check(
        model.persisted() == Some(keys(&["a", "d", "b", "c"])),
        "new order persisted",
    );
    checks.check(model.checked_indices() == vec![1, 2], "moved selection persists");
    checks.check(model.row_count() == 4, "panel list rebuilt");
    model.undo();
    checks.check(model.order_string() == "ABCD", "undo restores A B C D");
    checks.check(
        model.persisted() == Some(keys(&["a", "b", "c", "d"])),
        "undo restores the payload",
    );
    checks.check(model.rail_child_count() == 4, "undo keeps the rail wrapper");

    let mut model = fresh();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-move-up");
    checks.check(model.order_string() == "BCAD", "adjacent pair moved up through the rail");
    checks.check(
        model.persisted() == Some(keys(&["b", "c", "a", "d"])),
        "upward order persisted",
    );
    model.undo();
    checks.check(model.order_string() == "ABCD", "undo restores A B C D");

    let mut model = SlidesModel::new_rail_fixture();
    model.open_panel();
    model.set_windowed(true);
    model.open_panel();
    checks.check(
        model.row_count() == 4,
        "panel rows come from the rail model, not the mounted slice",
    );
    let pushes_before = model.history_pushes();
    model.select(&[1, 2]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "ADBC", "windowed model order moved");
    checks.check(
        model.key_order_string() == "a,d,b,c",
        "setOrder received the reordered model",
    );
    checks.check(
        model.persisted() == Some(keys(&["a", "d", "b", "c"])),
        "windowed order persisted",
    );
    checks.check(
        model.history_pushes() == pushes_before + 1,
        "one undo entry for the windowed move",
    );
    model.undo();
    checks.check(model.order_string() == "ABCD", "undo restores the windowed model");
    checks.check(
        model.persisted() == Some(keys(&["a", "b", "c", "d"])),
        "undo restores the payload",
    );

    let mut model = fresh();
    let pushes_before = model.history_pushes();
    model.select(&[2, 3]);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.order_string() == "ABCD", "edge block stays intact");
    checks.check(
        model.history_pushes() == pushes_before,
        "no undo entry for an unchanged order",
    );
    checks.check(model.status() == "Nothing changed", "the no-op is reported, not silent");

    let mut model = SlidesModel::new_rail_fixture();
    model.open_panel();
    model.set_windowed(true);
    model.open_panel();
    let pushes_before = model.history_pushes();
    model.select(&[1, 2]);
    model.set_window_reject(true);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(
        model.history_pushes() == pushes_before,
        "a rejected apply records no history",
    );
    checks.check(
        model.status() == "Could not change the slide order",
        "the rejected move is reported",
    );
    checks.check(model.order_string() == "ABCD", "the rejected apply leaves the model whole");
    model.set_window_reject(false);
    model.run_action("slides-outline-bulk-move-down");
    checks.check(model.key_order_string() == "a,d,b,c", "the pair moved");
    checks.check(
        model.history_pushes() == pushes_before + 1,
        "exactly one undo entry",
    );
    model.set_window_reject(true);
    model.undo();
    checks.check(model.status() == "Undo failed", "a rejected windowed restore is reported");
    checks.check(!model.undo_disabled(), "the history entry survives the rejected restore");
    checks.check(
        model.key_order_string() == "a,d,b,c",
        "a rejected restore does not append DOM nodes behind the model",
    );
    model.set_window_reject(false);
    model.undo();
    checks.check(
        model.key_order_string() == "a,b,c,d",
        "the retried undo restores the windowed model",
    );
    checks.check(model.order_string() == "ABCD", "rail and panel agree after the retry");
    checks.check(model.row_count() == 4, "panel list rebuilt");

    checks.finish("issue_3806_slides_bulk_rail_structure")
}
