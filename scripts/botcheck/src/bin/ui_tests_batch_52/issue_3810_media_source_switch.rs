use super::slides_model::SlidesHub;
use super::support::{require_text, suite};
use serde_json::Value;

fn open_media(hub: &mut SlidesHub, id: &str) {
    hub.open();
    hub.select(id);
}

fn last_body(hub: &SlidesHub, path: &str) -> Value {
    hub.last_call(path)
        .map(|call| call.body.clone())
        .unwrap_or_else(|| { assert!(false, "no request posted to {path}"); unreachable!() })
}

fn source_keys_of(body: &Value) -> String {
    let mut keys: Vec<&str> = body
        .as_object()
        .map(|map| map.keys().map(String::as_str).collect())
        .unwrap_or_default();
    keys.retain(|key| matches!(*key, "src" | "url" | "drivePath" | "file"));
    keys.sort();
    keys.join(",")
}

#[test]
fn slides_media_source_switch_cases() {
    const URL_A: &str = "https://qa.invalid/A.png";
    const DRIVE_B: &str = "/B.png";

    // 1. An empty media selection cannot be inserted.
    let mut hub = SlidesHub::new();
    hub.open();
    hub.select("media-image");
    assert!(hub.insert_disabled, "URL source should wait for a value");
    hub.select("media-drive");
    assert!(hub.insert_disabled, "Drive source should wait for a value");
    hub.do_insert();
    assert!(hub.fetch_calls.is_empty(), "doInsert posted an unresolved media source");
    hub.close();

    // 2. URL -> Drive clears the staged URL and preview.
    let mut hub = SlidesHub::new();
    hub.open();
    hub.select("media-image");
    hub.type_field("url", URL_A);
    assert_eq!(hub.preview_image.as_deref(), Some(URL_A));
    assert_eq!(
        hub.option_values_selected().get("src").map(String::as_str),
        Some(URL_A)
    );
    assert!(!hub.insert_disabled, "URL insert did not enable");
    hub.select("media-drive");
    assert!(hub.option_cache_none(), "Drive switch kept URL cache");
    assert!(hub.preview_image.is_none(), "Drive switch kept URL preview");
    assert!(hub.insert_disabled, "Drive switch kept Insert enabled without a file");
    assert_eq!(hub.source_keys_selected(), "", "Drive switch returned stale source");
    assert_eq!(hub.field_value("url"), Some(""), "URL field survived Drive switch");
    hub.type_field("drivePath", DRIVE_B);
    assert!(hub.preview_image.is_none(), "typed Drive path borrowed URL preview");
    assert_eq!(
        hub.option_values_selected().get("drivePath").map(String::as_str),
        Some(DRIVE_B)
    );
    assert_eq!(hub.source_keys_selected(), "drivePath");
    hub.close();

    // 3. Editing another source replaces the staged one.
    let mut hub = SlidesHub::new();
    hub.open();
    hub.select("media-image");
    hub.type_field("url", URL_A);
    hub.type_field("drivePath", DRIVE_B);
    assert_eq!(hub.field_value("url"), Some(""), "typing Drive path kept URL value");
    assert!(hub.preview_image.is_none(), "typing Drive path kept URL preview");
    assert_eq!(hub.source_keys_selected(), "drivePath", "both source values were staged");
    hub.type_field("url", URL_A);
    assert_eq!(
        hub.field_value("drivePath"),
        Some(""),
        "typing URL kept Drive path value"
    );
    assert_eq!(hub.preview_image.as_deref(), Some(URL_A));
    assert_eq!(hub.source_keys_selected(), "src", "old Drive path staged again");
    hub.close();

    // 4. URL -> Drive inserts only the resolved Drive file.
    let mut hub = SlidesHub::new();
    hub.set_share_link_ok(true);
    hub.set_share_link_url("/link/B.png");
    hub.open();
    hub.select("media-image");
    hub.type_field("url", URL_A);
    hub.select("media-drive");
    hub.type_field("drivePath", DRIVE_B);
    hub.do_insert();
    assert_eq!(hub.fetch_calls.len(), 2, "Drive insert should share-link then element/add");
    let share = hub.fetch_calls[0].body.clone();
    assert_eq!(share["path"], DRIVE_B, "share-link used stale URL instead of Drive path");
    let body = last_body(&hub, "/api/slides/element/add");
    assert_eq!(body["src"], "http://localhost/link/B.png");
    assert_eq!(source_keys_of(&body), "src", "final payload contains more than one source");
    assert!(!body.to_string().contains("A.png"), "old URL leaked into final insert");

    // 5. Drive -> URL inserts only the URL.
    let mut hub = SlidesHub::new();
    hub.set_share_link_ok(true);
    hub.set_share_link_url("/link/B.png");
    hub.open();
    hub.select("media-drive");
    hub.type_field("drivePath", DRIVE_B);
    hub.click_resolve_immediate();
    assert_eq!(hub.preview_image.as_deref(), Some("http://localhost/link/B.png"));
    hub.select("media-image");
    assert!(hub.option_cache_none(), "URL switch kept resolved Drive cache");
    assert!(hub.preview_image.is_none(), "URL switch kept Drive preview");
    assert!(hub.insert_disabled, "URL switch kept Insert enabled without URL");
    assert_eq!(hub.source_keys_selected(), "", "URL switch returned stale Drive source");
    assert_eq!(hub.field_value("drivePath"), Some(""), "Drive path survived URL switch");
    hub.type_field("url", URL_A);
    assert_eq!(hub.preview_image.as_deref(), Some(URL_A));
    hub.clear_calls();
    hub.do_insert();
    assert_eq!(hub.fetch_calls.len(), 1, "URL insert must not call share-link");
    let body = last_body(&hub, "/api/slides/element/add");
    assert_eq!(body["src"], URL_A, "final src is not current URL");
    assert_eq!(source_keys_of(&body), "src");
    assert!(!body.to_string().contains("B.png"), "old Drive value leaked into insert");

    // 6. A late Drive resolution cannot overwrite a newer URL.
    let mut hub = SlidesHub::new();
    hub.open();
    hub.select("media-drive");
    hub.type_field("drivePath", DRIVE_B);
    let pending = hub.begin_resolve_deferred().unwrap_or_else(|| { assert!(false, "resolution started"); unreachable!() });
    hub.select("media-image");
    hub.type_field("url", URL_A);
    hub.release_resolve(&pending, true);
    assert_eq!(hub.preview_image.as_deref(), Some(URL_A), "late Drive resolution replaced URL preview");
    assert_eq!(
        hub.option_values_selected().get("src").map(String::as_str),
        Some(URL_A),
        "late Drive resolution replaced staged URL"
    );
    assert_eq!(hub.source_keys_selected(), "src", "late Drive source leaked into URL choice");
    hub.clear_calls();
    hub.do_insert();
    let body = last_body(&hub, "/api/slides/element/add");
    assert_eq!(body["src"], URL_A, "late Drive resolution changed posted src");
    assert!(!body.to_string().contains("B.png"), "late Drive resolution leaked into insert");

    // 7. A late file read cannot overwrite a newer Drive pick.
    let mut hub = SlidesHub::new();
    hub.open();
    hub.select("media-upload");
    let read = hub.pick_file(Some(1200)).unwrap_or_else(|| { assert!(false, "local pick starts a read"); unreachable!() });
    hub.select("media-drive");
    hub.type_field("drivePath", DRIVE_B);
    hub.complete_file_read(&read, "data:image/png;base64,QUFB");
    assert!(hub.preview_image.is_none(), "late file A replaced Drive preview");
    assert_ne!(hub.option_cache_source(), Some("file"), "late file kept stale cache");
    assert_eq!(
        hub.option_values_selected().get("drivePath").map(String::as_str),
        Some(DRIVE_B),
        "newer Drive pick was lost"
    );
    assert_eq!(hub.source_keys_selected(), "drivePath", "late file leaked into source");
    hub.close();

    // 8. Cancelling the file pick clears the staged image.
    let mut hub = SlidesHub::new();
    hub.open();
    hub.select("media-upload");
    let read = hub.pick_file(Some(900)).unwrap_or_else(|| { assert!(false, "local pick starts a read"); unreachable!() });
    hub.complete_file_read(&read, "data:image/png;base64,QUFB");
    assert_eq!(hub.preview_image.as_deref(), Some("data:image/png;base64,QUFB"));
    assert!(!hub.insert_disabled, "chosen local file did not arm Insert");
    assert!(hub.pick_file(None).is_none());
    assert!(hub.preview_image.is_none(), "cancelled pick kept picture");
    assert!(hub.insert_disabled, "cancelled pick kept Insert armed");
    assert_eq!(hub.source_keys_selected(), "", "cancelled pick kept source");
    hub.close();

    // 9. An oversized local image is rejected, not staged.
    let mut hub = SlidesHub::new();
    hub.open();
    hub.select("media-upload");
    assert!(hub.pick_file(Some(1024 * 1024 + 1)).is_none());
    assert!(hub.preview_image.is_none() && hub.insert_disabled, "oversized image was staged");
    assert_eq!(hub.status, "<slides-insert-file-too-large>", "oversize gave no reason");
    assert_eq!(hub.field_value("file"), Some(""), "oversized pick stayed in field");
    hub.close();

    // Source assertions keep the Rust model aligned with the shipped modules.
    let dialog = suite("slides/modules/11_insert_dialog.js");
    let fields = suite("slides/modules/11b_insert_fields.js");
    let actions = suite("slides/modules/12_insert_actions.js");
    let place = suite("slides/modules/13_insert_place.js");
    require_text(&actions, "SlidesInsertHub.stageSource = function", "stageSource");
    require_text(&actions, "this.clearOtherSources(source);", "clearOtherSources");
    require_text(&actions, "delete values.url;", "drops url source");
    require_text(&actions, "delete values.drivePath;", "drops drivePath source");
    require_text(&actions, "delete values.file;", "drops file source");
    require_text(&actions, "SlidesInsertHub.supportedVideo = function", "supportedVideo");
    require_text(&fields, "if (file.size > 1024 * 1024)", "file size guard");
    require_text(&fields, "slides-insert-file-too-large", "file too large message");
    require_text(&fields, "if (generation !== self.mediaGeneration || !self.dialog) return;", "file read guard");
    require_text(&fields, "this.optionCache = null;", "reset media cache");
    require_text(&fields, "this.mediaGeneration += 1;", "generation bump");
    require_text(&dialog, "this.optionCache = null;", "dialog resets cache");
    require_text(&place, "window.location.origin + url", "share-link origin resolution");
}
