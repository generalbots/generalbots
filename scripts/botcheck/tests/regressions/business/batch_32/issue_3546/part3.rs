use super::*;
use super::part2::*;

pub fn issue_3546_preview_fit_fill_and_apply() -> Result<(), String> {
    let mut env = PhotosEnv::new(BTreeMap::new(), "user-a", true);
    ensure(
        !env.data.contains_key("gb-wallpaper"),
        "opening the preview must not change the desktop",
    )?;
    env.lightbox_open("drive/a.jpg", "a.jpg");
    ensure(
        !env.data.contains_key("gb-wallpaper"),
        "opening the preview must not change the desktop",
    )?;
    ensure(
        env.text("photosLbStatus").starts_with("Preview only"),
        "the preview explains that the desktop is unchanged",
    )?;
    env.click("photosLbFit");
    ensure(
        env.style("photosLbImg", "objectFit") == "contain",
        "Fit previews contain",
    )?;
    env.click("photosLbFill");
    ensure(
        env.style("photosLbImg", "objectFit") == "cover",
        "Fill previews cover",
    )?;
    env.set_value("photosLbPosition", "top");
    env.dispatch_change("photosLbPosition");
    env.click("photosLbFit");
    env.click("photosLbApply");
    let applied_raw = env
        .data_get_string("gb-wallpaper-photo:user-a")
        .ok_or_else(|| "photo record missing".to_string())?;
    let applied: Value = serde_json::from_str(&applied_raw)
        .map_err(|error| format!("photo record JSON: {error}"))?;
    ensure(
        applied.get("path").and_then(Value::as_str) == Some("drive/a.jpg"),
        "the source path is stored, not rewritten",
    )?;
    ensure(
        applied.get("fit").and_then(Value::as_str) == Some("contain"),
        "the previewed fit is applied",
    )?;
    ensure(
        applied.get("position").and_then(Value::as_str) == Some("top"),
        "the previewed position is applied",
    )?;
    ensure(
        env.data_get("gb-wallpaper").map(String::as_str) == Some("photo"),
        "the per-user photo wallpaper is active",
    )?;
    ensure(
        env.style("body", "backgroundImage") == "url(\"blob:drive/a.jpg\")",
        "the photo paints the desktop",
    )?;
    ensure(
        wallpaper_event_seen(&env, "photo"),
        "the desktop is notified of the photo wallpaper",
    )?;
    ensure(
        !env.hidden("photosLbUndo"),
        "undo is offered after a change",
    )?;
    Ok(())
}

pub fn issue_3546_undo_restores_builtin() -> Result<(), String> {
    let mut env = PhotosEnv::new(BTreeMap::new(), "user-a", true);
    apply_photo_via_lightbox(&mut env)?;
    ensure(
        env.undo_last(),
        "undo restores the previous background",
    )?;
    ensure(
        env.data_get("gb-wallpaper").map(String::as_str) == Some("default"),
        "undo returns to the bundled default",
    )?;
    ensure(
        !env.data.contains_key("gb-wallpaper-photo:user-a"),
        "the photo record is removed on undo",
    )?;
    ensure(
        env.data_get("gb-photos-wallpaper:user-a").map(String::as_str) == Some("default"),
        "the per-user record follows the undo",
    )?;
    ensure(
        env.style("body", "backgroundImage").is_empty(),
        "the photo paint is cleared on undo",
    )?;
    Ok(())
}

pub fn issue_3546_undo_restores_photo_and_account_isolation() -> Result<(), String> {
    let mut env = PhotosEnv::new(BTreeMap::new(), "user-a", true);
    apply_photo_via_lightbox(&mut env)?;
    ensure(
        env.apply("ocean"),
        "a bundled wallpaper replaces the photo",
    )?;
    ensure(
        env.data_get("gb-wallpaper").map(String::as_str) == Some("ocean"),
        "the bundled wallpaper is active",
    )?;
    ensure(
        !env.data.contains_key("gb-wallpaper-photo:user-a"),
        "the photo record waits in the undo slot",
    )?;
    ensure(
        env.undo_last(),
        "undoing a bundled wallpaper restores the photo",
    )?;
    let restored_raw = env
        .data_get_string("gb-wallpaper-photo:user-a")
        .ok_or_else(|| "restored photo record missing".to_string())?;
    let restored: Value = serde_json::from_str(&restored_raw)
        .map_err(|error| format!("restored photo JSON: {error}"))?;
    ensure(
        restored.get("path").and_then(Value::as_str) == Some("drive/a.jpg"),
        "undo restores the same source path",
    )?;
    ensure(
        restored.get("fit").and_then(Value::as_str) == Some("contain"),
        "undo restores the previewed fit",
    )?;
    ensure(
        env.style("body", "backgroundImage") == "url(\"blob:drive/a.jpg\")",
        "undo paints the previous photo again",
    )?;

    let mut shared = env.data.clone();
    shared.insert(
        "gb-user-data".to_string(),
        json!({"id": "user-b"}).to_string(),
    );
    shared.insert(
        "gb-wallpaper-previous".to_string(),
        json!({
            "kind": "photo",
            "owner": "user-a",
            "photo": {
                "path": "drive/a.jpg",
                "name": "a.jpg",
                "fit": "contain",
                "position": "top",
            }
        })
        .to_string(),
    );
    let mut second = PhotosEnv::new(shared, "user-b", true);
    ensure(
        second.current() == "default",
        "another account starts from the default background",
    )?;
    ensure(
        second.data_get("gb-wallpaper-photo:user-a").is_some(),
        "the first account's photo record is left untouched",
    )?;
    ensure(
        second.hidden("photosWallpaperUndo"),
        "another account is not offered the first account's undo",
    )?;
    ensure(
        !second.undo_last(),
        "another account cannot undo into the first account's photo",
    )?;
    ensure(
        second.data_get("gb-wallpaper").map(String::as_str) == Some("default"),
        "the refused undo leaves the desktop unchanged",
    )?;
    Ok(())
}

pub fn issue_3546_bundled_preview_fit_crop() -> Result<(), String> {
    let mut env = PhotosEnv::new(BTreeMap::new(), "user-a", true);
    env.preview("ocean");
    env.click("photosWallpaperFit");
    ensure(
        env.attr("photosWallpaperCanvas", "data-fit") == "true",
        "Fit switches the bundled preview to contain",
    )?;
    env.click("photosWallpaperCrop");
    ensure(
        env.attr("photosWallpaperCanvas", "data-fit") == "false",
        "Crop switches the bundled preview back to cover",
    )?;
    Ok(())
}

pub fn issue_3546_sources_never_write_image() -> Result<(), String> {
    let wallpapers = read_suite("photos/modules/01_wallpapers.js")?;
    let lightbox = read_suite("photos/modules/02_lightbox.js")?;
    ensure(
        !wallpapers.contains("/api/files/write"),
        "wallpaper changes never write the source image",
    )?;
    ensure(
        !lightbox.contains("/api/files/write"),
        "the lightbox never writes the source image",
    )?;
    Ok(())
}
