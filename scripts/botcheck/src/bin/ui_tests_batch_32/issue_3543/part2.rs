use super::*;

pub fn issue_3543_snap_nearest_grid_and_edges() -> Result<(), String> {
    let grid = snap_for(123.0, 47.0, CARD_W, CARD_H, &[], (1200.0, 600.0));
    ensure(grid.x == 120.0, "the left edge snaps to the 20 px grid")?;
    ensure(grid.y == 47.0, "47 is farther than 6 px from a grid line")?;
    let target = snap_for(
        247.0,
        164.0,
        CARD_W,
        CARD_H,
        &[(250.0, 160.0, 220.0, 120.0)],
        (1200.0, 600.0),
    );
    ensure(target.x == 250.0, "the left edge aligns with the other note")?;
    ensure(target.y == 160.0, "the top edge aligns with the other note")?;
    ensure(
        target.guide_x == Some(250.0),
        "the vertical snap guide is reported",
    )?;
    ensure(
        target.guide_y == Some(160.0),
        "the horizontal snap guide is reported",
    )?;
    Ok(())
}

pub fn issue_3543_delete_recoverable() -> Result<(), String> {
    let mut env = NotesEnv::new();
    let key = env.notes_add("call the accountant");
    ensure(env.rows().len() == 1, "the note is added")?;
    ensure(env.notes_remove(&key, true), "remove reports success")?;
    ensure(env.rows().is_empty(), "the note is deleted")?;
    ensure(env.recover_size() == 1, "the deletion is on the undo stack")?;
    ensure(env.recover_undo(), "undo succeeds")?;
    ensure(env.rows().len() == 1, "the note is restored")?;
    ensure(
        env.rows()[0].text == "call the accountant",
        "the restored note keeps its text",
    )?;
    ensure(!env.recover_undo(), "a second undo finds nothing")?;
    ensure(
        env.rows().len() == 1,
        "a second undo does not delete it again",
    )?;
    Ok(())
}

pub fn issue_3543_edit_recoverable() -> Result<(), String> {
    let mut env = NotesEnv::new();
    let key = env.notes_add("buy milk");
    ensure(
        env.notes_text_changed(&key, "buy milk and bread"),
        "text change is accepted",
    )?;
    ensure(env.notes_flush_text(&key), "flush records the edit")?;
    ensure(
        env.find(&key).map(|note| note.text.as_str()) == Some("buy milk and bread"),
        "the edit is stored",
    )?;
    ensure(env.recover_size() == 1, "the edit is on the undo stack")?;
    ensure(env.recover_undo(), "undo succeeds")?;
    ensure(
        env.find(&key).map(|note| note.text.as_str()) == Some("buy milk"),
        "the previous text is restored",
    )?;
    Ok(())
}

pub fn issue_3543_arrange_grid_and_undo() -> Result<(), String> {
    let mut env = NotesEnv::new();
    let first = env.notes_add("one");
    let second = env.notes_add("two");
    ensure(env.notes_move(&first, 50.0, 60.0), "first note moved")?;
    ensure(env.notes_move(&second, 400.0, 80.0), "second note moved")?;
    ensure(env.arrange(), "arrange succeeds")?;
    ensure(
        env.find(&second).map(|note| (note.x, note.y)) == Some((16.0, 16.0)),
        "the newest note starts the grid",
    )?;
    ensure(
        env.find(&first).map(|note| (note.x, note.y)) == Some((248.0, 16.0)),
        "the next note follows the 12 px gap",
    )?;
    ensure(env.recover_undo(), "undo succeeds")?;
    ensure(
        env.find(&first).map(|note| (note.x, note.y)) == Some((50.0, 60.0)),
        "the first note returns to its old column",
    )?;
    ensure(
        env.find(&second).map(|note| (note.x, note.y)) == Some((400.0, 80.0)),
        "the second note returns to its old column",
    )?;
    Ok(())
}

pub fn issue_3543_list_view_and_hide_board() -> Result<(), String> {
    let mut env = NotesEnv::new();
    let key = env.notes_add("visible");
    ensure(env.notes_move(&key, 120.0, 140.0), "note moved")?;
    ensure(
        env.board_html.contains("position:absolute"),
        "the board renders a free note",
    )?;
    env.view_set_list(true);
    ensure(env.view_is_list(), "the root carries the list mode")?;
    ensure(
        !env.board_html.contains("position:absolute"),
        "list view drops positions",
    )?;
    ensure(env.board_html.contains("visible"), "the note is still rendered")?;
    env.view_set_hidden(true);
    ensure(env.board_hidden, "the board is hidden")?;
    ensure(
        !env.hidden_note_text.is_empty(),
        "the hidden message is shown",
    )?;
    ensure(!env.hidden_note_hidden, "the hidden note becomes visible")?;
    env.view_set_hidden(false);
    ensure(!env.board_hidden, "the board is visible again")?;
    ensure(
        env.hidden_note_hidden,
        "the hidden message is cleared again",
    )?;
    Ok(())
}

pub fn issue_3543_modules_order_and_surfaces() -> Result<(), String> {
    let html = read_suite("notes/notes.html")?;
    let order = [
        "/suite/notes/notes.js",
        "modules/11_render.js",
        "modules/16_placement.js",
        "modules/10_view.js",
        "modules/12_actions.js",
        "modules/15_status.js",
        "modules/20_arrange.js",
        "modules/30_recover.js",
        "modules/13_delta.js",
    ];
    let mut previous: Option<usize> = None;
    for file in order {
        let at = html
            .find(file)
            .ok_or_else(|| format!("{file} is loaded by notes.html"))?;
        if let Some(before) = previous {
            ensure(at > before, format!("{file} loads after the previous module"))?;
        }
        previous = Some(at);
    }
    for id in [
        "notesArrange",
        "notesListView",
        "notesHideBoard",
        "notesUndo",
        "notesUndoStatus",
    ] {
        ensure(
            html.contains(&format!("id=\"{id}\"")),
            format!("{id} exists"),
        )?;
    }
    let css = read_suite("notes/notes.css")?;
    for selector in [
        ".notes-snap-guide",
        ".notes-undo",
        ".notes-hidden-note",
        ".notes-board[hidden]",
    ] {
        ensure(css.contains(selector), format!("CSS owns {selector}"))?;
    }
    Ok(())
}

pub fn issue_3543_locale_strings() -> Result<(), String> {
    let keys = [
        "notes-arrange",
        "notes-list-view",
        "notes-hide-board",
        "notes-board-view",
        "notes-undo-ready",
        "notes-undo-done",
        "notes-undo-empty",
    ];
    for locale in LOCALES {
        let catalog = format!("\n{}", locale_text(locale, "apps.ftl")?);
        for key in keys {
            ensure(
                catalog.contains(&format!("\n{key} =")),
                format!("{locale} is missing {key}"),
            )?;
        }
    }
    Ok(())
}

pub fn issue_3543_user_guide() -> Result<(), String> {
    let page = read_repo("botbook/src/07-user-interface/apps/notes.md")?;
    for (pattern, message) in [
        (r"Arrange", "the guide names Arrange"),
        (r"(?i)snaps to a 20 px grid", "the guide names the snap grid"),
        (r"Undo", "the guide names Undo"),
        (r"Ctrl/Cmd\+Z", "the guide names the keyboard shortcut"),
    ] {
        ensure(re_match(pattern, &page)?, message)?;
    }
    Ok(())
}
