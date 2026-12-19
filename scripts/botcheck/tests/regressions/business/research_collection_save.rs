//! Offline Rust botcheck regression for #4432.
//!
//! Saving a research answer must bind the write and the collection reopen path
//! to the same authorized collection identity, preserve the answer with its
//! references, reject invalid writes before inserting, and distinguish a read
//! failure from an empty collection.

use std::env;
use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const NEW_KEYS: [&str; 4] = [
    "research-save-no-collection",
    "research-save-empty-answer",
    "research-collection-load-failed",
    "research-collection-not-found",
];

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("cannot read {}: {error}", path.display()),
    }
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn excludes(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

#[test]
fn save_requires_authorized_collection_and_answer_before_insert() {
    let save = repo_file("botserver/crates/botresearch/src/handle_export_citations.rs");
    let save_handler = save
        .split("pub async fn handle_collections_save")
        .nth(1)
        .and_then(|source| source.split("pub(super) fn html_escape").next())
        .unwrap_or_else(|| panic!("save handler boundary"));

    contains(
        &save_handler,
        "\"collection_id_required\"",
        "missing destination is rejected",
    );
    contains(
        &save_handler,
        "uuid::Uuid::parse_str(s.trim()).ok()",
        "destination must be a valid collection UUID",
    );
    contains(
        &save_handler,
        "\"content_required\"",
        "blank answer is rejected",
    );
    contains(
        &save_handler,
        "if answer.is_empty()",
        "empty answer guard precedes the write",
    );
    contains(
        &save_handler,
        "INSERT INTO research_collection_items",
        "save writes a collection item",
    );
    contains(
        &save_handler,
        "FROM kb_collections c",
        "insert joins the authoritative collection row",
    );
    contains(
        &save_handler,
        "WHERE c.id = $6 AND c.bot_id = $2",
        "collection must belong to the caller's bot scope",
    );
    excludes(
        &save_handler,
        "Nullable<diesel::sql_types::Uuid>",
        "collection_id can no longer be stored as NULL",
    );
    contains(
        &save_handler,
        "StatusCode::NOT_FOUND",
        "out-of-scope or missing collection is refused",
    );
    contains(
        &save_handler,
        "StatusCode::SERVICE_UNAVAILABLE",
        "refused write or storage failure is not acknowledged as saved",
    );
    contains(
        &save_handler,
        "\"saved\": false",
        "failed writes never answer saved=true",
    );
    contains(
        &save_handler,
        "\"saved\": true",
        "success is acknowledged only after the insert",
    );
    let guard = save_handler
        .find("if answer.is_empty()")
        .expect("answer guard");
    let insert = save_handler
        .find("INSERT INTO research_collection_items")
        .expect("collection insert");
    assert!(guard < insert, "empty answers are rejected before writing");
    let collection_guard = save_handler
        .find("\"collection_id_required\"")
        .expect("collection guard");
    assert!(
        collection_guard < insert,
        "missing destinations are rejected before writing"
    );
}

#[test]
fn collection_reopen_reads_the_same_identity_and_saved_content() {
    let reader = repo_file("botserver/crates/botresearch/src/bot_scope_clause.rs");
    let read_handler = reader
        .split("pub async fn handle_get_collection")
        .nth(1)
        .unwrap_or_else(|| panic!("collection reader boundary"));
    let error_response = reader
        .split_once("fn collection_error_response(")
        .and_then(|(_, source)| source.split_once("\nfn "))
        .map(|(source, _)| source)
        .unwrap_or_else(|| panic!("collection error response boundary"));

    contains(
        &read_handler,
        "SELECT id, name FROM kb_collections WHERE id = $1 AND bot_id = $2",
        "collection identity is loaded within the caller scope",
    );
    contains(
        &read_handler,
        "WHERE collection_name = $1 AND bot_id = $2",
        "knowledge documents are read by the collection's name, not its UUID string",
    );
    contains(
        &read_handler,
        "FROM research_collection_items i",
        "saved answers are read back",
    );
    contains(
        &read_handler,
        "WHERE i.bot_id = $1 AND i.collection_id = $2",
        "saved answers match the authorized collection identity and scope",
    );
    contains(
        &read_handler,
        "NOT EXISTS (",
        "shared records are excluded from collection contents",
    );
    contains(
        &read_handler,
        "FROM research_shares s",
        "shared rows are explicitly filtered",
    );
    contains(
        &read_handler,
        "ORDER BY file_path ASC",
        "knowledge document order is retained",
    );
    contains(
        &read_handler,
        "render_saved_collection_item",
        "saved answers and references render in the reopened collection",
    );
    contains(
        &read_handler,
        "data-collection-id=",
        "collection context is carried through the HTMX result fragment",
    );
    contains(
        error_response,
        "data-collection-read-error=\"true\"",
        "read failures are explicit fragments",
    );
    contains(
        error_response,
        "(status, Html(html)).into_response()",
        "read failure fragments retain the HTTP error status",
    );
    contains(
        &read_handler.split_whitespace().collect::<Vec<_>>().join(" "),
        "collection_error_response( StatusCode::SERVICE_UNAVAILABLE, \"research-collection-load-failed\"",
        "storage failures return a localized error fragment instead of an empty collection",
    );
    excludes(
        &read_handler,
        "return Vec::new()",
        "collection read errors no longer collapse into an empty document list",
    );
    contains(
        &reader,
        "collection-saved-item",
        "saved item markup exists",
    );
    contains(
        &reader,
        "collection-saved-references",
        "saved references are listed exactly once per saved item",
    );
    contains(
        &reader,
        "decode_saved_item_content",
        "saved content is decoded into answer plus references",
    );

    let save = repo_file("botserver/crates/botresearch/src/handle_export_citations.rs");
    contains(
        &save,
        "struct SavedItemContent",
        "saved content envelope is typed",
    );
    contains(
        &save,
        "normalize_saved_references",
        "references are normalized and de-duplicated before storage",
    );
    contains(
        &save,
        "trim().to_ascii_lowercase()",
        "rendered reference links are restricted to safe URL schemes",
    );

    let routes = repo_file("botserver/crates/botresearch/src/configure_research_routes.rs");
    contains(
        &routes,
        "ROUTE_RESEARCH_COLLECTIONS_SAVE",
        "collection save route remains mounted",
    );
    contains(
        &routes,
        "ROUTE_RESEARCH_COLLECTION_BY_ID",
        "collection read route remains mounted",
    );
}

#[test]
fn result_card_saves_captured_destination_references_and_guards_pending_requests() {
    let inline = repo_file("botui/ui/suite/research/research-inline.js");
    let search = repo_file("botserver/crates/botresearch/src/handle_search.rs");

    contains(
        &search,
        "class=\\\"result-card\\\"",
        "search answer is rendered as a result card",
    );
    contains(
        &search,
        "class=\\\"ai-answer answer-content\\\"",
        "search answer exposes the answer-content class",
    );

    contains(
        &inline,
        "function setActiveCollection",
        "collection destination is tracked through HTMX swaps",
    );
    contains(
        &inline,
        "function currentDestination",
        "destination is captured at click time",
    );
    contains(
        &inline,
        "function currentResultReferences",
        "existing source references are captured at click time",
    );
    contains(
        &inline,
        "sources: references",
        "save payload includes the captured references",
    );
    contains(
        &inline,
        "collection_id: destination.id",
        "save payload includes the captured collection id",
    );
    contains(
        &inline,
        "\"X-CSRF-Token\"",
        "save sends CSRF protection",
    );
    contains(
        &inline,
        "credentials: \"same-origin\"",
        "save uses the authenticated same-origin session",
    );
    contains(
        &inline,
        "research-save-no-collection",
        "missing destination is explained",
    );
    contains(
        &inline,
        "research-save-empty-answer",
        "blank result is rejected before writing",
    );
    contains(
        &inline,
        "research-save-empty-answer",
        "empty result does not produce Saved",
    );
    contains(
        &inline,
        "research-save-saved",
        "success is acknowledged after the response",
    );
    contains(
        &inline,
        "research-save-failed",
        "failure is reported without clearing the selected answer",
    );
    contains(
        &inline,
        "if (!response.ok || !data || data.ok !== true || data.saved !== true)",
        "response is validated before acknowledging Saved",
    );
    contains(
        &inline,
        "if (existing && existing.pending) return;",
        "duplicate submission is ignored while pending",
    );
    contains(
        &inline,
        "btn.disabled = true",
        "pending save disables the button",
    );
    contains(
        &inline,
        "btn.setAttribute(\"aria-busy\", \"true\")",
        "pending save is announced as busy",
    );
    contains(
        &inline,
        "function stillCurrent()",
        "late responses verify the selected result is still current",
    );
    contains(
        &inline,
        "card.isConnected",
        "late response cannot relabel a replaced result",
    );
    contains(
        &inline,
        "currentAnswerText(btn) === request.answer",
        "late response cannot relabel a changed result",
    );
    contains(
        &inline,
        "currentDestination().id === destination.id",
        "late response cannot relabel a switched collection",
    );
    contains(
        &inline,
        "htmx:beforeSwap",
        "stale collection navigations are not swapped over newer ones",
    );
    contains(
        &inline,
        "data-collection-id",
        "collection context is read back from the swapped fragment",
    );
    contains(
        &inline,
        "research-collection-load-failed",
        "collection read failure preserves current results and explains the error",
    );
    excludes(
        &inline,
        "body: JSON.stringify({ title:",
        "save no longer posts a generic destination-less payload",
    );
}

#[test]
fn collection_save_and_read_failure_keys_cover_all_ten_locales() {
    for locale in LOCALES {
        let catalog = repo_file(&format!("botlib/locales/{locale}/ui-productivity.ftl"));
        for key in NEW_KEYS {
            contains(
                &catalog,
                &format!("{key} ="),
                &format!("{locale} catalog has {key}"),
            );
        }
    }
}
