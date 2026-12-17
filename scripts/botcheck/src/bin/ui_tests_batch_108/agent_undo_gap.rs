use super::support::{
    exists, forbid_word, read, require_text, source_files, span,
};
use regex::Regex;

const COMMANDS_DIR: &str = "botserver/src/apps/commands";
const VERB_TABLE_DIR: &str = "botserver/src/apps/commands/verb_endpoints/table";
const DERIVED: &str = "botserver/src/core/bot/commands_derived.rs";
const EDITOR_INVENTORY: &str = "botserver/src/core/bot/endpoint_inventory_directory/editor.rs";
const EDITOR_ROUTES: &str = "botserver/crates/boteditor/src/routes.rs";
const EDITOR_MOD: &str = "botserver/crates/boteditor/src/handlers/mod.rs";
const EDITOR_EDITS: &str = "botserver/crates/boteditor/src/handlers/edits.rs";
const DOCS_HISTORY: &str = "botserver/crates/botdocs/src/handlers_api/history.rs";
const SHEET_UNDO: &str = "botserver/crates/botsheet/src/collaboration/undo.rs";
const SLIDES_UNDO: &str = "botui/ui/suite/slides/modules/09_undo.js";
const DESIGNER: &str = "botbook/src/07-user-interface/apps/designer.md";
const MIGRATIONS: &str = "botserver/migrations";

fn contains(rel_path: &str, needle: &str, msg: &str) {
    require_text(&read(rel_path), needle, msg);
}

fn between(rel_path: &str, start_marker: &str, end_marker: &str) -> String {
    let src = read(rel_path);
    span(
        &src,
        start_marker,
        end_marker,
        &format!("{rel_path} span {start_marker:?}..{end_marker:?}"),
    )
    .to_string()
}

fn catalog_names(rel_dir: &str, kind: &str) -> Vec<String> {
    let pattern = if kind == "cmd" {
        r##"\bcmd\(\s*"[^"]+",\s*"([^"]+)""##
    } else {
        r##"\bbind\(\s*"([^"]+)""##
    };
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return Vec::new();
        }
    };
    let mut names = Vec::new();
    for rel_path in source_files(rel_dir, ".rs") {
        let src = read(&rel_path);
        for caps in rx.captures_iter(&src) {
            if let Some(found) = caps.get(1) {
                names.push(found.as_str().to_string());
            }
        }
    }
    names
}

fn absent_words(src: &str, words: &[&str], what: &str) {
    for word in words {
        forbid_word(src, word, what);
    }
}

#[test]
fn only_derived_editor_undo_create_verb_exists_no_agent_batch_undo_verb() {
    contains(
        DERIVED,
        "fn verb_for_method(method: &str) -> &'static str {",
        "HTTP-method -> verb derivation ships",
    );
    contains(DERIVED, "\"POST\" => \"create\",", "POST maps to the create verb");
    contains(
        DERIVED,
        "fn command_name_for(app: &str, method: &str, path: &str) -> String {",
        "verb-name builder ships",
    );
    contains(
        DERIVED,
        "format!(\"{app}.{noun}.{}\", verb_for_method(method))",
        "derived name format is <app>.<noun>.<verb>",
    );
    contains(
        DERIVED,
        "pub fn derived_commands() -> Vec<DerivedCommand> {",
        "derived surface ships",
    );
    let derive = between(DERIVED, "fn verb_for_method(", "#[cfg(test)]");
    assert!(
        derive.contains("all_routes()"),
        "derived verbs come from the endpoint inventory :: <{}>",
        derive.chars().take(300).collect::<String>()
    );

    contains(
        EDITOR_INVENTORY,
        "// #2448 — one command undoes the last agent batch",
        "the editor undo inventory comment ships",
    );
    contains(
        EDITOR_INVENTORY,
        "path: \"/api/editor/undo\"",
        "editor undo is in the inventory",
    );
    contains(
        EDITOR_ROUTES,
        ".route(\"/api/editor/undo\", post(handlers::handle_undo))",
        "editor undo is POST-mounted",
    );
    contains(
        EDITOR_EDITS,
        "pub async fn handle_undo(",
        "editor undo handler ships",
    );
    let handler = between(EDITOR_EDITS, "pub async fn handle_undo(", "pub async fn handle_redo(");
    assert!(
        handler.contains("let registry = editor_registry();")
            && handler.contains("Html(html_escape(&restored))"),
        "editor undo is a per-request HTML no-op :: <{}>",
        handler.chars().take(300).collect::<String>()
    );
    contains(
        DESIGNER,
        "so it is not a persistent cross-request or agent-batch undo.",
        "designer.md records the gap",
    );

    let commands = catalog_names(COMMANDS_DIR, "cmd");
    let bindings = catalog_names(VERB_TABLE_DIR, "bind");
    assert!(
        !commands.is_empty() && !bindings.is_empty(),
        "catalog scan is not vacuous"
    );
    let mut names = commands;
    names.extend(bindings);
    let undo_rx = match Regex::new("(?i)undo") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex: {error}");
            return;
        }
    };
    let batch_rx = match Regex::new("(?i)(?:batch|agent|last)") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex: {error}");
            return;
        }
    };
    let batch_undo: Vec<&String> = names
        .iter()
        .filter(|name| undo_rx.is_match(name) && batch_rx.is_match(name))
        .collect();
    assert_eq!(
        batch_undo.len(),
        0,
        "no declared or bound verb may undo an agent batch :: <{}>",
        batch_undo
            .iter()
            .map(|value| value.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    for candidate in [
        "office.undo_last_batch",
        "editor.undo.batch",
        "agent.undo.batch",
        "agent.batch.undo",
        "office.agent.undo_last_batch",
    ] {
        assert!(
            !names.iter().any(|name| name == candidate),
            "batch-undo verb <{candidate}> is not shipped yet"
        );
    }

    absent_words(
        &derive,
        &["batch_id", "undo_batch", "batch_undo", "UndoBatch", "BatchUndo"],
        "agent-batch undo derivation in commands_derived.rs",
    );
}

#[test]
fn no_durable_agent_batch_undo_data_model_in_candidate_stores() {
    contains(EDITOR_MOD, "pub struct EditorSession {", "editor session ships");
    contains(
        EDITOR_MOD,
        "pub undo_stack: Vec<String>,",
        "editor undo stack is a plain string vector, not typed records",
    );
    contains(
        EDITOR_MOD,
        "pub type EditorRegistry = Arc<Mutex<HashMap<String, EditorSession>>>;",
        "editor registry type ships",
    );
    contains(
        EDITOR_MOD,
        "pub fn editor_registry() -> EditorRegistry {",
        "registry factory ships",
    );
    let factory = between(
        EDITOR_MOD,
        "pub fn editor_registry() -> EditorRegistry {",
        "pub(super) fn html_escape",
    );
    assert!(
        factory.contains("Arc::new(Mutex::new(HashMap::new()))"),
        "registry factory recreates the stack on every call :: <{factory}>"
    );

    contains(
        EDITOR_EDITS,
        "let registry = editor_registry();",
        "undo uses the fresh per-request registry",
    );
    let undo = between(EDITOR_EDITS, "pub async fn handle_undo(", "pub async fn handle_redo(");
    assert!(
        undo.contains("Html(html_escape(&restored))"),
        "undo returns an HTML blob, not typed JSON :: <{}>",
        undo.chars().take(300).collect::<String>()
    );

    contains(
        DOCS_HISTORY,
        "pub struct HistoryRequest {",
        "Docs history request ships",
    );
    contains(
        DOCS_HISTORY,
        "pub id: String,",
        "Docs history is keyed by document id",
    );
    contains(
        DOCS_HISTORY,
        "\"undo\" => entry.undo(),",
        "Docs undo walks a per-document stack",
    );

    contains(
        SHEET_UNDO,
        "pub fn undo(&mut self, caller: &str, state: &CellState) -> UndoOutcome {",
        "Sheets undo is per actor and per cell",
    );
    contains(
        SHEET_UNDO,
        "fn owned_by(state: &CellState, cell: &CellKey, actor: &str) -> bool {",
        "the overwrite guard a real batch undo must reuse ships",
    );
    contains(
        SHEET_UNDO,
        ".is_some_and(|winner| winner.actor == actor)",
        "undo never clobbers another author",
    );
    contains(
        SLIDES_UNDO,
        "window.SlidesUndo = {",
        "Slides undo is browser-local",
    );
    contains(
        DESIGNER,
        "One command undoes the last agent batch",
        "designer.md tracks criterion 4",
    );

    let stores = [
        EDITOR_MOD,
        EDITOR_EDITS,
        DOCS_HISTORY,
        SHEET_UNDO,
        SLIDES_UNDO,
    ];
    for rel_path in stores {
        let src = read(rel_path);
        assert!(
            !src.is_empty(),
            "candidate store must be non-empty: {rel_path}"
        );
        absent_words(
            &src,
            &["batch_id", "before_content", "after_content", "agent_edit_batches"],
            &format!("batch identity / before-after content in {rel_path}"),
        );
    }

    assert!(
        exists("botserver/migrations/6.3.0-01-kb-fail-state/up.sql"),
        "migration corpus root is present"
    );
    let sql_files = source_files(MIGRATIONS, ".sql");
    assert!(!sql_files.is_empty(), "migration scan is not vacuous");
    let mut sql_parts = Vec::new();
    for rel_path in &sql_files {
        sql_parts.push(read(rel_path));
    }
    let all_sql = sql_parts.join("\n");
    absent_words(
        &all_sql,
        &["agent_edit_batches", "batch_id", "before_content", "after_content"],
        "durable agent-batch undo table/columns in migrations",
    );

    absent_words(
        &read(EDITOR_EDITS),
        &[
            "UndoBatch",
            "BatchUndo",
            "UndoBatchRequest",
            "undo_batch",
            "batch_undo",
        ],
        "typed agent-batch undo request in the editor handler",
    );
}
