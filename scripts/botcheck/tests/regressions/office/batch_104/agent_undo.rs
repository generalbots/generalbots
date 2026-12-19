//! Port of webtest-office-fidelity/28_agent_undo.js.
//!
//! The original also records a NOTE pointing at FOLLOW-UP #2448 criterion 4
//! (batch identity plus typed JSON undo); the same known-bug contracts are
//! asserted here against the current source.

use super::support::{forbid_text, read, require_text, walk_rs};
use regex::Regex;

const COMMANDS_DIR: &str = "botserver/src/apps/commands";
const VERB_TABLE_DIR: &str = "botserver/src/apps/commands/verb_endpoints/table";
const EDITOR_MOD: &str = "botserver/crates/boteditor/src/handlers/mod.rs";
const EDITOR_EDITS: &str = "botserver/crates/boteditor/src/handlers/edits.rs";
const EDITOR_ROUTES: &str = "botserver/crates/boteditor/src/routes.rs";
const EDITOR_INVENTORY: &str =
    "botserver/src/core/bot/endpoint_inventory_directory/editor.rs";
const DOCS_HISTORY: &str = "botserver/crates/botdocs/src/handlers_api/history.rs";
const SHEET_UNDO: &str = "botserver/crates/botsheet/src/collaboration/undo.rs";
const SLIDES_UNDO: &str = "botui/ui/suite/slides/modules/09_undo.js";
const CORE_BOT_DIR: &str = "botserver/src/core/bot";

fn catalog_names(rel_dir: &str, kind: &str) -> Vec<String> {
    let pattern = if kind == "cmd" {
        r#"\bcmd\(\s*"[^"]+",\s*"([^"]+)""#
    } else {
        r#"\bbind\(\s*"([^"]+)""#
    };
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad catalog regex {pattern}: {error}");
            return Vec::new();
        }
    };
    let mut names = Vec::new();
    for rel_path in walk_rs(rel_dir) {
        let src = read(&rel_path);
        for caps in rx.captures_iter(&src) {
            if let Some(found) = caps.get(1) {
                names.push(found.as_str().to_string());
            }
        }
    }
    names
}

fn has_undo(name: &str) -> bool {
    name.to_ascii_lowercase().contains("undo")
}

fn contains_file(rel_path: &str, needle: &str, label: &str) {
    require_text(&read(rel_path), needle, label);
}

#[test]
fn chat_native_undo_verb_is_declared_zero_param_and_dispatched_in_process() {
    let commands = catalog_names(COMMANDS_DIR, "cmd");
    let bindings = catalog_names(VERB_TABLE_DIR, "bind");
    assert!(
        !commands.is_empty() && !bindings.is_empty(),
        "catalog scan is not vacuous"
    );
    assert!(
        commands.iter().any(|name| has_undo(name.as_str())),
        "no undo command is declared any more"
    );
    assert!(
        commands.iter().any(|name| name.as_str() == "docs.undo"),
        "docs.undo is not in the command catalog"
    );
    contains_file(
        "botserver/src/apps/commands/app_commands_extra/table/undo_ops.rs",
        "&[]",
        "undo verb takes no params",
    );
    contains_file(
        "botserver/src/core/bot/undo/lookup.rs",
        "consume_latest",
        "latest batch is consumed",
    );
    contains_file(
        "botserver/src/main_module/routes/collab_routes/undo.rs",
        "verified_scope",
        "scope is server-derived",
    );
    contains_file(
        "botserver/src/core/bot/api_catalog/execute_command.rs",
        "\"docs.undo\" =>",
        "verb has a dispatch arm",
    );
    assert_eq!(
        bindings.iter().filter(|name| has_undo(name.as_str())).count(),
        0,
        "undo must not be a REST-bound verb"
    );
}

#[test]
fn known_bug_only_registered_undo_endpoint_is_nontyped_per_request_editor_handler() {
    contains_file(
        EDITOR_INVENTORY,
        "path: \"/api/editor/undo\"",
        "editor undo is registered in the inventory",
    );
    contains_file(
        EDITOR_ROUTES,
        ".route(\"/api/editor/undo\", post(handlers::handle_undo))",
        "editor undo is mounted on the real router",
    );

    let bound_sources: String = walk_rs(VERB_TABLE_DIR)
        .iter()
        .map(|rel_path| read(rel_path))
        .collect::<Vec<String>>()
        .join("\n");
    forbid_text(
        &bound_sources,
        "/api/editor/undo",
        "no curated verb binds to /api/editor/undo",
    );

    let handler = read(EDITOR_EDITS);
    require_text(
        &handler,
        "Query(query): Query<EditorQuery>",
        "handler reads a path query",
    );
    require_text(
        &handler,
        "Form(payload): Form<FormContent>",
        "handler reads a form content blob, not a typed undo request",
    );
    require_text(
        &handler,
        "Html(html_escape(&restored))",
        "handler answers with an HTML free-text blob, not typed JSON",
    );
    forbid_text(&handler, "batch_id", "handler has no batch id to resolve or replay");

    contains_file(
        EDITOR_MOD,
        "pub fn editor_registry() -> EditorRegistry {",
        "registry factory present",
    );
    contains_file(
        EDITOR_MOD,
        "Arc::new(Mutex::new(HashMap::new()))",
        "registry factory recreates the undo stack on every call",
    );
}

#[test]
fn known_bug_docs_sheets_and_slides_undo_carry_no_batch_identity() {
    contains_file(DOCS_HISTORY, "pub id: String,", "Docs history keyed by document id");
    contains_file(
        DOCS_HISTORY,
        "\"undo\" => entry.undo(),",
        "Docs undo walks a per-document stack",
    );
    forbid_text(&read(DOCS_HISTORY), "batch_id", "Docs history has no batch id");

    // Legacy JS pinned the pre-#3210 signature:
    //   pub fn undo(&mut self, actor: &str, state: &mut CellState) -> bool
    // Current source keeps per-caller/per-cell undo without a batch id.
    contains_file(
        SHEET_UNDO,
        "pub fn undo(&mut self, caller: &str, state: &CellState) -> UndoOutcome {",
        "Sheets undo is per caller and per cell",
    );
    forbid_text(
        &read(SHEET_UNDO),
        "batch_id",
        "Sheets undo manager has no batch id",
    );

    contains_file(SLIDES_UNDO, "window.SlidesUndo = {", "Slides undo is browser-local");
    forbid_text(
        &read(SLIDES_UNDO),
        "batch_id",
        "Slides undo has no batch id",
    );

    let inventory_sources: String = walk_rs(CORE_BOT_DIR)
        .iter()
        .map(|rel_path| read(rel_path))
        .collect::<Vec<String>>()
        .join("\n");
    forbid_text(
        &inventory_sources,
        "/api/docs/history",
        "per-document Docs history is not exposed through chat endpoint inventory",
    );
}
