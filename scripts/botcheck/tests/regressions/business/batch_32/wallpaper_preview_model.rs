use crate::batch_32::common::{ensure, read_suite};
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
}

#[path = "wallpaper_preview_model/part2.rs"]
mod part2;

#[path = "wallpaper_preview_model/part3.rs"]
mod part3;

pub use self::part3::*;
