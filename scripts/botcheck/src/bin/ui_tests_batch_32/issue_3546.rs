use crate::common::{ensure, read_suite};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const WALLPAPER_IDS: [&str; 16] = [
    "default", "mountains", "clean", "ocean", "forest", "sunset", "night", "aurora",
    "retro", "paper", "desert", "sakura", "mint", "graphite", "nebula", "coral",
];
const ELEMENT_IDS: [&str; 21] = [
    "gb-photos", "photosGrid", "photosLightbox", "photosLbImg", "photosLbClose",
    "photosLbFit", "photosLbFill", "photosLbPosition", "photosLbApply", "photosLbUndo",
    "photosLbStatus", "photosWallpaperGrid", "photosWallpaperCanvas", "photosWallpaperName",
    "photosWallpaperStatus", "photosWallpaperCrop", "photosWallpaperFit",
    "photosWallpaperSet", "photosWallpaperReset", "photosWallpaperUndo", "body",
];

#[derive(Clone, Default)]
struct Element {
    text: String,
    value: String,
    hidden: bool,
    style: BTreeMap<String, String>,
    attrs: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
struct Photo {
    path: String,
    name: String,
    fit: String,
    position: String,
}

#[derive(Clone, Debug)]
struct Previous {
    kind: String,
    id: Option<String>,
    photo: Option<Photo>,
}

enum Preference {
    Builtin(String),
    Photo(Photo),
}

struct PhotosEnv {
    data: BTreeMap<String, String>,
    events: Vec<(String, Option<String>)>,
    user: String,
    authorized: bool,
    fit: bool,
    preview_id: String,
    photo_urls: BTreeMap<String, String>,
    elements: BTreeMap<String, Element>,
    lb_fit: String,
    lb_position: String,
    lb_url: String,
    lb_path: String,
    lb_name: String,
}

fn wallpaper_label(id: &str) -> &'static str {
    match id {
        "default" => "Default",
        "mountains" => "Mountains",
        "clean" => "Clean",
        "ocean" => "Ocean",
        "forest" => "Forest",
        "sunset" => "Sunset",
        "night" => "Night Sky",
        "aurora" => "Aurora",
        "retro" => "Retro",
        "paper" => "Paper",
        "desert" => "Desert",
        "sakura" => "Sakura",
        "mint" => "Mint",
        "graphite" => "Graphite",
        "nebula" => "Nebula",
        "coral" => "Coral",
        _ => "Default",
    }
}

fn find_wallpaper(id: &str) -> &'static str {
    if WALLPAPER_IDS.contains(&id) {
        WALLPAPER_IDS
            .iter()
            .find(|item| **item == id)
            .copied()
            .unwrap_or("default")
    } else {
        "default"
    }
}

impl PhotosEnv {
    fn new(data: BTreeMap<String, String>, user: &str, authorized: bool) -> Self {
        let mut elements = BTreeMap::new();
        for id in ELEMENT_IDS {
            elements.insert(id.to_string(), Element::default());
        }
        let mut env = Self {
            data,
            events: Vec::new(),
            user: user.to_string(),
            authorized,
            fit: false,
            preview_id: "default".to_string(),
            photo_urls: BTreeMap::new(),
            elements,
            lb_fit: "cover".to_string(),
            lb_position: "center".to_string(),
            lb_url: String::new(),
            lb_path: String::new(),
            lb_name: String::new(),
        };
        env.init();
        env
    }

    fn init(&mut self) {
        self.restore_for_user();
        let stored = self.stored_wallpaper();
        self.preview_id = if stored == "photo" {
            "default".to_string()
        } else {
            stored
        };
        self.update_preview();
        self.undo_visible(self.read_previous().is_some());
        self.restore_photo();
        let label = wallpaper_label(self.find_preview());
        self.set_status("photosWallpaperStatus", &format!("Previewing {label}."));
    }

    fn find_preview(&self) -> &'static str {
        find_wallpaper(&self.preview_id)
    }

    fn data_get(&self, key: &str) -> Option<&String> {
        self.data.get(key)
    }

    fn data_get_string(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    fn stored_wallpaper(&self) -> String {
        match self.data.get("gb-wallpaper") {
            Some(value) if !value.is_empty() => value.clone(),
            _ => "default".to_string(),
        }
    }

    fn current(&self) -> String {
        self.stored_wallpaper()
    }

    fn photo_key(&self) -> String {
        format!("gb-wallpaper-photo:{}", self.user)
    }

    fn user_key(&self) -> String {
        format!("gb-photos-wallpaper:{}", self.user)
    }

    fn read_photo(&self) -> Option<Photo> {
        let raw = self.data.get(&self.photo_key())?;
        let value: Value = serde_json::from_str(raw).ok()?;
        let path = value.get("path")?.as_str()?.to_string();
        if path.is_empty() {
            return None;
        }
        Some(Photo {
            name: value
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&path)
                .to_string(),
            fit: value
                .get("fit")
                .and_then(Value::as_str)
                .unwrap_or("cover")
                .to_string(),
            position: value
                .get("position")
                .and_then(Value::as_str)
                .unwrap_or("center")
                .to_string(),
            path,
        })
    }

    fn remember_previous(&mut self, previous: &Preference) {
        let value = match previous {
            Preference::Builtin(id) => json!({
                "kind": "builtin",
                "id": id,
                "owner": self.user.clone(),
            }),
            Preference::Photo(photo) => json!({
                "kind": "photo",
                "photo": {
                    "path": photo.path.clone(),
                    "name": photo.name.clone(),
                    "fit": photo.fit.clone(),
                    "position": photo.position.clone(),
                },
                "owner": self.user.clone(),
            }),
        };
        self.data
            .insert("gb-wallpaper-previous".to_string(), value.to_string());
    }

    fn read_previous(&self) -> Option<Previous> {
        let raw = self.data.get("gb-wallpaper-previous")?;
        let value: Value = serde_json::from_str(raw).ok()?;
        if !value.is_object() {
            return None;
        }
        if let Some(owner) = value.get("owner").and_then(Value::as_str) {
            if !owner.is_empty() && owner != self.user {
                return None;
            }
        }
        let kind = value.get("kind").and_then(Value::as_str)?.to_string();
        let id = value
            .get("id")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let photo = if kind == "photo" {
            value.get("photo").and_then(|item| {
                let path = item.get("path")?.as_str()?.to_string();
                if path.is_empty() {
                    return None;
                }
                Some(Photo {
                    name: item
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or(&path)
                        .to_string(),
                    fit: item
                        .get("fit")
                        .and_then(Value::as_str)
                        .unwrap_or("cover")
                        .to_string(),
                    position: item
                        .get("position")
                        .and_then(Value::as_str)
                        .unwrap_or("center")
                        .to_string(),
                    path,
                })
            })
        } else {
            None
        };
        Some(Previous { kind, id, photo })
    }

    fn clear_previous(&mut self) {
        self.data.remove("gb-wallpaper-previous");
    }

    fn current_preference(&self) -> Preference {
        match self.read_photo() {
            Some(photo) => Preference::Photo(photo),
            None => {
                let stored = self.stored_wallpaper();
                Preference::Builtin(if stored == "photo" {
                    "default".to_string()
                } else {
                    stored
                })
            }
        }
    }

    fn undo_visible(&mut self, visible: bool) {
        for id in ["photosWallpaperUndo", "photosLbUndo"] {
            if let Some(element) = self.elements.get_mut(id) {
                element.hidden = !visible;
            }
        }
    }

    fn clear_photo_paint(&mut self) {
        if let Some(body) = self.elements.get_mut("body") {
            for key in [
                "backgroundImage",
                "backgroundSize",
                "backgroundPosition",
                "backgroundRepeat",
            ] {
                body.style.insert(key.to_string(), String::new());
            }
        }
    }

    fn paint_photo(&mut self, url: &str, fit: &str, position: &str) {
        if let Some(body) = self.elements.get_mut("body") {
            body.style
                .insert("backgroundImage".to_string(), format!("url(\"{url}\")"));
            body.style
                .insert("backgroundSize".to_string(), fit.to_string());
            body.style
                .insert("backgroundPosition".to_string(), position.to_string());
            body.style
                .insert("backgroundRepeat".to_string(), "no-repeat".to_string());
            body.attrs
                .insert("data-wallpaper".to_string(), "photo".to_string());
        }
    }

    fn set_status(&mut self, id: &str, message: &str) {
        if let Some(element) = self.elements.get_mut(id) {
            element.text = message.to_string();
        }
    }

    fn apply_wallpaper(&mut self, id: &str, quiet: bool, skip_previous: bool) -> bool {
        if !WALLPAPER_IDS.contains(&id) || !self.authorized {
            return false;
        }
        let item = find_wallpaper(id);
        let previous = self.current_preference();
        let user_key = self.user_key();
        let photo_key = self.photo_key();
        self.data.insert("gb-wallpaper".to_string(), item.to_string());
        self.data
            .insert("gb-wallpaper-owner".to_string(), self.user.clone());
        self.data.insert(user_key, item.to_string());
        self.data.remove(&photo_key);
        if !skip_previous {
            self.remember_previous(&previous);
        }
        if !(quiet || skip_previous) {
            self.undo_visible(true);
        }
        self.clear_photo_paint();
        if let Some(body) = self.elements.get_mut("body") {
            body.attrs
                .insert("data-wallpaper".to_string(), item.to_string());
        }
        self.events
            .push(("gb-wallpaper-changed".to_string(), Some(item.to_string())));
        self.preview_id = item.to_string();
        let label = wallpaper_label(item);
        let message = if item == "default" {
            "Background reset to Default.".to_string()
        } else {
            format!("Background set to {label}.")
        };
        self.set_status("photosWallpaperStatus", &message);
        true
    }

    fn apply(&mut self, id: &str) -> bool {
        self.apply_wallpaper(id, false, false)
    }

    fn write_photo_preference(&mut self, stored: &Photo) -> bool {
        let value = json!({
            "path": stored.path.clone(),
            "name": stored.name.clone(),
            "fit": stored.fit.clone(),
            "position": stored.position.clone(),
            "updated_at": "2026-01-01T00:00:00.000Z",
        });
        let photo_key = self.photo_key();
        let user_key = self.user_key();
        self.data.insert(photo_key, value.to_string());
        self.data.insert("gb-wallpaper".to_string(), "photo".to_string());
        self.data
            .insert("gb-wallpaper-owner".to_string(), self.user.clone());
        self.data.insert(user_key, "photo".to_string());
        true
    }

    fn commit_photo(
        &mut self,
        photo: &Photo,
        url_override: Option<&str>,
        quiet: bool,
        skip_previous: bool,
    ) -> bool {
        if photo.path.is_empty() || !self.authorized {
            return false;
        }
        let previous = self.current_preference();
        let stored = Photo {
            path: photo.path.clone(),
            name: if photo.name.is_empty() {
                photo.path.clone()
            } else {
                photo.name.clone()
            },
            fit: if photo.fit == "contain" {
                "contain".to_string()
            } else {
                "cover".to_string()
            },
            position: if photo.position.is_empty() {
                "center".to_string()
            } else {
                photo.position.clone()
            },
        };
        if !self.write_photo_preference(&stored) {
            return false;
        }
        if !skip_previous {
            self.remember_previous(&previous);
        }
        let url = url_override
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| self.photo_urls.get(&stored.path).cloned())
            .or_else(|| {
                if stored.path.is_empty() {
                    None
                } else {
                    Some(format!("blob:{}", stored.path))
                }
            });
        if let Some(url) = url {
            self.photo_urls.insert(stored.path.clone(), url.clone());
            self.paint_photo(&url, &stored.fit, &stored.position);
        }
        self.events
            .push(("gb-wallpaper-changed".to_string(), Some("photo".to_string())));
        if !(quiet || skip_previous) {
            self.undo_visible(true);
        }
        if !quiet {
            self.set_status(
                "photosWallpaperStatus",
                "Your photo is now the desktop background.",
            );
        }
        true
    }

    fn set_photo(&mut self, path: &str, name: &str, url: &str, fit: &str, position: &str) -> bool {
        if url.is_empty() {
            return false;
        }
        let photo = Photo {
            path: path.to_string(),
            name: name.to_string(),
            fit: fit.to_string(),
            position: position.to_string(),
        };
        self.commit_photo(&photo, Some(url), false, false)
    }

    fn undo_last(&mut self) -> bool {
        if !self.authorized {
            return false;
        }
        let Some(previous) = self.read_previous() else {
            return false;
        };
        self.clear_previous();
        let ok = if previous.kind == "photo" {
            match previous.photo {
                Some(photo) => self.commit_photo(&photo, None, true, true),
                None => self.apply_wallpaper("default", true, true),
            }
        } else {
            let target = previous
                .id
                .as_deref()
                .filter(|value| !value.is_empty())
                .unwrap_or("default");
            self.apply_wallpaper(target, true, true)
        };
        if ok {
            self.undo_visible(false);
            self.set_status(
                "photosWallpaperStatus",
                "The previous background was restored.",
            );
        }
        ok
    }

    fn restore_for_user(&mut self) {
        if !self.authorized {
            return;
        }
        let owner = self.data.get("gb-wallpaper-owner").cloned();
        let mine = self.data.get(&self.user_key()).cloned();
        let Some(mine) = mine.filter(|value| !value.is_empty()) else {
            let other_owner = owner
                .as_deref()
                .map(|value| !value.is_empty() && value != self.user)
                .unwrap_or(false);
            if other_owner {
                self.apply_wallpaper("default", true, true);
            }
            return;
        };
        if owner.as_deref() == Some(self.user.as_str()) && self.stored_wallpaper() == mine {
            return;
        }
        let photo = if mine == "photo" {
            self.read_photo()
        } else {
            None
        };
        let restored = if let Some(photo) = photo {
            self.commit_photo(&photo, None, true, true)
        } else {
            let target = if mine == "photo" {
                "default".to_string()
            } else {
                mine.clone()
            };
            self.apply_wallpaper(&target, true, true)
        };
        if restored {
            let other_owner = owner
                .as_deref()
                .map(|value| !value.is_empty() && value != self.user)
                .unwrap_or(false);
            if other_owner && mine != "photo" {
                let label = wallpaper_label(find_wallpaper(&mine));
                self.set_status(
                    "photosWallpaperStatus",
                    &format!("Restored your saved background: {label}."),
                );
            }
        }
    }

    fn restore_photo(&mut self) {
        let Some(photo) = self.read_photo() else {
            return;
        };
        if !self.authorized {
            return;
        }
        let url = format!("blob:{}", photo.path);
        self.photo_urls.insert(photo.path.clone(), url.clone());
        self.paint_photo(&url, &photo.fit, &photo.position);
    }

    fn update_preview(&mut self) {
        let item = self.find_preview();
        let fit = self.fit;
        if let Some(canvas) = self.elements.get_mut("photosWallpaperCanvas") {
            canvas
                .style
                .insert("background".to_string(), format!("css-{item}"));
            canvas.style.insert(
                "backgroundSize".to_string(),
                if fit { "contain" } else { "cover" }.to_string(),
            );
            canvas
                .style
                .insert("backgroundPosition".to_string(), "center".to_string());
            canvas
                .style
                .insert("backgroundRepeat".to_string(), "no-repeat".to_string());
            canvas.attrs.insert(
                "data-fit".to_string(),
                if fit { "true" } else { "false" }.to_string(),
            );
        }
        let label = wallpaper_label(item);
        if let Some(name) = self.elements.get_mut("photosWallpaperName") {
            name.text = label.to_string();
        }
        if let Some(crop) = self.elements.get_mut("photosWallpaperCrop") {
            crop.attrs.insert(
                "aria-pressed".to_string(),
                if fit { "false" } else { "true" }.to_string(),
            );
        }
        if let Some(fit_btn) = self.elements.get_mut("photosWallpaperFit") {
            fit_btn.attrs.insert(
                "aria-pressed".to_string(),
                if fit { "true" } else { "false" }.to_string(),
            );
        }
    }

    fn preview(&mut self, id: &str) {
        self.preview_id = find_wallpaper(id).to_string();
        self.update_preview();
        let label = wallpaper_label(self.find_preview());
        self.set_status("photosWallpaperStatus", &format!("Previewing {label}."));
    }

    fn apply_lb_preview(&mut self) {
        let fit_value = self.lb_fit.clone();
        let position_value = self.lb_position.clone();
        if let Some(img) = self.elements.get_mut("photosLbImg") {
            img.style
                .insert("objectFit".to_string(), fit_value.clone());
            img.style
                .insert("objectPosition".to_string(), position_value.clone());
        }
        if let Some(fit) = self.elements.get_mut("photosLbFit") {
            fit.attrs.insert(
                "aria-pressed".to_string(),
                if fit_value == "contain" { "true" } else { "false" }.to_string(),
            );
        }
        if let Some(fill) = self.elements.get_mut("photosLbFill") {
            fill.attrs.insert(
                "aria-pressed".to_string(),
                if fit_value == "cover" { "true" } else { "false" }.to_string(),
            );
        }
        if let Some(pos) = self.elements.get_mut("photosLbPosition") {
            pos.value = position_value;
        }
    }

    fn lightbox_open(&mut self, path: &str, name: &str) {
        if let Some(lightbox) = self.elements.get_mut("photosLightbox") {
            lightbox
                .style
                .insert("display".to_string(), "flex".to_string());
            lightbox
                .attrs
                .insert("aria-hidden".to_string(), "false".to_string());
        }
        if let Some(img) = self.elements.get_mut("photosLbImg") {
            img.attrs.remove("src");
        }
        self.lb_url.clear();
        self.lb_path = path.to_string();
        self.lb_name = if name.is_empty() {
            path.to_string()
        } else {
            name.to_string()
        };
        self.lb_fit = "cover".to_string();
        self.lb_position = "center".to_string();
        self.set_status(
            "photosLbStatus",
            "Preview only. The desktop stays unchanged until you choose Set as background.",
        );
        let url = format!("blob:{path}");
        self.lb_url = url.clone();
        let lb_name = self.lb_name.clone();
        if let Some(img) = self.elements.get_mut("photosLbImg") {
            img.attrs.insert("src".to_string(), url);
            img.attrs.insert("alt".to_string(), lb_name);
        }
        self.apply_lb_preview();
    }

    fn lightbox_apply_background(&mut self) {
        if self.lb_url.is_empty() {
            return;
        }
        let path = self.lb_path.clone();
        let name = self.lb_name.clone();
        let url = self.lb_url.clone();
        let fit = self.lb_fit.clone();
        let position = self.lb_position.clone();
        let ok = self.set_photo(&path, &name, &url, &fit, &position);
        if !ok {
            self.set_status(
                "photosLbStatus",
                "Could not save the background preference. The previous background is unchanged.",
            );
            return;
        }
        self.set_status(
            "photosLbStatus",
            "Background applied. The source image was not changed.",
        );
        if let Some(undo) = self.elements.get_mut("photosLbUndo") {
            undo.hidden = false;
        }
    }

    fn click(&mut self, id: &str) {
        match id {
            "photosLbFit" => {
                self.lb_fit = "contain".to_string();
                self.apply_lb_preview();
            }
            "photosLbFill" => {
                self.lb_fit = "cover".to_string();
                self.apply_lb_preview();
            }
            "photosLbApply" => self.lightbox_apply_background(),
            "photosLbUndo" => {
                if self.undo_last() {
                    self.set_status(
                        "photosLbStatus",
                        "The previous background was restored.",
                    );
                }
            }
            "photosWallpaperFit" => {
                self.fit = true;
                self.update_preview();
            }
            "photosWallpaperCrop" => {
                self.fit = false;
                self.update_preview();
            }
            "photosWallpaperSet" => {
                let id = self.preview_id.clone();
                let _ = self.apply_wallpaper(&id, false, false);
            }
            "photosWallpaperReset" => {
                let _ = self.apply_wallpaper("default", false, false);
            }
            "photosWallpaperUndo" => {
                let _ = self.undo_last();
            }
            _ => {}
        }
    }

    fn set_value(&mut self, id: &str, value: &str) {
        if let Some(element) = self.elements.get_mut(id) {
            element.value = value.to_string();
        }
    }

    fn dispatch_change(&mut self, id: &str) {
        if id != "photosLbPosition" {
            return;
        }
        let value = self
            .elements
            .get("photosLbPosition")
            .map(|element| element.value.clone())
            .unwrap_or_default();
        self.lb_position = if value.is_empty() {
            "center".to_string()
        } else {
            value
        };
        self.apply_lb_preview();
    }

    fn style(&self, id: &str, key: &str) -> String {
        self.elements
            .get(id)
            .and_then(|element| element.style.get(key))
            .cloned()
            .unwrap_or_default()
    }

    fn attr(&self, id: &str, key: &str) -> String {
        self.elements
            .get(id)
            .and_then(|element| element.attrs.get(key))
            .cloned()
            .unwrap_or_default()
    }

    fn text(&self, id: &str) -> String {
        self.elements
            .get(id)
            .map(|element| element.text.clone())
            .unwrap_or_default()
    }

    fn hidden(&self, id: &str) -> bool {
        self.elements
            .get(id)
            .map(|element| element.hidden)
            .unwrap_or(false)
    }
}

fn apply_photo_via_lightbox(env: &mut PhotosEnv) -> Result<(), String> {
    env.lightbox_open("drive/a.jpg", "a.jpg");
    env.click("photosLbFit");
    env.click("photosLbApply");
    let raw = env
        .data_get("gb-wallpaper-photo:user-a")
        .ok_or_else(|| "photo preference was not stored".to_string())?;
    let applied: Value = serde_json::from_str(raw)
        .map_err(|error| format!("photo preference JSON: {error}"))?;
    ensure(
        applied.get("path").and_then(Value::as_str) == Some("drive/a.jpg"),
        "the source path is stored, not rewritten",
    )?;
    Ok(())
}

fn wallpaper_event_seen(env: &PhotosEnv, name: &str) -> bool {
    env.events
        .iter()
        .any(|event| event.0 == "gb-wallpaper-changed" && event.1.as_deref() == Some(name))
}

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
