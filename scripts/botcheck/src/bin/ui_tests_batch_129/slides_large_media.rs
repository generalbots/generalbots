//! Rust port of botui/ui/suite/tests/webtest-slides-large/10_media.js.

use super::support::{
    count_matches, forbid_text, read, require_text,
};

const IMPORT_RS: &str = "botserver/crates/botslides/src/pptx/import.rs";
const ROUTES_RS: &str = "botserver/crates/botslides/src/routes.rs";
const STORAGE_RS: &str = "botserver/crates/botslides/src/storage.rs";

#[test]
fn imported_picture_bytes_become_inline_base64_data_url() {
    let src = read(IMPORT_RS);
    require_text(&src, "data:{mime};base64,", "import builds a data URL from media bytes");
    require_text(
        &src,
        "base64::engine::general_purpose::STANDARD.encode(&bytes)",
        "base64 engine encodes raw zip media bytes",
    );
    require_text(
        &src,
        "element_type: \"image\".to_string()",
        "media is an element of the deck model",
    );
    require_text(&src, "parse_pic_element(", "picture parsing is the media entry point");
}

#[test]
fn media_import_uploads_nothing_and_stores_no_object_reference() {
    let src = read(IMPORT_RS);
    for marker in ["upload", "put_object", "media_url", "object_ref", "source_path: Some"] {
        forbid_text(&src, marker, "import.rs has no upload object marker");
    }
    let drive_mentions = count_matches(&src, "Drive");
    assert!(
        drive_mentions <= 1,
        "no Drive write calls in import.rs (comments only), saw {drive_mentions}"
    );
}

#[test]
fn load_routes_return_whole_serialized_deck_with_inline_media() {
    let routes = read(ROUTES_RS);
    let storage = read(STORAGE_RS);
    require_text(&routes, "/api/slides/load", "full-deck load route exists");
    require_text(&routes, "/api/slides/:id", "by-id load route exists");
    require_text(
        &storage,
        "serde_json::from_slice(&bytes)",
        "whole JSON body is parsed into Presentation",
    );
    require_text(
        &storage,
        "let presentation: Presentation =",
        "load yields the full Presentation model",
    );
}

#[test]
fn drive_persistence_writes_one_whole_pretty_printed_deck_object() {
    let storage = read(STORAGE_RS);
    require_text(
        &storage,
        "serde_json::to_string_pretty(presentation)",
        "full deck serialized on save",
    );
    require_text(
        &storage,
        ".put_object(\"gbo\", &path, content.into_bytes()",
        "one object write per save",
    );
    require_text(
        &storage,
        "{}/{}.json",
        "deck stored as single JSON object per presentation",
    );
    assert!(
        count_matches(&storage, "put_object(") >= 2,
        "media and deck each use whole-object writes"
    );
}
