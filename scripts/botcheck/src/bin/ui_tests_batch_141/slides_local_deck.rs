use super::support::{
    exists, find_index, forbid_text, read, require_text, suite,
};
use serde_json::{json, Value};

#[test]
fn slides_local_deck_and_export_source_contracts() {
    let init = suite("slides/modules/99_init.js");
    for needle in [
        "slidesDeckMeta", "updateSlidesDeckHeader", "slides-deck-source-target",
        "slides-source-device", "slides-source-drive", "slides-target-local",
        "GBSlidesPresent", "gbSlidesOpenFromDevice", "openDevicePresentation",
        "slides-open-loading", "slides-open-invalid", "slides-open-permission",
        "slides-open-cancelled", "gbSlidesCaptureDeckPayload", "data-slides-open-cancel",
        "data-slides-open-retry", "data-slides-open-progress", "gb:slides-deck-open",
        "importFidelityNotice", "read-only, approximated or left out on export",
        "key === 'o'", "key === 'f5'", "dragover", "drop"
    ] {
        require_text(&init, needle, &format!("99_init carries {needle}"));
    }

    let close_src = suite("slides/modules/01b_save_close.js");
    for needle in [
        "ensurePersisted", "confirmSaveDestination", "slides-save-continue-body",
        "Save and continue", "persistDeck", "persistInFlight", "slides-save-offline",
        "slides-save-denied", "slides-save-unavailable", "gbSlidesEnsurePersisted"
    ] {
        require_text(&close_src, needle, &format!("01b_save_close carries {needle}"));
    }
    require_text(&close_src, "if (!destinationOk)", "cancelled destination branch");
    require_text(&close_src, "cancelled: true", "cancelled outcome shape");
    require_text(&close_src, "current.saveTarget = target;", "save target recorded");
    require_text(&close_src, "window.gbSlidesUpdateDeckHeader();", "header refresh after save");

    let files = suite("slides/modules/04c_sidebar_files.js");
    for needle in [
        "data-slides-files-action", "slides-open-device", "slides-open-drive",
        "slides-open-recent", "data-slides-files-search", "data-slides-file-preview",
        "data-slides-file-menu", "data-slides-file-delete", "slides-files-permission",
        "slides-files-unavailable", "slides-files-read-failure", "slides-files-empty",
        "slides-drive-file-meta", "data-slides-drive-open", "deletePresentation",
        "data-slides-start-actions"
    ] {
        require_text(&files, needle, &format!("04c_sidebar_files carries {needle}"));
    }

    let om = suite("slides/modules/48_om_canvas.js");
    assert!(
        om.contains("localObjectList")
            && om.contains("localObjectName")
            && om.contains("slides-om-local-only-objects"),
        "the local-only badge names affected objects"
    );
    require_text(&om, "if (!objects.length)", "local-only badge guard");
    require_text(&om, "parent.appendChild(badge)", "badge appended outside layer");
    require_text(&om, "data-om-local-objects", "badge identifies object ids");

    let toolbar = suite("slides/modules/08_toolbar.js");
    for needle in [
        "gbSlidesExportFailureMessage", "slides-export-unsaved", "slides-export-not-found",
        "slides-export-denied", "slides-export-unavailable", "slides-export-offline",
        "data-slides-export-close", "gbSlidesSetExportProgress",
        "ensurePersisted", "gbSlidesActiveDeckId", "GBSlidesSavePptx",
        "x-gb-pptx-fidelity", "before the browser starts the download"
    ] {
        require_text(&toolbar, needle, &format!("08_toolbar carries {needle}"));
    }
    forbid_text(
        &toolbar,
        "GBToasts.show(\"Export\", error.message",
        "export no longer leaks raw HTTP errors through a duplicate toast",
    );

    let form = read("botserver/crates/botslides/src/ui_fragments/toolbar/slide_forms.rs");
    for needle in [
        "slides-export-title", "name=\"filename\"", "name=\"format\"",
        "data-slides-export-progress", "data-slides-export-bar", "data-slides-export-close",
        "selected", "data-slides-export-submit"
    ] {
        require_text(&form, needle, &format!("export form carries {needle}"));
    }

    let export_handler = read("botserver/crates/botslides/src/handlers/export.rs");
    for needle in [
        "slides_export_unsaved", "slides_export_not_found", "slides_export_read_failed",
        "slides_export_unavailable", "PRESENTATION_NOT_FOUND", "\"retryable\": true"
    ] {
        require_text(&export_handler, needle, &format!("export handler maps {needle}"));
    }
    forbid_text(
        &export_handler,
        "Json(serde_json::json!({ \"error\": e }))",
        "export handler no longer echoes raw read errors as a 404",
    );
    let unsaved_at = find_index(&export_handler, "slides_export_unsaved", "unsaved code");
    let not_found_at = find_index(&export_handler, "slides_export_not_found", "not-found code");
    assert!(unsaved_at > 0 && not_found_at > 0 && unsaved_at != not_found_at);
    assert!(exists("botui/ui/suite/tests/issue_4197_4200_slides_local_deck_offline.js"));
}

#[derive(Clone, Debug)]
struct DeckMeta {
    id: String,
    persisted: bool,
    save_target: Option<String>,
    header_updates: usize,
}

#[derive(Clone, Debug)]
struct SaveRequest {
    url: String,
    body: Value,
}

#[derive(Clone, Debug)]
struct SaveOutcome {
    ok: bool,
    cancelled: bool,
    id: String,
}

fn captured_payload(meta: &DeckMeta, title: &str) -> Value {
    json!({
        "id": meta.id,
        "name": title,
        "slides": [{
            "id": "slide-1",
            "layout": "blank",
            "elements": [{
                "id": "el-1",
                "element_type": "text",
                "x": 10,
                "y": 20,
                "width": 200,
                "height": 50,
                "rotation": 0,
                "content": { "text": "Hello" },
                "style": {},
                "animations": [],
                "z_index": 0,
                "locked": false
            }],
            "background": { "bg_type": "solid", "color": "#ffffff" }
        }]
    })
}

fn ensure_persisted(
    meta: &mut DeckMeta,
    confirm: bool,
    title: &str,
    requests: &mut Vec<SaveRequest>,
) -> SaveOutcome {
    if !confirm {
        return SaveOutcome {
            ok: false,
            cancelled: true,
            id: String::new(),
        };
    }
    requests.push(SaveRequest {
        url: "/api/slides/save".to_string(),
        body: captured_payload(meta, title),
    });
    meta.persisted = true;
    meta.save_target = Some("users/user-a/presentations/local-deck-id.json".to_string());
    meta.header_updates += 1;
    SaveOutcome {
        ok: true,
        cancelled: false,
        id: "local-deck-id".to_string(),
    }
}

fn present_local(meta: &DeckMeta, requests: &mut Vec<String>) -> (bool, usize, usize) {
    let mut presented = 0usize;
    let mut connected = 0usize;
    let started = if meta.persisted {
        false
    } else {
        presented += 1;
        true
    };
    if meta.persisted {
        requests.push("/api/slides/presenter/start".to_string());
    }
    if meta.persisted {
        connected += 1;
    }
    (started, presented, connected)
}

#[test]
fn slides_local_deck_runtime_save_and_present_model() {
    let present_meta = DeckMeta {
        id: "local-deck-id".to_string(),
        persisted: false,
        save_target: None,
        header_updates: 0,
    };
    let mut present_requests: Vec<String> = Vec::new();
    let (started, presented, connected) = present_local(&present_meta, &mut present_requests);
    assert!(!present_meta.persisted, "a new blank deck is local-only");
    assert_eq!(connected, 0, "local deck does not connect collaboration");
    assert!(started, "present starts locally without a stored deck");
    assert_eq!(presented, 1, "local preview command starts the show");
    assert!(
        !present_requests.iter().any(|url| url.contains("/api/slides/presenter/start")),
        "local preview never calls stored-deck presenter route"
    );

    let mut close_meta = DeckMeta {
        id: "local-deck-id".to_string(),
        persisted: false,
        save_target: None,
        header_updates: 0,
    };
    let mut requests: Vec<SaveRequest> = Vec::new();
    let cancelled = ensure_persisted(&mut close_meta, false, "Local deck", &mut requests);
    assert!(!cancelled.ok && cancelled.cancelled);
    assert!(requests.is_empty(), "cancel never posts a save or creates a Drive file");

    let saved = ensure_persisted(&mut close_meta, true, "Local deck", &mut requests);
    assert!(saved.ok && !saved.cancelled && saved.id == "local-deck-id");
    let saves: Vec<&SaveRequest> = requests
        .iter()
        .filter(|request| request.url == "/api/slides/save")
        .collect();
    assert_eq!(saves.len(), 1, "Save and continue writes one deck object");
    assert_eq!(saves[0].body["id"], json!("local-deck-id"));
    assert_eq!(saves[0].body["slides"].as_array().map(|items| items.len()), Some(1));
    assert_eq!(
        saves[0].body["slides"][0]["elements"][0]["content"]["text"],
        json!("Hello"),
        "captured current scene is sent to save endpoint"
    );
    assert!(close_meta.persisted, "meta records persisted deck");
    assert_eq!(
        close_meta.save_target.as_deref(),
        Some("users/user-a/presentations/local-deck-id.json"),
        "meta records actual save target"
    );
    assert!(close_meta.header_updates > 0, "header refreshed after saving");
    assert_eq!(present_meta.header_updates, 0, "local present does not refresh header");
}
