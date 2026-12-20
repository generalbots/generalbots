use std::collections::HashMap;

use serde_json::Value;

use super::common::{check, regex, suite_file, MemoryStorage};
use super::photos_lightbox::Lightbox;
use super::photos_wallpapers::Wallpapers;

#[test]
fn issue_3546_preview_cancel_reopen_undo_and_photo_flow() {
    let mut first = Wallpapers::boot(MemoryStorage::new());
    check(first.current() == "default", "a fresh account starts on the default background");
    check(first.storage.get("gb-wallpaper").is_none(), "a fresh account has no stored preference");

    first.preview("ocean");
    first.fit = true;
    first.update_preview();
    check(first.canvas_data_fit == "true", "the built-in preview can switch to fit");
    check(first.storage.get("gb-wallpaper").is_none(), "previewing a built-in wallpaper changes no preference");
    check(
        first.storage.get("gb-wallpaper-previous").is_none(),
        "a cancelled preview creates no undo entry",
    );
    check(first.current() == "default", "the active background is still the default");

    check(first.apply_wallpaper("ocean", false, false), "the previewed built-in can be applied explicitly");
    check(first.storage.get("gb-wallpaper").as_deref() == Some("ocean"), "the applied choice is stored");
    check(
        first.body.data_wallpaper.as_deref() == Some("ocean"),
        "the desktop carries the applied built-in",
    );

    let mut second = Wallpapers::boot(MemoryStorage::from_data(first.storage.data.clone()));
    second.user_id = "user-a".into();
    second.init();
    check(second.current() == "ocean", "the applied background is restored after reopening");
    check(second.tile_has_class("ocean", "is-applied"), "the reopened grid marks the saved wallpaper");

    let mut undo_app = Wallpapers::boot(MemoryStorage::new());
    check(undo_app.apply_wallpaper("ocean", false, false), "apply the first built-in");
    check(undo_app.apply_wallpaper("forest", false, false), "apply a second built-in");
    check(undo_app.storage.get("gb-wallpaper").as_deref() == Some("forest"), "the second choice is active");
    check(undo_app.undo_last(), "undo accepts the previous background");
    check(undo_app.storage.get("gb-wallpaper").as_deref() == Some("ocean"), "undo restores the prior built-in");
    check(
        undo_app.body.data_wallpaper.as_deref() == Some("ocean"),
        "undo repaints the previous background",
    );
    check(!undo_app.undo_last(), "undo cannot move past the recorded previous state");

    let mut photo_app = Wallpapers::boot(MemoryStorage::new());
    let mut lightbox = Lightbox::new();
    lightbox.open("drive/a.jpg", "a.jpg");
    check(photo_app.storage.get("gb-wallpaper").is_none(), "opening the photo lightbox still changes no preference");
    check(lightbox.fit == "cover", "the photo preview starts in fill/cover mode");
    lightbox.click_fit();
    check(lightbox.fit == "contain", "Fit previews contain without saving");
    lightbox.set_position("top");
    check(photo_app.storage.get("gb-wallpaper").is_none(), "positioning the preview changes no preference");
    check(lightbox.apply(&mut photo_app), "the previewed photo can be applied explicitly");
    check(lightbox.status().contains("Background applied"), "applying a photo confirms the preview");

    let stored_raw = photo_app.storage.get("gb-wallpaper-photo:user-a").unwrap_or_default();
    let stored: Value = serde_json::from_str(&stored_raw).unwrap_or(Value::Null);
    check(stored["path"].as_str() == Some("drive/a.jpg"), "the source path is stored, not rewritten");
    check(stored["name"].as_str() == Some("a.jpg"), "the source name is stored, not rewritten");
    check(stored["fit"].as_str() == Some("contain"), "the previewed fit is applied");
    check(stored["position"].as_str() == Some("top"), "the previewed position is applied");
    check(photo_app.current() == "photo", "the photo is the active background");
    check(
        photo_app.body.background_image() == "url(\"blob:drive/a.jpg\")",
        "the photo paints the desktop",
    );
    check(!lightbox.undo_hidden, "undo is offered after applying a photo");
    check(lightbox.blob_calls == 1, "the source image is only read, never written");

    check(photo_app.undo_last(), "undo restores the previous built-in");
    check(photo_app.storage.get("gb-wallpaper").as_deref() == Some("default"), "undo returns to the bundled default");
    check(
        photo_app.storage.get("gb-wallpaper-photo:user-a").is_none(),
        "undo removes the photo preference",
    );
    check(photo_app.body.background_image().is_empty(), "undo clears the photo paint");

    let wallpapers_js = suite_file("photos/modules/01_wallpapers.js");
    let box_js = suite_file("photos/modules/02_lightbox.js");
    check(
        !wallpapers_js.contains("/api/files/write") && !wallpapers_js.contains("/api/files/upload"),
        "the wallpaper module has no write/upload path",
    );
    check(
        !box_js.contains("/api/files/write") && !box_js.contains("/api/files/upload"),
        "the lightbox has no write/upload path",
    );
}

#[test]
fn issue_3546_failed_save_keeps_source_and_preference_and_chat_contract() {
    let data = HashMap::new();
    let mut storage = MemoryStorage::from_data(data);
    let _ = storage.set("gb-wallpaper", "mountains");
    let _ = storage.set("gb-wallpaper-owner", "user-a");
    let _ = storage.set("gb-photos-wallpaper:user-a", "mountains");
    storage.fail_keys.push("gb-wallpaper-photo:user-a".into());
    let mut app = Wallpapers::boot(storage);
    check(app.current() == "mountains", "the prior built-in is active before the failed save");
    let before = app.body.background_image();

    let applied = app.set_photo("drive/keep.jpg", "keep.jpg", "blob:drive/keep.jpg", "contain", "center");
    check(!applied, "a failed photo save reports failure");
    check(app.status_error, "a failed photo save marks the status as an error");
    check(
        app.storage.get("gb-wallpaper").as_deref() == Some("mountains"),
        "a failed save leaves the prior wallpaper preference intact",
    );
    check(
        app.storage.get("gb-wallpaper-photo:user-a").is_none(),
        "a failed save writes no partial photo preference",
    );
    check(
        app.body.background_image() == before,
        "a failed save leaves the painted background unchanged",
    );
    check(
        regex("Could not save the background preference").is_match(&app.status_text),
        "the failed save is explained inline",
    );

    let mut storage2 = MemoryStorage::new();
    let _ = storage2.set("gb-wallpaper", "mountains");
    let _ = storage2.set("gb-wallpaper-owner", "user-a");
    let _ = storage2.set("gb-photos-wallpaper:user-a", "mountains");
    storage2.fail_keys.push("gb-wallpaper".into());
    let mut apply_fail = Wallpapers::boot(storage2);
    apply_fail.body.data_wallpaper = Some("mountains".into());
    check(!apply_fail.apply_wallpaper("forest", false, false), "a failed built-in save reports failure");
    check(
        apply_fail.storage.get("gb-wallpaper").as_deref() == Some("mountains"),
        "a failed built-in save keeps the previous preference",
    );
    check(
        apply_fail.body.data_wallpaper.as_deref() == Some("mountains"),
        "a failed built-in save keeps the previous paint",
    );

    let html = suite_file("photos/photos.html");
    let chat = suite_file("photos/photos-chat.js");
    check(html.contains("/suite/js/entity-chat.js"), "the gallery loads the shared Chat panel");
    check(html.contains("id=\"photosChat\""), "markup exposes the Chat host");
    check(html.contains("id=\"photosChatOpen\""), "the preview offers the fit question");
    check(chat.contains("window.GBEntityChat.attach"), "the handoff uses the shared panel");
    check(chat.contains("naturalWidth"), "the context carries the aspect ratio");
    check(chat.contains("objectFit"), "the context carries the fit mode");
    check(
        !chat.contains("drive/") && !chat.contains(".path"),
        "no image path reaches the Chat context",
    );
    check(
        !regex("sendMessage\\s*\\(").is_match(&chat),
        "the handoff never sends automatically",
    );
}
