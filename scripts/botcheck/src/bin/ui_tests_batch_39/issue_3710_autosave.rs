use super::conflict_guard::{recover, GuardEntry};
use super::support::{block_source, matches, read_repo, require_contains, suite};
use serde_json::json;

const TYPES: &str = "botserver/crates/botdocs/src/types_core.rs";
const CRUD: &str = "botserver/crates/botdocs/src/handlers_api/crud.rs";
const DRIVE: &str = "botserver/crates/botdocs/src/storage_drive.rs";
const GATE: &str = "botserver/crates/botdocs/src/storage_save_version.rs";
const PAYLOAD: &str = "botserver/crates/botdocs/src/storage_save_back/payload.rs";
const DOCS: &str = "botbook/src/08-rest-api-tools/docs-api.md";

#[test]
fn save_request_carries_optional_expected_version() {
    let types = read_repo(TYPES);
    let request = block_source(&types, "pub struct DocsSaveRequest").to_string();
    assert!(
        matches(&request, r"pub expected_version:\s*Option<u64>"),
        "DocsSaveRequest carries an optional expected_version"
    );
    assert!(
        matches(
            &request,
            r"#\[serde\(default\)\][\s\S]{0,200}?pub expected_version:"
        ),
        "expected_version is serde-defaulted so an old body still deserializes"
    );
    let Some(content_at) = request.find("pub content: String") else {
        assert!(false, "content field");
        return;
    };
    let Some(expected_at) = request.find("pub expected_version") else {
        assert!(false, "expected_version field");
        return;
    };
    assert!(
        content_at < expected_at,
        "content stays required: only the precondition is new"
    );
}

#[test]
fn save_and_autosave_thread_expected_version() {
    let crud = read_repo(CRUD);
    let threaded = crud.matches("expected_version: req.expected_version").count();
    assert_eq!(
        threaded, 2,
        "save and autosave both pass expected_version to the storage layer"
    );
}

#[test]
fn version_gate_runs_before_write_and_absent_allows() {
    let drive = read_repo(DRIVE);
    let gate = read_repo(GATE);
    let Some(gate_at) = drive.find("version_allows(expected_version") else {
        assert!(false, "version gate call");
        return;
    };
    let Some(write_at) = drive.find("content.as_bytes()") else {
        assert!(false, "body write");
        return;
    };
    assert!(
        write_at > gate_at,
        "the version precondition is checked before the body write"
    );
    assert!(
        matches(&gate, r"None => true"),
        "an absent expected_version keeps the unconditional write"
    );
    require_contains(
        &drive,
        "DocsSaveError::VersionConflict(Box::new(DocsVersionConflict",
        "a stale version returns the typed Docs version conflict",
    );
}

#[test]
fn conflict_response_names_flat_current_fields() {
    let gate = read_repo(GATE);
    let payload = read_repo(PAYLOAD);
    assert!(
        gate.contains("doc_save_version_conflict"),
        "the refusal has a stable machine code"
    );
    assert!(matches(&gate, r"StatusCode::CONFLICT"), "the refusal is a 409");
    for field in [
        "current_version",
        "current_content",
        "current_title",
        "current_updated_at",
    ] {
        let quoted = format!("\"{field}\"");
        assert!(
            gate.contains(quoted.as_str()),
            "the 409 names {field}"
        );
    }
    assert!(
        matches(
            &payload,
            r"DocsSaveError::VersionConflict\(conflict\) => \(\*conflict\)\.into_response\(\)"
        ),
        "the save path answers the 409 instead of a generic 500"
    );
}

#[test]
fn client_and_server_agree_on_wire_names() {
    let guard = suite("docs/docs-conflict-guard.js");
    assert!(
        guard.contains("current_version") && guard.contains("current_content"),
        "the shipped guard reads the same current_* fields the server sends"
    );
    let sender = suite("docs/modules/02a_save_conflict.js");
    require_contains(&sender, "expected_version", "the shipped editor sends expected_version");
    let docs = read_repo(DOCS);
    assert!(
        docs.contains("expected_version") && docs.contains("409"),
        "the Docs API page documents the precondition and the 409"
    );
}

#[test]
fn shipped_guard_recovers_from_refusal_without_reload() {
    let mut entry = GuardEntry {
        base_version: Some(3),
        base_content: "<p>base paragraph</p>".to_string(),
    };
    let refusal = json!({
        "code": "doc_save_version_conflict",
        "expected_version": 3,
        "current_version": 5,
        "current_content": "<p>remote paragraph</p>",
        "current_title": "Quarterly report",
    });
    let mut reloaded = false;
    let outcome = recover(
        &mut entry,
        "<p>local paragraph</p>",
        &refusal,
        &mut |_doc_id| {
            reloaded = true;
            None::<serde_json::Value>
        },
    );
    assert_eq!(
        outcome.expected_version, 5,
        "recovery retries from the current_version the server named"
    );
    assert!(
        outcome.body.contains("remote paragraph") && outcome.body.contains("local paragraph"),
        "recovery keeps both revisions instead of overwriting the remote body"
    );
    assert!(!reloaded, "a refusal that carries current_content needs no extra reload");
    assert!(outcome.merged);
    assert!(!outcome.reloaded);
}
