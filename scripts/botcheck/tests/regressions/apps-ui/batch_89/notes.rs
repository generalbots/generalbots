use super::support::{count_matches, file_exists, require_match, require_text, suite};

fn notes_escape(source_value: &str) -> String {
    source_value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[test]
fn notes_files_exist() {
    assert!(file_exists("botui/ui/suite/notes/notes.js"), "notes.js missing");
    assert!(file_exists("botui/ui/suite/notes/notes.html"), "notes.html missing");
}

#[test]
fn notes_mounts_after_load_ready_state_complete() {
    let src = suite("notes/notes.js");
    let html = suite("notes/notes.html");
    require_match(&src, r"readyState", "notes.js missing readyState guard");
    require_text(&src, "if (document.readyState === \"loading\")", "loading guard");
    require_text(
        &src,
        "document.addEventListener(\"DOMContentLoaded\", boot, { once: true });",
        "deferred boot",
    );
    for id in ["gb-notes", "notesAdd", "notesCount", "notesBoard"] {
        require_text(&html, &format!("id=\"{id}\""), "notes html id");
    }
    require_text(&html, "id=\"notesBoard\"", "notes board marker present");
    require_text(&src, "function boardElement()", "board lookup");
    require_text(&src, "document.getElementById(\"notesBoard\")", "notesBoard lookup");
}

#[test]
fn notes_one_listener_per_control_new_note_button() {
    let src = suite("notes/notes.js");
    require_text(&src, "if (!addBtn || addBtn.__gbNotesAddBound) return;", "add binding guard");
    require_text(&src, "addBtn.__gbNotesAddBound = true;", "add binding marker");
    assert_eq!(
        count_matches(&src, "addBtn.addEventListener(\"click\", add)"),
        1,
        "expected <=1 click listener on notesAdd"
    );
    assert_eq!(
        count_matches(&src, "__gbNotesAddBound"),
        2,
        "re-injected panels must not double-bind Add"
    );
}

#[test]
fn notes_hostile_input_as_text() {
    let src = suite("notes/notes.js");
    assert!(
        src.contains("textContent") || src.contains("escape") || src.contains("innerText"),
        "notes should render user content as text"
    );
    require_text(&src, "function escapeHtml(s)", "escape helper present");
    require_text(
        &src,
        "return String(s).replace(/&/g, \"&amp;\").replace(/</g, \"&lt;\").replace(/>/g, \"&gt;\").replace(/\"/g, \"&quot;\");",
        "escape replacements",
    );
    assert_eq!(
        notes_escape("<img src=x onerror=\"alert(1)\"> &"),
        "&lt;img src=x onerror=&quot;alert(1)&quot;&gt; &amp;"
    );
}
