use super::support::{count_matches, file_exists, require_match, require_text, suite};
use serde_json::Value;
use std::collections::BTreeMap;

const WALLPAPERS: &[(&'static str, &'static str)] = &[
    ("default", "Default"),
    ("mountains", "Mountains"),
    ("clean", "Clean"),
    ("ocean", "Ocean"),
    ("forest", "Forest"),
    ("sunset", "Sunset"),
    ("night", "Night Sky"),
    ("aurora", "Aurora"),
    ("retro", "Retro"),
    ("paper", "Paper"),
    ("desert", "Desert"),
    ("sakura", "Sakura"),
    ("mint", "Mint"),
    ("graphite", "Graphite"),
    ("nebula", "Nebula"),
    ("coral", "Coral"),
];

fn photos_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Clone)]
struct Auth {
    user: String,
}

struct WallpaperModel {
    data: BTreeMap<String, String>,
    auth: Option<Auth>,
    fit: bool,
    preview_id: String,
    status: String,
    events: Vec<String>,
    apply_disabled: bool,
    canvas_fit: String,
}

impl WallpaperModel {
    fn new(data: BTreeMap<String, String>, user: Option<&str>) -> Self {
        Self {
            data,
            auth: user.map(|id| Auth { user: id.to_string() }),
            fit: false,
            preview_id: "default".to_string(),
            status: String::new(),
            events: Vec::new(),
            apply_disabled: false,
            canvas_fit: "false".to_string(),
        }
    }
    fn scope(&self) -> String {
        if let Some(auth) = &self.auth {
            return auth.user.clone();
        }
        if let Some(raw) = self.data.get("gb-user-data") {
            if let Ok(value) = serde_json::from_str::<Value>(raw) {
                for key in ["id", "sub", "user_id"] {
                    if let Some(id) = value.get(key).and_then(Value::as_str) {
                        return id.to_string();
                    }
                }
            }
        }
        "anonymous".to_string()
    }
    fn authorized(&self) -> bool {
        self.auth.is_some()
    }
    fn label(id: &str) -> String {
        for (item_id, label) in WALLPAPERS {
            if *item_id == id {
                return (*label).to_string();
            }
        }
        "Default".to_string()
    }
    fn list(&self) -> Vec<&'static str> {
        WALLPAPERS.iter().map(|(id, _)| *id).collect()
    }
    fn current(&self) -> String {
        match self.data.get("gb-wallpaper") {
            Some(value) => value.clone(),
            None => "default".to_string(),
        }
    }
    fn apply(&mut self, id: &str) -> bool {
        if !WALLPAPERS.iter().any(|(item, _)| *item == id) || !self.authorized() {
            return false;
        }
        let scope = self.scope();
        self.data.insert("gb-wallpaper".to_string(), id.to_string());
        self.data.insert("gb-wallpaper-owner".to_string(), scope.clone());
        self.data.insert(format!("gb-photos-wallpaper:{scope}"), id.to_string());
        self.data.remove(&format!("gb-wallpaper-photo:{scope}"));
        self.events.push("gb-wallpaper-changed".to_string());
        self.preview_id = id.to_string();
        self.status = if id == "default" {
            "Background reset to Default.".to_string()
        } else {
            format!("Background set to {}.", Self::label(id))
        };
        true
    }
    fn reset(&mut self) -> bool {
        self.apply("default")
    }
    fn restore_for_user(&mut self) {
        if !self.authorized() {
            return;
        }
        let scope = self.scope();
        let owner = self.data.get("gb-wallpaper-owner").cloned();
        let mine = self.data.get(&format!("gb-photos-wallpaper:{scope}")).cloned();
        let mine = match mine {
            Some(value) => value,
            None => {
                if let Some(owner) = owner {
                    if owner != scope {
                        self.apply("default");
                    }
                }
                return;
            }
        };
        if owner.as_deref() == Some(scope.as_str()) && self.current() == mine {
            return;
        }
        let target = if mine == "photo" { "default" } else { mine.as_str() };
        self.apply(target);
    }
    fn update_preview(&mut self) {
        self.canvas_fit = if self.fit { "true" } else { "false" }.to_string();
    }
    fn init(&mut self) {
        self.restore_for_user();
        let stored = self.current();
        self.preview_id = if stored == "photo" { "default".to_string() } else { stored };
        self.update_preview();
        if !self.authorized() {
            self.apply_disabled = true;
        }
        self.status = format!("Previewing {}.", Self::label(&self.preview_id));
    }
    fn click_fit(&mut self) {
        self.fit = true;
        self.update_preview();
    }
    fn click_crop(&mut self) {
        self.fit = false;
        self.update_preview();
    }
}

#[test]
fn photos_files_exist() {
    assert!(file_exists("botui/ui/suite/photos/photos.js"), "photos.js missing");
    assert!(file_exists("botui/ui/suite/photos/photos.html"), "photos.html missing");
    assert!(
        file_exists("botui/ui/suite/photos/modules/01_wallpapers.js"),
        "photos wallpaper module missing"
    );
}

#[test]
fn photos_mounts_after_load_ready_state_complete() {
    let src = suite("photos/photos.js");
    let html = suite("photos/photos.html");
    require_match(&src, r"readyState", "photos.js missing readyState guard");
    require_text(&src, "if (document.readyState === \"loading\")", "loading guard");
    require_text(
        &src,
        "document.addEventListener(\"DOMContentLoaded\", ready, { once: true });",
        "deferred boot through session readiness",
    );
    for id in [
        "gb-photos", "photosRefresh", "photosCount", "photosGrid", "photosLightbox",
        "photosLbClose", "photosLbImg",
    ] {
        require_text(&html, &format!("id=\"{id}\""), "photos html id");
    }
    require_text(&html, "id=\"photosGrid\"", "photos grid marker present");
    require_text(&src, "function bootPhotos()", "boot function");
    require_text(&src, "root.gbPhotos = {", "photos api surface");
    require_text(&src, "window.GBPhotos = root.gbPhotos;", "photos api export");
}

#[test]
fn photos_one_listener_per_control_refresh() {
    let src = suite("photos/photos.js");
    require_text(&src, "if (refresh && !refresh.dataset.gbPhotosInit) {", "refresh guard");
    require_text(&src, "refresh.dataset.gbPhotosInit = \"1\";", "refresh marker");
    assert_eq!(
        count_matches(&src, "refresh.addEventListener(\"click\", load)"),
        1,
        "expected <=1 click listener on photosRefresh"
    );
    assert_eq!(
        count_matches(&src, "photosLbClose"),
        1,
        "lightbox close lookup appears once"
    );
}

#[test]
fn photos_hostile_input_as_text_no_unescaped_filenames() {
    let src = suite("photos/photos.js");
    assert!(
        src.contains("escapeHtml") || src.contains("textContent"),
        "photos should escape hostile filenames/input"
    );
    require_text(&src, "function escapeHtml(value)", "escape helper present");
    require_text(&src, ".replace(/&/g, \"&amp;\")", "escapes ampersand");
    require_text(&src, ".replace(/</g, \"&lt;\")", "escapes less-than");
    require_text(&src, ".replace(/>/g, \"&gt;\")", "escapes greater-than");
    assert_eq!(
        photos_escape("<script>alert('x')</script>&"),
        "&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;&amp;"
    );
}

#[test]
fn photos_3380_lists_bundled_wallpapers_without_drive() {
    let src = suite("photos/modules/01_wallpapers.js");
    for id in [
        "default", "mountains", "clean", "ocean", "forest", "sunset", "night", "aurora",
        "retro", "paper", "desert", "sakura", "mint", "graphite", "nebula", "coral",
    ] {
        require_text(&src, &format!("id: \"{id}\""), "bundled wallpaper id");
    }
    let mut model = WallpaperModel::new(BTreeMap::new(), Some("user-a"));
    model.init();
    assert!(model.list().len() >= 10, "the bundled wallpaper list is missing");
    assert!(
        model.list().contains(&"default"),
        "the default wallpaper is missing"
    );
    assert!(
        model.status.starts_with("Previewing"),
        "the wallpaper section should show a preview status"
    );
}

#[test]
fn photos_3380_set_as_background_authorized_and_persists_per_user() {
    let mut data = BTreeMap::new();
    data.insert("gb-user-data".to_string(), "{\"id\":\"user-a\"}".to_string());
    let mut model = WallpaperModel::new(data, Some("user-a"));
    model.init();
    assert!(model.apply("ocean"), "apply should succeed for a signed-in user");
    assert_eq!(
        model.data.get("gb-wallpaper").map(String::as_str),
        Some("ocean"),
        "the desktop wallpaper preference was not persisted"
    );
    assert_eq!(
        model.data.get("gb-wallpaper-owner").map(String::as_str),
        Some("user-a"),
        "the wallpaper owner was not recorded"
    );
    assert_eq!(
        model.data.get("gb-photos-wallpaper:user-a").map(String::as_str),
        Some("ocean"),
        "the per-user wallpaper record is missing"
    );
    assert!(
        model.events.iter().any(|event| event == "gb-wallpaper-changed"),
        "the desktop was not notified of the wallpaper change"
    );
    assert!(model.reset());
    assert_eq!(
        model.data.get("gb-wallpaper").map(String::as_str),
        Some("default"),
        "reset should restore the default wallpaper"
    );
    let src = suite("photos/modules/01_wallpapers.js");
    require_text(&src, "localStorage.setItem(WALL_KEY, item.id);", "persists wallpaper");
    require_text(&src, "localStorage.setItem(OWNER_KEY, userScope());", "persists owner");
    require_text(&src, "localStorage.setItem(userKey(), item.id);", "persists per-user record");
    require_text(&src, "new CustomEvent(\"gb-wallpaper-changed\"", "notifies desktop");
}

#[test]
fn photos_3380_unauthorized_users_cannot_change_desktop() {
    let mut model = WallpaperModel::new(BTreeMap::new(), None);
    model.init();
    assert!(
        !model.apply("ocean"),
        "unauthorized apply must be refused"
    );
    assert!(
        !model.data.contains_key("gb-wallpaper"),
        "an unauthorized user changed the wallpaper"
    );
    assert!(model.apply_disabled, "the apply button should be disabled");
    let src = suite("photos/modules/01_wallpapers.js");
    require_text(&src, "function authorized()", "authorization check");
    require_text(&src, "if (!item || item.id !== id || !authorized()) return false;", "apply auth gate");
    require_text(&src, "apply.disabled = true;", "disables apply button");
    require_text(&src, "apply.setAttribute(\"aria-disabled\", \"true\");", "aria disabled applies");
}

#[test]
fn photos_3380_crop_and_fit_preview_modes_are_wired() {
    let mut model = WallpaperModel::new(BTreeMap::new(), Some("user-a"));
    model.init();
    model.click_fit();
    assert_eq!(model.canvas_fit, "true", "Fit should switch the preview to contain");
    model.click_crop();
    assert_eq!(model.canvas_fit, "false", "Crop should switch the preview back to cover");
    let src = suite("photos/modules/01_wallpapers.js");
    require_text(&src, "if (fitBtn) fitBtn.addEventListener(\"click\", function () { fit = true; updatePreview(); });", "fit binding");
    require_text(&src, "if (crop) crop.addEventListener(\"click\", function () { fit = false; updatePreview(); });", "crop binding");
    require_text(&src, "canvas.setAttribute(\"data-fit\", fit ? \"true\" : \"false\");", "data-fit preview attr");
    require_text(&src, "canvas.style.backgroundSize = fit ? \"contain\" : \"cover\";", "contain/cover preview");
}

#[test]
fn photos_3380_another_account_does_not_inherit_previous_wallpaper() {
    let mut data = BTreeMap::new();
    data.insert("gb-user-data".to_string(), "{\"id\":\"user-a\"}".to_string());
    data.insert("gb-wallpaper".to_string(), "ocean".to_string());
    data.insert("gb-wallpaper-owner".to_string(), "user-a".to_string());
    data.insert("gb-photos-wallpaper:user-a".to_string(), "ocean".to_string());
    data.insert("gb-user-data".to_string(), "{\"id\":\"user-b\"}".to_string());
    let mut model = WallpaperModel::new(data, Some("user-b"));
    model.init();
    assert_eq!(
        model.data.get("gb-wallpaper").map(String::as_str),
        Some("default"),
        "user B inherited user A's wallpaper"
    );
    assert_eq!(
        model.data.get("gb-wallpaper-owner").map(String::as_str),
        Some("user-b"),
        "the owner should move to the current user"
    );
    assert_eq!(
        model.current(),
        "default",
        "the current wallpaper should be default"
    );
    let src = suite("photos/modules/01_wallpapers.js");
    require_text(&src, "if (owner && owner !== scope) applyWallpaper(\"default\", { quiet: true, skipPrevious: true });", "no cross-account inheritance");
}
