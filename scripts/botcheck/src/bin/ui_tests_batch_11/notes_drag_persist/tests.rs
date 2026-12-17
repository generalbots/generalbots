use super::super::common::{check, suite_file};
use super::*;

#[test]
fn notes_fresh_note_gets_coordinates_and_drag_persists() {
    let mut env = NotesEngine::new();
    let ts = env.add("buy milk");
    check(env.cards.len() == 1, "the note rendered as a card");
    let fresh = match env.record_notes().first() {
        Some(note) => note.clone(),
        None => {
            assert!(false, "missing stored note");
            return;
        },
    };
    check(fresh.ts == ts, "fresh note uses the returned timestamp key");
    check(fresh.x.is_some(), "a fresh note gets a free-slot x (#4135)");
    check(fresh.y.is_some(), "a fresh note gets a free-slot y (#4135)");
    let start_x = fresh.x.unwrap_or(0.0);
    let start_y = fresh.y.unwrap_or(0.0);
    check(start_x > 0.0 && start_y > 0.0, "free slot is inside the board padding");

    env.card_pointerdown(0, 400.0, 300.0);
    check(
        env.board.style_position == "relative",
        "the board becomes the positioning context while dragging",
    );
    env.card_pointermove(0, 540.0, 360.0);
    env.card_pointerup(0);

    let saved = match env.record_notes().first() {
        Some(note) => note.clone(),
        None => {
            assert!(false, "missing dragged note");
            return;
        },
    };
    check(saved.x.is_some(), "x is persisted in the note record");
    check(saved.y.is_some(), "y is persisted in the note record");
    let saved_x = saved.x.unwrap_or(0.0);
    let saved_y = saved.y.unwrap_or(0.0);
    check(
        saved_x > start_x,
        &format!("x moves right with the drag ({start_x} -> {saved_x})"),
    );
    check(
        saved_y > start_y,
        &format!("y moves down with the drag ({start_y} -> {saved_y})"),
    );
    check(saved.text == "buy milk", "the note text survives the drag");
    check(env.undo.len() == 1, "drag records one move undo entry");
    check(env.undo[0]["kind"] == "move", "undo entry kind is move");

    env.render();
    let rerendered = match env.cards.first() {
        Some(card) => card.clone(),
        None => {
            assert!(false, "rerendered card missing");
            return;
        },
    };
    check(
        env.board.inner_html.contains("position:absolute"),
        "the restored card is absolutely positioned",
    );
    check(
        env.board
            .inner_html
            .contains(&format!("left:{}px", fmt_num(saved_x))),
        "the saved left coordinate is used",
    );
    check(
        env.board
            .inner_html
            .contains(&format!("top:{}px", fmt_num(saved_y))),
        "the saved top coordinate is used",
    );
    check(
        env.board
            .inner_html
            .contains(&format!("data-ts=\"{}\"", saved.ts)),
        "the note keeps its ts key",
    );
    check(
        rerendered.ts == saved.ts,
        "the card is the persisted note",
    );

    let before_second_x = saved_x;
    let before_second_y = saved_y;
    env.render();
    env.card_pointerdown(0, 500.0, 500.0);
    env.card_pointermove(0, 520.0, 530.0);
    env.card_pointerup(0);
    let second = match env.record_notes().first() {
        Some(note) => note.clone(),
        None => {
            assert!(false, "missing second dragged note");
            return;
        },
    };
    check(
        second.x.unwrap_or(0.0) > before_second_x,
        "a second drag moves the note right",
    );
    check(
        second.y.unwrap_or(0.0) > before_second_y,
        "a second drag moves the note down",
    );
    check(env.record_notes().len() == 1, "dragging never duplicates the note");
    check(env.cards.len() == 1, "rendering keeps one card");
    check(env.undo.len() == 2, "second drag records a second undo entry");
}

#[test]
fn notes_placement_and_snap_fixture() {
    let mut env = NotesEngine::new();
    env.add("first");
    env.add("second");
    let notes = env.record_notes();
    check(notes.len() == 2, "two notes are stored");
    let first = &notes[1];
    let second = &notes[0];
    let first_x = first.x.unwrap_or(0.0);
    let second_x = second.x.unwrap_or(0.0);
    check(first_x == 16.0 && first.y == Some(16.0), "first free slot is the board origin");
    check(second_x == 248.0, "second note takes the next free column");
    check(second.y == Some(16.0), "second note stays on the first row");

    let snapped = snap_for(156.0, 76.0, CARD_W, CARD_H, &[], Some((1200.0, 600.0)));
    check(snapped.0 == 160.0 && snapped.1 == 80.0, "drag snaps to the 20px grid");
    check(snapped.2 == Some(160.0) && snapped.3 == Some(80.0), "snap guides report grid lines");
    let outside = snap_for(110.0, 110.0, CARD_W, CARD_H, &[], Some((1200.0, 600.0)));
    check(outside.0 == 110.0 && outside.1 == 110.0, "distances over threshold do not snap");
    check(outside.2.is_none() && outside.3.is_none(), "no guide when unsnapped");

    let target = Boxt {
        x: 300.0,
        y: 100.0,
        w: 220.0,
        h: 120.0,
    };
    let aligned = snap_for(304.0, 220.0, CARD_W, 120.0, &[target], None);
    check(aligned.0 == 300.0, "card edge aligns to another card edge");
    check(aligned.1 == 220.0, "card edge aligns vertically with target bottom");
    check(overlaps(
        &Boxt { x: 0.0, y: 0.0, w: 100.0, h: 100.0 },
        &Boxt { x: 50.0, y: 50.0, w: 100.0, h: 100.0 },
    ), "overlapping boxes collide");
    check(
        !overlaps(
            &Boxt { x: 0.0, y: 0.0, w: 100.0, h: 100.0 },
            &Boxt { x: 100.0, y: 0.0, w: 100.0, h: 100.0 },
        ),
        "touching edges do not collide",
    );
}

#[test]
fn notes_drag_persist_source_contract() {
    let core = suite_file("notes/notes.js");
    let render = suite_file("notes/modules/11_render.js");
    let placement = suite_file("notes/modules/16_placement.js");
    let arrange = suite_file("notes/modules/20_arrange.js");
    for snippet in [
        "const KEY = \"gb-sticky-notes\"",
        "window.GBNotesPlacement.freeSlot(boardElement())",
        "note.x = slot.x;",
        "note.y = slot.y;",
        "function move(key, x, y)",
        "const nx = Math.max(0, Math.round(x));",
        "function render()",
    ] {
        check(core.contains(snippet), &format!("notes.js keeps: {snippet}"));
    }
    for snippet in [
        "position:absolute;left:",
        "data-key=\"' + escapeHtml(key) + '\" data-ts=\"' + String(n.ts)",
        "window.GBNotesPlacement.assign(board, all)",
        "window.GBNotesArrange.attach(board)",
    ] {
        check(render.contains(snippet), &format!("11_render.js keeps: {snippet}"));
    }
    for snippet in [
        "var CARD_W = 220;",
        "var CARD_H = 140;",
        "var PAD = 16;",
        "var GAP = 12;",
        "function findSlot(bounds, occupied, size)",
        "function freeSlot(board, skipKey)",
        "skipKey === undefined",
        "function layout(board, items)",
        "positions[key] = slot;",
    ] {
        check(
            placement.contains(snippet),
            &format!("16_placement.js keeps: {snippet}"),
        );
    }
    for snippet in [
        "var GRID = 20;",
        "var THRESHOLD = 6;",
        "function closest(start, size, targets)",
        "function snapFor(x, y, width, height, targets, board)",
        "function startDrag(board, card, event)",
        "window.GBNotes.move(key, lastX, lastY)",
        "kind: \"move\"",
        "card.style.left = lastX + \"px\";",
        "card.style.top = lastY + \"px\";",
        "if (Math.abs(lastX - originX) < 1 && Math.abs(lastY - originY) < 1) return;",
        "recordUndo",
    ] {
        check(
            arrange.contains(snippet),
            &format!("20_arrange.js keeps: {snippet}"),
        );
    }
}
