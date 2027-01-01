use super::notes_layout_model::{
    card_rect, find_card, overlaps, seed_fixture, BoardModel, BOARD_W, CARD_H, CARD_W,
};
use super::support::{require, require_text, suite};

#[test]
fn issue_4135_notes_new_note_on_top_offline() -> Result<(), String> {
    let render = suite("notes/modules/11_render.js")?;
    for needle in [
        "position:absolute;left:",
        "var zIndex = 10 + (all.length - rank);",
        "function focusCard(board, key)",
        "editor.scrollIntoView({ block: \"nearest\", inline: \"nearest\" });",
        "editor.focus({ preventScroll: true });",
        "var listView = !!(window.GBNotesView && window.GBNotesView.isList());",
        "board.style.position = positioned ? \"relative\" : \"\";",
    ] {
        require_text(&render, needle, "notes render placement source contract")?;
    }
    let placement = suite("notes/modules/16_placement.js")?;
    for needle in [
        "var CARD_W = 220;",
        "var CARD_H = 140;",
        "function findSlot(bounds, occupied, size)",
        "function freeSlot(board, skipKey)",
        "function layout(board, items)",
        "assign: assign,",
    ] {
        require_text(&placement, needle, "notes placement source contract")?;
    }
    let notes = suite("notes/notes.js")?;
    for needle in [
        "function add(text, color)",
        "window.GBNotesPlacement.freeSlot(boardElement())",
        "pending: true",
        "local.unshift(note);",
        "focusWhenRendered(ts);",
    ] {
        require_text(&notes, needle, "notes store source contract")?;
    }

    let seed = seed_fixture();
    let first_snapshot = seed.clone();
    let mut env = BoardModel::new(seed.clone());

    let beta = match find_card(&env.cards, 1_700_000_002_000) {
        Some(card) => card.clone(),
        None => return Err("both saved cards render".to_string()),
    };
    let alpha = match find_card(&env.cards, 1_700_000_001_000) {
        Some(card) => card.clone(),
        None => return Err("both saved cards render".to_string()),
    };
    require(
        beta.style_left() == "16px",
        "beta starts at its saved left coordinate",
    )?;
    require(
        alpha.style_left() == "16px",
        "alpha starts at its saved left coordinate",
    )?;
    require(
        beta.position == "absolute",
        "saved cards render absolutely positioned",
    )?;

    let gamma = match find_card(&env.cards, 1_700_000_003_000) {
        Some(card) => card.clone(),
        None => return Err("gamma renders".to_string()),
    };
    require(
        gamma.position == "absolute",
        "gamma is absolutely positioned",
    )?;
    require(
        !overlaps(card_rect(&gamma), card_rect(&beta)),
        "gamma does not sit under the saved stack",
    )?;
    require(
        gamma.x + CARD_W <= BOARD_W,
        "gamma stays inside the board width",
    )?;

    let new_ts = env.add("delta");
    require(
        env.cards.len() == 4,
        "the new note renders as a fourth card",
    )?;
    let fresh = env.cards[0].clone();
    require(
        fresh.key == new_ts.to_string(),
        "the new note is the first card",
    )?;
    let others = env.cards[1..].to_vec();
    for card in &others {
        require(
            fresh.z > card.z,
            "the new card z-index beats every existing card",
        )?;
    }
    let box_rect = card_rect(&fresh);
    require(
        box_rect.x >= 0 && box_rect.y >= 0,
        "the new card starts inside the board",
    )?;
    require(
        box_rect.x + CARD_W <= BOARD_W,
        "the new card fits the board width",
    )?;
    for card in &others {
        require(
            !overlaps(box_rect, card_rect(card)),
            "the new card clears every existing card",
        )?;
    }
    require(
        env.board_min_height >= box_rect.y + CARD_H,
        "the board is tall enough for the new card",
    )?;
    require(fresh.editor_focused, "the editor is focused")?;
    require(
        fresh.editor_scrolled,
        "the card is scrolled into view",
    )?;

    let after = env.record();
    require(after.len() == 4, "four notes are stored")?;
    require(after[0].text == "delta", "the new note is stored first")?;
    require(
        after[0].x == Some(env.cards[0].x),
        "the slot is persisted",
    )?;
    for before in &seed {
        let stored = match after.iter().find(|note| note.ts == before.ts) {
            Some(note) => note,
            None => return Err(format!("note {} still exists", before.ts)),
        };
        require(
            stored == before,
            "each seeded note is untouched in storage",
        )?;
    }
    let stored_gamma = match after.iter().find(|note| note.ts == 1_700_000_003_000) {
        Some(note) => note,
        None => return Err("gamma remains stored".to_string()),
    };
    require(
        stored_gamma.x.is_none() && stored_gamma.y.is_none(),
        "gamma is not silently moved in storage",
    )?;
    let beta_card = match find_card(&env.cards, 1_700_000_002_000) {
        Some(card) => card.clone(),
        None => return Err("beta card remains".to_string()),
    };
    require(beta_card.style_left() == "16px", "beta did not move")?;
    require(beta_card.style_top() == "16px", "beta top did not move")?;

    let second = env.add("epsilon");
    require(env.cards.len() == 5, "a fifth card renders")?;
    require(
        env.cards[0].key == second.to_string(),
        "the newest card is first",
    )?;
    require(
        env.cards[0].z > env.cards[1].z,
        "the newest card is the topmost",
    )?;
    require(
        env.cards[1].z > env.cards[2].z,
        "the previous new card stays above the saved cards",
    )?;
    let boxes: Vec<_> = env.cards.iter().map(card_rect).collect();
    for (i, box_rect) in boxes.iter().enumerate() {
        require(
            box_rect.x + CARD_W <= BOARD_W,
            "every card fits the board",
        )?;
        for (j, other) in boxes.iter().enumerate() {
            if i >= j {
                continue;
            }
            if i > 1 && j > 1 {
                continue;
            }
            require(
                !overlaps(*box_rect, *other),
                "new cards do not overlap the others",
            )?;
        }
    }
    let stored = env.record();
    for before in &seed {
        let found = match stored.iter().find(|note| note.ts == before.ts) {
            Some(note) => note,
            None => return Err("seeded note survives repeated creation".to_string()),
        };
        require(
            found == before,
            "seeded notes survive repeated creation untouched",
        )?;
    }

    env.list_view = true;
    env.render();
    require(
        env.board_position.is_empty(),
        "the board stops being a positioning context",
    )?;
    require(
        !env.html_has_absolute,
        "no card is absolutely placed in list view",
    )?;
    require(env.cards.len() == 5, "every note still renders")?;
    env.list_view = false;
    env.render();
    require(
        env.html_has_absolute,
        "board view restores placement",
    )?;

    require(
        seed == first_snapshot,
        "the fixture itself was not mutated",
    )?;
    Ok(())
}
