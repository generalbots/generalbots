//! #4681/#4792 — multi-story HTTP round trip against the read-only story map.
//!
//! Exercises every storyline (header, footer, footnote, endnote and body) in
//! sequence through the real Axum routes. After each edit only the named story
//! part may change in the stored package, the story map must expose the new
//! text without rewriting any object, and handles for identical text in other
//! stories must stay independent.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use serde_json::Value;
use tower::ServiceExt;

use crate::handlers_api::docx_story::test_support::*;
use crate::state::DocState;
use crate::storage_docx_story::package_path;
use crate::storage_docx_story::test_support::{
    assert_only_part_changed, story_package_with_body, zip_parts,
};

const STORIES_PATH: &str = "/api/docs/docx/stories";
const PATCH_PATH: &str = "/api/docs/docx/story-patch";
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

fn app(state: Arc<DocState>) -> axum::Router {
    crate::configure_docs_routes().with_state(state)
}

fn get_request(doc_id: &str) -> Request<Body> {
    let mut request = Request::builder()
        .method(Method::GET)
        .uri(format!("{STORIES_PATH}?id={doc_id}"))
        .body(Body::empty())
        .expect("build GET request");
    request.extensions_mut().insert(user(ALICE));
    request
}

fn patch_request(doc_id: &str, part: &str, para_id: &str, text: &str, version: u64) -> Request<Body> {
    let body = serde_json::json!({
        "id": doc_id,
        "part": part,
        "para_id": para_id,
        "text": text,
        "expected_version": version,
    })
    .to_string();
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(PATCH_PATH)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .expect("build POST request");
    request.extensions_mut().insert(user(ALICE));
    request
}

async fn response_json(response: axum::response::Response) -> Result<(StatusCode, Value), String> {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .map_err(|error| format!("read response body: {error}"))?;
    let value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("response json: {error}"))?;
    Ok((status, value))
}

/// Package with identical text in every story kind, separator notes and an
/// extra binary part that no story edit may touch.
fn all_story_package() -> Result<Vec<u8>, String> {
    let base = story_package_with_body(concat!(
        r#"<w:p w14:paraId="BODY_A"><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
        r#"<w:p w14:paraId="BODY_B"><w:r><w:t>Repeated</w:t></w:r></w:p>"#
    ))?;
    let header = format!(
        concat!(
            r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="{W14}"><w:p w14:paraId="HDR_ONCE"><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
            r#"<w:p w14:paraId="HDR_FIELD"><w:fldSimple w:instr=" PAGE ">"#,
            r#"<w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:hdr>"#
        ),
        W14 = W14_NS
    );
    let footer = format!(
        concat!(
            r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="{W14}"><w:p w14:paraId="FOOT_ONCE"><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
            r#"</w:ftr>"#
        ),
        W14 = W14_NS
    );
    let footnotes = format!(
        concat!(
            r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="{W14}">"#,
            r#"<w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#,
            r#"<w:footnote w:id="2"><w:p w14:paraId="FN_ONCE"><w:r><w:t>Repeated</w:t></w:r></w:p></w:footnote>"#,
            r#"</w:footnotes>"#
        ),
        W14 = W14_NS
    );
    let endnotes = format!(
        concat!(
            r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="{W14}">"#,
            r#"<w:endnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:endnote>"#,
            r#"<w:endnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:endnote>"#,
            r#"<w:endnote w:id="3"><w:p w14:paraId="EN_ONCE"><w:r><w:t>Repeated</w:t></w:r></w:p></w:endnote>"#,
            r#"</w:endnotes>"#
        ),
        W14 = W14_NS
    );
    let mut edits = botcore::office_zip::PackageEdits::new();
    edits.put("word/header1.xml", header.into_bytes());
    edits.put("word/footer1.xml", footer.into_bytes());
    edits.put("word/footnotes.xml", footnotes.into_bytes());
    edits.add("word/endnotes.xml", endnotes.into_bytes());
    edits.add("word/custom/preserve.bin", vec![0, 159, 146, 150, 255, 1, 2, 3]);
    botcore::office_zip::rewrite_package_editing(&base, &edits)
}

fn paragraph_node<'a>(body: &'a Value, part: &str, para_id: &str) -> Option<&'a Value> {
    body["nodes"].as_array()?.iter().find(|node| {
        node["handle"]["kind"] == "paragraph"
            && node["handle"]["part"] == part
            && node["handle"]["paragraph_id"] == para_id
    })
}

/// Concatenates the text nodes inside one paragraph span in document order.
fn paragraph_text(body: &Value, part: &str, para_id: &str) -> Option<String> {
    let paragraph = paragraph_node(body, part, para_id)?;
    let start = paragraph["start"].as_u64()?;
    let end = paragraph["end"].as_u64()?;
    let nodes = body["nodes"].as_array()?;
    let mut text = String::new();
    for node in nodes {
        if node["handle"]["part"] != part || node["handle"]["kind"] != "text" {
            continue;
        }
        let node_start = node["start"].as_u64().unwrap_or(u64::MAX);
        let node_end = node["end"].as_u64().unwrap_or(0);
        if node_start >= start && node_end <= end {
            text.push_str(node["text"].as_str().unwrap_or(""));
        }
    }
    Some(text)
}

fn assert_header_field_protected(body: &Value) -> Result<(), String> {
    let field = paragraph_node(body, "word/header1.xml", "HDR_FIELD")
        .ok_or("HDR_FIELD paragraph missing")?;
    assert_eq!(field["editable"], false, "protected field must not be editable");
    let boundaries = body["boundaries"].as_array().ok_or("boundaries missing")?;
    assert!(
        boundaries.iter().any(|boundary| {
            boundary["part"] == "word/header1.xml"
                && boundary["kind"] == "field"
                && boundary["protected"] == true
        }),
        "header field boundary missing: {boundaries:?}"
    );
    Ok(())
}

#[tokio::test]
async fn http_story_edits_run_across_all_story_kinds_and_the_map_stays_read_only()
-> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = all_story_package()?;
    let doc_id = "multi-story";
    seed_story_document(&drive, doc_id, &package, "<p>Repeated </p><p>Repeated</p>", 4);
    let state = state_with_story_store_and_rollout(
        Arc::clone(&drive),
        opted_in_release_rollout(BUCKET),
    );
    let app = app(Arc::clone(&state));

    // Initial discovery: identical text has one independent handle per story.
    let before_get = drive.map().clone();
    let initial = app
        .clone()
        .oneshot(get_request(doc_id))
        .await
        .map_err(|error| format!("router error: {error}"))?;
    let (status, body) = response_json(initial).await?;
    assert_eq!(status, StatusCode::OK, "initial map: {body}");
    assert_eq!(body["id"], doc_id);
    assert_eq!(body["version"], 4);
    assert_eq!(drive.map().clone(), before_get, "GET stories must not write objects");
    assert_header_field_protected(&body)?;

    let stories = body["stories"].as_array().ok_or("stories array missing")?;
    for (part, story) in [
        ("word/document.xml", "document"),
        ("word/header1.xml", "header"),
        ("word/footer1.xml", "footer"),
        ("word/footnotes.xml", "footnote"),
        ("word/endnotes.xml", "endnote"),
    ] {
        assert!(
            stories.iter().any(|entry| entry["part"] == part && entry["story"] == story),
            "missing {part}/{story} summary: {stories:?}"
        );
    }
    let mut seen_handles = BTreeSet::new();
    for (part, story, para_id) in [
        ("word/document.xml", "document", "BODY_A"),
        ("word/document.xml", "document", "BODY_B"),
        ("word/header1.xml", "header", "HDR_ONCE"),
        ("word/footer1.xml", "footer", "FOOT_ONCE"),
        ("word/footnotes.xml", "footnote", "FN_ONCE"),
        ("word/endnotes.xml", "endnote", "EN_ONCE"),
    ] {
        let node = paragraph_node(&body, part, para_id)
            .ok_or_else(|| format!("{part}#{para_id} paragraph handle missing"))?;
        assert_eq!(node["handle"]["story"], story, "{part}#{para_id} story");
        assert_eq!(node["handle"]["kind"], "paragraph");
        assert_eq!(node["editable"], true, "{part}#{para_id} editable");
        assert_eq!(
            node["handle"]["path"],
            serde_json::json!([]),
            "{part}#{para_id} root-level paragraph has no structural ancestors"
        );
        let handle = node["handle"]["node"].as_u64().ok_or("handle index missing")?;
        assert!(seen_handles.insert(handle), "handle index reused: {handle}");
        assert_eq!(
            paragraph_text(&body, part, para_id).as_deref(),
            Some("Repeated"),
            "{part}#{para_id} initial text"
        );
    }

    let targets = [
        ("word/header1.xml", "header", "HDR_ONCE", "Repeated header edited"),
        ("word/footer1.xml", "footer", "FOOT_ONCE", "Repeated footer edited"),
        ("word/footnotes.xml", "footnote", "FN_ONCE", "Repeated footnote edited"),
        ("word/endnotes.xml", "endnote", "EN_ONCE", "Repeated endnote edited"),
        ("word/document.xml", "document", "BODY_B", "Repeated body edited"),
    ];
    let mut expected = vec![
        ("word/document.xml", "BODY_A", "Repeated".to_string()),
        ("word/document.xml", "BODY_B", "Repeated".to_string()),
        ("word/header1.xml", "HDR_ONCE", "Repeated".to_string()),
        ("word/footer1.xml", "FOOT_ONCE", "Repeated".to_string()),
        ("word/footnotes.xml", "FN_ONCE", "Repeated".to_string()),
        ("word/endnotes.xml", "EN_ONCE", "Repeated".to_string()),
    ];
    let mut version = 4u64;

    for (part, story, para_id, replacement) in targets {
        let before_package = drive
            .read(BUCKET, &package_path(ALICE, doc_id))
            .ok_or("stored package missing")?;
        let before_parts = zip_parts(&before_package)?;
        let before_body_bytes = drive
            .read(BUCKET, &crate::storage_docx_story::doc_path(ALICE, doc_id))
            .ok_or("stored body missing")?;

        let response = app
            .clone()
            .oneshot(patch_request(doc_id, part, para_id, replacement, version))
            .await
            .map_err(|error| format!("router error: {error}"))?;
        let (status, patch) = response_json(response).await?;
        assert_eq!(status, StatusCode::OK, "{part}#{para_id}: {patch}");
        assert_eq!(patch["changed"], true, "{part}#{para_id}: {patch}");
        assert_eq!(patch["previous_version"], version, "{part}#{para_id}");
        assert_eq!(patch["version"], version + 1, "{part}#{para_id}");

        let after_package = drive
            .read(BUCKET, &package_path(ALICE, doc_id))
            .ok_or("stored package disappeared")?;
        let after_parts = zip_parts(&after_package)?;
        assert_only_part_changed(&before_parts, &after_parts, part);
        assert_eq!(
            after_parts.get("word/custom/preserve.bin"),
            before_parts.get("word/custom/preserve.bin"),
            "{part}#{para_id} touched the unrelated binary part"
        );
        let changed_xml = String::from_utf8(
            after_parts
                .get(part)
                .cloned()
                .ok_or_else(|| format!("{part} missing after edit"))?,
        )
        .map_err(|error| format!("{part} utf8: {error}"))?;
        assert!(
            changed_xml.contains(replacement),
            "{part}#{para_id} replacement missing: {changed_xml}"
        );

        let after_body_bytes = drive
            .read(BUCKET, &crate::storage_docx_story::doc_path(ALICE, doc_id))
            .ok_or("stored body disappeared")?;
        if part == "word/document.xml" {
            assert_ne!(
                after_body_bytes, before_body_bytes,
                "body story edit must update the Docs editor body"
            );
            let body_text = String::from_utf8(after_body_bytes)
                .map_err(|error| format!("body utf8: {error}"))?;
            assert!(body_text.contains(replacement), "body html missing edit: {body_text}");
        } else {
            assert_eq!(
                after_body_bytes, before_body_bytes,
                "{part}#{para_id} must leave body html untouched"
            );
        }

        // Refresh the read-only map after every edit and verify both the new
        // text and the unchanged sibling texts.
        let before_get = drive.map().clone();
        let map_response = app
            .clone()
            .oneshot(get_request(doc_id))
            .await
            .map_err(|error| format!("router error: {error}"))?;
        let (status, body) = response_json(map_response).await?;
        assert_eq!(status, StatusCode::OK, "{part}#{para_id} map: {body}");
        assert_eq!(
            drive.map().clone(),
            before_get,
            "{part}#{para_id} map GET must not write objects"
        );
        assert_eq!(body["version"], version + 1, "{part}#{para_id} map version");
        assert_header_field_protected(&body)?;
        for entry in &mut expected {
            if entry.0 == part && entry.1 == para_id {
                entry.2 = replacement.to_string();
            }
        }
        for (expected_part, expected_id, expected_text) in expected.iter() {
            let actual = paragraph_text(&body, expected_part, expected_id)
                .ok_or_else(|| format!("{expected_part}#{expected_id} map handle missing"))?;
            assert_eq!(
                actual, *expected_text,
                "{part}#{para_id} edit changed {expected_part}#{expected_id} in the map"
            );
        }
        let node = paragraph_node(&body, part, para_id)
            .ok_or_else(|| format!("{part}#{para_id} edited handle missing"))?;
        assert_eq!(node["handle"]["story"], story);
        version += 1;
    }

    assert_eq!(version, 9);
    Ok(())
}
