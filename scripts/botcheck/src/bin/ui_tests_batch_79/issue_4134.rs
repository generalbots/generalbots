use super::notes_add_model::{NotesModel, PT_ADDED_COUNT, PT_ADDING};
use super::support::{read, require, require_text, suite, LOCALES};
use serde_json::json;

#[test]
fn issue_4134_notes_add_after_share_offline() -> Result<(), String> {
    let notes_source = suite("notes/notes.js")?;
    for needle in [
        "if (typeof window.GBNotes.attach === \"function\") window.GBNotes.attach();",
        "if (typeof window.GBNotes.sync === \"function\") window.GBNotes.sync();",
        "if (!addBtn || addBtn.__gbNotesAddBound) return;",
        "addBtn.__gbNotesAddBound = true;",
        "addBtn.addEventListener(\"click\", add);",
        "window.GBNotesPending.merge(serverNotes)",
        "window.GBNotesPending.flush(api",
    ] {
        require_text(&notes_source, needle, "notes reinjection source contract")?;
    }
    let pending = suite("notes/modules/17_pending.js")?;
    for needle in [
        "function merge(notes)",
        "function flush(post, onCreated, onError)",
        "pending: pending,\n    merge: merge,\n    forget: forget,\n    flush: flush,",
    ] {
        require_text(&pending, needle, "notes pending queue source contract")?;
    }
    let status = suite("notes/modules/15_status.js")?;
    for needle in [
        "notes-adding",
        "notes-added-count",
        "notes-add-failed",
        "function deferCount()",
        "function settleCount()",
    ] {
        require_text(&status, needle, "notes status source contract")?;
    }
    let share = suite("js/collab-share.js")?;
    require_text(
        &share,
        "window.GBCollabShare = { open: open, close: close, links: links };",
        "share module stays loadable across notes injection",
    )?;

    let mut model = NotesModel::new();
    model.open_and_close_share();
    model.inject_notes(false);
    model.inject_notes(false);
    require(
        model.notes_count_text == "2 notes",
        "the board starts with the two shared notes",
    )?;
    require(model.add_handlers == 1, "the reopened window binds Add")?;
    require(model.add_handlers == 1, "Add is bound exactly once")?;
    model.click_add();
    model.click_add();
    require(
        model.add_status_text == PT_ADDING,
        "Add announces progress immediately, before the response",
    )?;
    model.tick();
    require(model.posts == 1, "one Add issues exactly one create")?;
    require(
        model.cards.len() == 3,
        "the new note appears on the board",
    )?;
    require(
        model.cards[0].key == "new-1",
        "the new note is the first card",
    )?;
    require(
        model.cards[0].editor_focused,
        "the new card's editor is focused",
    )?;
    require(
        model.cards[0].editor_scrolled,
        "the new card is scrolled into view",
    )?;
    require(
        model.notes_count_text == "3 notes",
        "the board count changes",
    )?;
    require(
        model.add_status_text == PT_ADDED_COUNT.replace("{count}", "3"),
        "the live region announces the result and the new count",
    )?;
    require(
        model.stored_json() == json!([]),
        "a server note is not also left as a pending local copy",
    )?;
    require(
        model.create_request_count() == 1,
        "no duplicate create request",
    )?;

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/apps.ftl"))?;
        for key in ["notes-adding", "notes-added-count", "notes-add-failed"] {
            let exact = format!("\n{key} = ");
            let leading = format!("{key} = ");
            require(
                catalog.contains(&exact) || catalog.starts_with(&leading),
                &format!("{locale} carries {key}"),
            )?;
        }
    }

    let mut hold = NotesModel::new();
    hold.inject_notes(true);
    require(
        hold.notes_count_text == "0 notes",
        "the board waits for the first sync",
    )?;
    hold.click_add();
    require(
        hold.notes_count_text == "1 note",
        "the note is immediate before the sync",
    )?;
    require(hold.cards.len() == 1, "the local note renders")?;
    hold.release_notes();
    require(hold.posts == 1, "the pending note is posted once")?;
    require(
        hold.cards.len() == 3,
        "the note survives the older server list",
    )?;
    require(
        hold.notes_count_text == "3 notes",
        "the merged board count is right",
    )?;
    require(
        hold.stored_json() == json!([]),
        "the synced note is cleared from the pending queue",
    )?;
    Ok(())
}
