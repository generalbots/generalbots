use super::slides_model::SlidesHub;
use super::slides_place::option_map;
use super::support::{require_absent, require_match, require_text, suite};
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

#[test]
fn slides_insert_media_cases() {
    const URL_A: &str = "https://qa.invalid/A.png";
    const DRIVE_B: &str = "/B.png";

    // 1. The video card asks for a video, not an image.
    let mut hub = SlidesHub::new();
    open_media(&mut hub, "media-video");
    assert_eq!(
        hub.item_field_names(),
        vec!["url".to_string(), "alt".to_string()],
        "video form carries image fields"
    );
    assert!(hub.field_value("file").is_none() && hub.field_value("fit").is_none());
    assert_eq!(hub.first_label_key(), Some("<slides-insert-video-url-label>"));
    assert!(hub.insert_disabled, "video insert must start disabled");
    hub.close();

    // 2. A video link previews as video and enables insertion.
    let mut hub = SlidesHub::new();
    open_media(&mut hub, "media-video");
    hub.type_field("url", "https://qa.invalid/clip.mp4");
    assert_eq!(hub.preview_video.as_deref(), Some("https://qa.invalid/clip.mp4"));
    assert!(hub.preview_image.is_none(), "video preview used an image element");
    assert!(!hub.insert_disabled, "supported video did not enable insert");
    assert_eq!(
        hub.option_values_selected().get("src").map(String::as_str),
        Some("https://qa.invalid/clip.mp4")
    );
    hub.close();

    // 3. An unsupported video link stays disabled and explains why.
    let mut hub = SlidesHub::new();
    open_media(&mut hub, "media-video");
    hub.type_field("url", "https://qa.invalid/notes.txt");
    assert!(hub.preview_video.is_none() && hub.preview_image.is_none());
    assert!(hub.insert_disabled, "unsupported link enabled insert");
    assert!(hub.preview_caption.is_some(), "unsupported preview gave no caption");
    hub.close();

    // 4. URL -> Drive drops the URL picture and submits only the pick.
    let mut hub = SlidesHub::new();
    hub.set_share_link_ok(true);
    hub.set_share_link_url("/link/B.png");
    open_media(&mut hub, "media-image");
    hub.type_field("url", URL_A);
    assert_eq!(hub.preview_image.as_deref(), Some(URL_A));
    hub.select("media-drive");
    assert!(hub.preview_image.is_none(), "switching to Drive kept A's picture");
    assert!(hub.option_cache_none(), "switching to Drive kept A's cache");
    assert_eq!(hub.source_keys_selected(), "", "A src leaked into Drive form");
    assert!(hub.insert_disabled, "Drive insert enabled before a file is chosen");
    hub.type_field("drivePath", DRIVE_B);
    assert_eq!(
        hub.option_values_selected().get("drivePath").map(String::as_str),
        Some(DRIVE_B)
    );
    assert!(!hub.insert_disabled, "chosen Drive path did not enable insert");
    hub.do_insert();
    let share = last_body(&hub, "/api/files/share-link");
    assert_eq!(share["path"], DRIVE_B, "share-link did not resolve chosen file");
    let add = last_body(&hub, "/api/slides/element/add");
    assert_eq!(add["src"], "http://localhost/link/B.png", "posted src is not B");
    assert_eq!(add["element_type"], "image", "Drive image insert changed element type");
    assert!(!add.to_string().contains("qa.invalid/A.png"), "A leaked into insert");

    // 5. Drive -> URL replaces B with the typed link and drops the path.
    let mut hub = SlidesHub::new();
    hub.set_share_link_ok(true);
    hub.set_share_link_url("/link/B.png");
    open_media(&mut hub, "media-drive");
    hub.type_field("drivePath", DRIVE_B);
    hub.click_resolve_immediate();
    assert_eq!(hub.preview_image.as_deref(), Some("http://localhost/link/B.png"));
    hub.select("media-image");
    assert!(hub.preview_image.is_none(), "switching to URL kept B's picture");
    assert!(hub.option_cache_none(), "switching to URL kept B's cache");
    assert!(hub.insert_disabled, "URL insert enabled before a link is typed");
    assert_eq!(hub.source_keys_selected(), "", "B source leaked into URL form");
    hub.type_field("url", "https://qa.invalid/C.png");
    let options = hub.option_values_selected();
    assert_eq!(options.get("src").map(String::as_str), Some("https://qa.invalid/C.png"));
    assert!(options
        .get("drivePath")
        .map(|value| value.is_empty())
        .unwrap_or(true));
    assert_eq!(hub.preview_image.as_deref(), Some("https://qa.invalid/C.png"));
    hub.clear_calls();
    hub.do_insert();
    assert!(hub.calls_to("/api/files/share-link").is_empty(), "URL insert called share-link");
    let add = last_body(&hub, "/api/slides/element/add");
    assert_eq!(add["src"], "https://qa.invalid/C.png");
    assert!(!add.to_string().contains("link/B.png"), "B leaked into URL insert");

    // 6. Image -> video clears the image; video posts a video payload.
    let mut hub = SlidesHub::new();
    open_media(&mut hub, "media-image");
    hub.type_field("url", "https://qa.invalid/P.png");
    assert!(hub.preview_image.is_some(), "image preview missing before switch");
    hub.select("media-video");
    assert!(hub.preview_image.is_none() && hub.preview_video.is_none());
    assert!(hub.insert_disabled, "video insert enabled by inherited image src");
    assert_eq!(hub.source_keys_selected(), "", "image src leaked into video form");
    hub.type_field("url", "https://qa.invalid/clip.mp4");
    let options = hub.option_values_selected();
    hub.place_by_id("media-video", &options).unwrap_or_else(|error| { assert!(false, "video place: {error:?}"); unreachable!() });
    let media = last_body(&hub, "/api/slides/media");
    assert_eq!(media["presentation_id"], "<deck>");
    assert_eq!(media["slide_index"], 0);
    assert_eq!(media["media"]["media_type"], "video");
    assert_eq!(media["media"]["mime"], "video/mp4");
    assert_eq!(media["media"]["src"], "https://qa.invalid/clip.mp4");
    assert_eq!(media["media"]["width"].as_f64(), Some(480.0));
    assert_eq!(media["media"]["height"].as_f64(), Some(270.0));
    assert!(media.get("element_type").is_none(), "video submitted as slide element");
    assert!(hub.calls_to("/api/slides/element/add").is_empty());
    let mut image_options = option_map(Some("https://qa.invalid/P.png"));
    image_options.insert("fit".to_string(), "contain".to_string());
    hub.place_by_id("media-image", &image_options).unwrap_or_else(|error| { assert!(false, "image place: {error:?}"); unreachable!() });
    let add = last_body(&hub, "/api/slides/element/add");
    assert_eq!(add["element_type"], "image");
    assert_eq!(add["src"], "https://qa.invalid/P.png");
    assert!(add.get("media_type").is_none(), "image insert leaked media type");
    hub.close();

    // 7. An unsupported video is rejected again at commit.
    let mut hub = SlidesHub::new();
    let error = hub
        .place_by_id("media-video", &option_map(Some("https://qa.invalid/notes.txt")))
        .expect_err("unsupported video link must not be inserted");
    assert_eq!(error, "<slides-insert-video-unsupported>");
    assert!(hub.fetch_calls.is_empty(), "unsupported video reached network");

    // 8. A failed Drive pick inserts nothing and stays recoverable.
    let mut hub = SlidesHub::new();
    hub.set_share_link_ok(false);
    open_media(&mut hub, "media-drive");
    hub.type_field("drivePath", "/missing.png");
    hub.click_resolve_immediate();
    assert!(hub.preview_image.is_none(), "failed pick rendered a preview");
    assert_eq!(hub.status, "<slides-insert-drive-link-failed>");
    hub.do_insert();
    assert!(hub.calls_to("/api/slides/element/add").is_empty(), "failed pick still inserted");
    assert_eq!(hub.status, "<slides-insert-status-failed>");
    assert!(!hub.insert_disabled, "failed insert left button disabled");
    hub.select("media-image");
    hub.type_field("url", "https://qa.invalid/ok.png");
    assert!(!hub.insert_disabled, "later URL choice did not recover form");
    assert_eq!(
        hub.option_values_selected().get("src").map(String::as_str),
        Some("https://qa.invalid/ok.png")
    );
    hub.close();

    // 9. Close/reopen and deck change never reuse a cached source.
    let mut hub = SlidesHub::new();
    open_media(&mut hub, "media-image");
    hub.type_field("url", URL_A);
    hub.close();
    hub.open();
    hub.select("media-image");
    assert!(hub.insert_disabled, "reopened hub kept old selection ready");
    assert!(hub.option_values_selected().get("src").is_none());
    assert!(hub.preview_image.is_none(), "reopened hub kept old picture");
    hub.type_field("url", "https://qa.invalid/Z.png");
    hub.set_deck("<deck2>");
    let options = hub.option_values_selected();
    hub.place_by_id("media-image", &options).unwrap_or_else(|error| { assert!(false, "image place: {error:?}"); unreachable!() });
    let add = last_body(&hub, "/api/slides/element/add");
    assert_eq!(add["presentation_id"], "<deck2>", "payload used cached deck id");
    hub.close();

    // 10. Insert on a video posts the media model and closes the hub.
    let mut hub = SlidesHub::new();
    open_media(&mut hub, "media-video");
    hub.type_field("url", "https://qa.invalid/clip.mp4");
    assert!(!hub.insert_disabled, "playable link did not arm video Insert");
    hub.do_insert();
    let media = last_body(&hub, "/api/slides/media");
    assert_eq!(media["presentation_id"], "<deck>");
    assert_eq!(media["slide_index"], 0);
    assert!(media.get("element_type").is_none() && media.get("src").is_none());
    assert!(hub.calls_to("/api/slides/element/add").is_empty());
    assert_eq!(media["media"]["media_type"], "video");
    assert_eq!(media["media"]["src"], "https://qa.invalid/clip.mp4");
    assert_eq!(media["media"]["width"].as_f64(), Some(480.0));
    assert_eq!(media["media"]["height"].as_f64(), Some(270.0));
    assert_eq!(media["media"]["controls"], true);
    assert!(media["media"]["poster"].is_null());
    assert!(!hub.dialog_open, "video Insert left hub open");
    assert_eq!(hub.toasts.len(), 1);
    assert_eq!(hub.toasts[0].kind, "success");
    assert_eq!(hub.recent.first().map(String::as_str), Some("media-video"));

    // 11. Every playable container posts a video media payload.
    for (extension, mime) in [
        ("webm", "video/webm"),
        ("mov", "video/quicktime"),
        ("m4v", "video/x-m4v"),
        ("ogv", "video/ogg"),
    ] {
        let mut hub = SlidesHub::new();
        let src = format!("https://qa.invalid/clip.{extension}?v=1");
        hub.place_by_id("media-video", &option_map(Some(&src)))
            .unwrap_or_else(|error| { assert!(false, "container place: {error:?}"); unreachable!() });
        let media = last_body(&hub, "/api/slides/media");
        assert_eq!(media["media"]["media_type"], "video");
        assert_eq!(media["media"]["src"], src);
        assert_eq!(media["media"]["mime"], mime, "{extension} mime changed");
        assert!(media.get("element_type").is_none());
    }

    // 12. A video link that stops being playable cannot be committed.
    let mut hub = SlidesHub::new();
    open_media(&mut hub, "media-video");
    hub.type_field("url", "https://qa.invalid/clip.mp4");
    assert!(!hub.insert_disabled);
    hub.type_field("url", "https://qa.invalid/notes.txt");
    assert!(hub.insert_disabled, "unsupported link stayed insertable");
    assert!(hub.preview_caption.is_some(), "unsupported link gave no reason");
    hub.do_insert();
    assert!(hub.calls_to("/api/slides/media").is_empty());
    assert!(hub.calls_to("/api/slides/element/add").is_empty());
    hub.type_field("url", "https://qa.invalid/clip.webm");
    hub.do_insert();
    let media = last_body(&hub, "/api/slides/media");
    assert_eq!(media["media"]["src"], "https://qa.invalid/clip.webm");
    hub.close();

    // 13. Image -> video -> image never reuses either picture.
    let mut hub = SlidesHub::new();
    open_media(&mut hub, "media-image");
    hub.type_field("url", URL_A);
    assert_eq!(hub.preview_image.as_deref(), Some(URL_A));
    hub.select("media-video");
    hub.type_field("url", "https://qa.invalid/clip.mp4");
    assert!(hub.preview_video.is_some() && hub.preview_image.is_none());
    hub.select("media-image");
    assert!(hub.preview_image.is_none() && hub.preview_video.is_none());
    assert!(hub.insert_disabled, "image card armed by inherited video link");
    assert_eq!(hub.source_keys_selected(), "");
    hub.type_field("url", "https://qa.invalid/C.png");
    assert_eq!(hub.preview_image.as_deref(), Some("https://qa.invalid/C.png"));
    assert_eq!(hub.source_keys_selected(), "src");
    hub.close();

    // 14. Static checks: shipped modules keep video on the media model.
    let catalog = suite("slides/modules/10_insert_catalog.js");
    let dialog = suite("slides/modules/11_insert_dialog.js");
    let place_src = suite("slides/modules/13_insert_place.js");
    require_text(&catalog, "SI_VIDEO_OPTIONS", "video dedicated option set");
    require_match(&catalog, r"media-video[\s\S]{0,160}options: SI_VIDEO_OPTIONS", "video card options");
    require_text(&dialog, "sl-insert-preview-video", "video preview element");
    require_text(&place_src, "\"/api/slides/media\"", "video endpoint");
    require_text(&place_src, "if (item.kind === \"image\") {", "image payload branch");
    for (index, source) in [catalog, dialog, place_src].iter().enumerate() {
        require_absent(
            source,
            r"(?i)<script|cdn\.|unpkg|jsdelivr|cdnjs",
            &format!("remote asset in insert module {index}"),
        );
    }
}
