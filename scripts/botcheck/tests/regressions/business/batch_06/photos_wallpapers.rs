use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use super::common::{translate, MemoryStorage};

const WALLPAPER_IDS: [&str; 16] = [
    "default", "mountains", "clean", "ocean", "forest", "sunset", "night", "aurora",
    "retro", "paper", "desert", "sakura", "mint", "graphite", "nebula", "coral",
];

#[derive(Clone, Debug)]
struct PhotoPref {
    path: String,
    name: String,
    fit: String,
    position: String,
}

#[derive(Clone, Debug)]
enum Preference {
    Builtin(String),
    Photo(PhotoPref),
}

#[derive(Clone, Debug)]
struct GridTile {
    id: String,
    classes: HashSet<String>,
}

#[derive(Clone, Debug)]
pub struct BodyState {
    pub data_wallpaper: Option<String>,
    pub style: HashMap<String, String>,
}

impl BodyState {
    pub fn new() -> Self {
        Self { data_wallpaper: None, style: HashMap::new() }
    }

    pub fn background_image(&self) -> String {
        self.style.get("backgroundImage").cloned().unwrap_or_default()
    }
}

pub struct Wallpapers {
    pub storage: MemoryStorage,
    pub user_id: String,
    pub authorized: bool,
    pub preview_id: String,
    pub fit: bool,
    pub body: BodyState,
    pub status_text: String,
    pub status_error: bool,
    grid: Vec<GridTile>,
    pub canvas_data_fit: String,
    pub lb_undo_hidden: bool,
}

impl Wallpapers {
    pub fn boot(storage: MemoryStorage) -> Self {
        let mut app = Self {
            storage,
            user_id: "user-a".into(),
            authorized: true,
            preview_id: "default".into(),
            fit: false,
            body: BodyState::new(),
            status_text: String::new(),
            status_error: false,
            grid: Vec::new(),
            canvas_data_fit: "false".into(),
            lb_undo_hidden: true,
        };
        app.init();
        app
    }

    pub fn init(&mut self) {
        self.grid = WALLPAPER_IDS
            .iter()
            .map(|id| GridTile { id: (*id).to_string(), classes: HashSet::new() })
            .collect();
        self.restore_for_user();
        let stored = self.stored_wallpaper();
        self.preview_id = if stored == "photo" { "default".into() } else { stored };
        self.update_preview();
    }

    pub fn label(id: &str) -> String {
        match id {
            "default" => "Default".into(),
            "ocean" => "Ocean".into(),
            "forest" => "Forest".into(),
            "mountains" => "Mountains".into(),
            "night" => "Night Sky".into(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => other.to_string(),
                }
            }
        }
    }

    pub fn is_known(id: &str) -> bool {
        WALLPAPER_IDS.contains(&id)
    }

    pub fn photo_key(&self) -> String {
        format!("gb-wallpaper-photo:{}", self.user_id)
    }

    pub fn user_key(&self) -> String {
        format!("gb-photos-wallpaper:{}", self.user_id)
    }

    pub fn stored_wallpaper(&self) -> String {
        match self.storage.get("gb-wallpaper") {
            Some(value) if !value.is_empty() => value,
            _ => "default".into(),
        }
    }

    pub fn current(&self) -> String {
        self.stored_wallpaper()
    }

    pub fn set_status(&mut self, message: &str, is_error: bool) {
        self.status_text = message.to_string();
        self.status_error = is_error;
    }

    pub fn read_photo(&self) -> Option<PhotoPref> {
        let raw = self.storage.get(&self.photo_key())?;
        let parsed: Value = serde_json::from_str(&raw).ok()?;
        let path = parsed.get("path")?.as_str()?;
        if path.is_empty() {
            return None;
        }
        Some(PhotoPref {
            path: path.to_string(),
            name: parsed.get("name").and_then(Value::as_str).unwrap_or(path).to_string(),
            fit: parsed.get("fit").and_then(Value::as_str).unwrap_or("cover").to_string(),
            position: parsed.get("position").and_then(Value::as_str).unwrap_or("center").to_string(),
        })
    }

    pub fn current_preference(&self) -> Preference {
        if let Some(photo) = self.read_photo() {
            Preference::Photo(photo)
        } else {
            let stored = self.stored_wallpaper();
            Preference::Builtin(if stored == "photo" { "default".into() } else { stored })
        }
    }

    pub fn remember_previous(&mut self, previous: &Preference) {
        let value = match previous {
            Preference::Builtin(id) => json!({"kind": "builtin", "id": id, "owner": &self.user_id}),
            Preference::Photo(photo) => json!({
                "kind": "photo",
                "photo": {
                    "path": &photo.path, "name": &photo.name,
                    "fit": &photo.fit, "position": &photo.position
                },
                "owner": &self.user_id
            }),
        };
        let _ = self.storage.set("gb-wallpaper-previous", &value.to_string());
    }

    pub fn read_previous(&self) -> Option<Preference> {
        let raw = self.storage.get("gb-wallpaper-previous")?;
        let parsed: Value = serde_json::from_str(&raw).ok()?;
        if let Some(owner) = parsed.get("owner").and_then(Value::as_str) {
            if owner != self.user_id.as_str() {
                return None;
            }
        }
        match parsed.get("kind").and_then(Value::as_str) {
            Some("photo") => {
                let photo = parsed.get("photo")?;
                Some(Preference::Photo(PhotoPref {
                    path: photo.get("path")?.as_str()?.to_string(),
                    name: photo.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                    fit: photo.get("fit").and_then(Value::as_str).unwrap_or("cover").to_string(),
                    position: photo.get("position").and_then(Value::as_str).unwrap_or("center").to_string(),
                }))
            }
            _ => Some(Preference::Builtin(
                parsed.get("id").and_then(Value::as_str).unwrap_or("default").to_string(),
            )),
        }
    }

    pub fn clear_previous(&mut self) {
        self.storage.remove("gb-wallpaper-previous");
    }

    pub fn undo_visible(&mut self, visible: bool) {
        self.lb_undo_hidden = !visible;
    }

    pub fn clear_photo_paint(&mut self) {
        for key in ["backgroundImage", "backgroundSize", "backgroundPosition", "backgroundRepeat"] {
            self.body.style.insert(key.into(), String::new());
        }
    }

    pub fn write_builtin_preference(&mut self, id: &str) -> Result<(), String> {
        let owner = self.user_id.clone();
        let user_key = self.user_key();
        let photo_key = self.photo_key();
        self.storage.set("gb-wallpaper", id)?;
        self.storage.set("gb-wallpaper-owner", &owner)?;
        self.storage.set(&user_key, id)?;
        self.storage.remove(&photo_key);
        Ok(())
    }

    pub fn apply_wallpaper(&mut self, id: &str, quiet: bool, skip_previous: bool) -> bool {
        if !Self::is_known(id) || !self.authorized {
            return false;
        }
        let previous = self.current_preference();
        if self.write_builtin_preference(id).is_err() {
            if !quiet {
                self.set_status("Could not save the background preference on this device.", true);
            }
            return false;
        }
        if !skip_previous {
            self.remember_previous(&previous);
        }
        if !(quiet || skip_previous) {
            self.undo_visible(true);
        }
        self.clear_photo_paint();
        self.body.data_wallpaper = Some(id.to_string());
        self.preview_id = id.to_string();
        self.render_active();
        let message = if id == "default" {
            translate("photos-wallpaper-reset-done", "Background reset to Default.", &[])
        } else {
            let label = Self::label(id);
            translate(
                "photos-wallpaper-applied",
                "Background set to { $name }.",
                &[("name", label.as_str())],
            )
        };
        self.set_status(&message, false);
        true
    }

    pub fn write_photo_preference(&mut self, photo: &PhotoPref) -> Result<(), String> {
        let value = json!({
            "path": &photo.path, "name": &photo.name,
            "fit": &photo.fit, "position": &photo.position,
            "updated_at": "2026-12-16T00:00:00.000Z"
        });
        let photo_key = self.photo_key();
        let owner = self.user_id.clone();
        let user_key = self.user_key();
        self.storage.set(&photo_key, &value.to_string())?;
        self.storage.set("gb-wallpaper", "photo")?;
        self.storage.set("gb-wallpaper-owner", &owner)?;
        self.storage.set(&user_key, "photo")?;
        Ok(())
    }

    pub fn paint_photo(&mut self, url: &str, fit: &str, position: &str) {
        self.body.style.insert("backgroundImage".into(), format!("url(\"{url}\")"));
        self.body.style.insert("backgroundSize".into(), fit.to_string());
        self.body.style.insert("backgroundPosition".into(), position.to_string());
        self.body.style.insert("backgroundRepeat".into(), "no-repeat".into());
        self.body.data_wallpaper = Some("photo".into());
    }

    pub fn commit_photo(
        &mut self,
        path: &str,
        name: &str,
        url: &str,
        fit: &str,
        position: &str,
        quiet: bool,
        skip_previous: bool,
    ) -> bool {
        if path.is_empty() || !self.authorized {
            return false;
        }
        let previous = self.current_preference();
        let stored = PhotoPref {
            path: path.to_string(),
            name: if name.is_empty() { path.to_string() } else { name.to_string() },
            fit: if fit == "contain" { "contain".into() } else { "cover".into() },
            position: if position.is_empty() { "center".into() } else { position.to_string() },
        };
        if self.write_photo_preference(&stored).is_err() {
            if !quiet {
                self.set_status("Could not save the background preference on this device.", true);
            }
            return false;
        }
        if !skip_previous {
            self.remember_previous(&previous);
        }
        if !url.is_empty() {
            self.paint_photo(url, &stored.fit, &stored.position);
        }
        if !(quiet || skip_previous) {
            self.undo_visible(true);
        }
        if !quiet {
            self.set_status("Your photo is now the desktop background.", false);
        }
        true
    }

    pub fn set_photo(&mut self, path: &str, name: &str, url: &str, fit: &str, position: &str) -> bool {
        if url.is_empty() {
            return false;
        }
        self.commit_photo(path, name, url, fit, position, false, false)
    }

    pub fn undo_last(&mut self) -> bool {
        if !self.authorized {
            return false;
        }
        let Some(previous) = self.read_previous() else {
            return false;
        };
        self.clear_previous();
        let ok = match previous {
            Preference::Photo(photo) => self.commit_photo(
                &photo.path, &photo.name, "", &photo.fit, &photo.position, true, true,
            ),
            Preference::Builtin(id) => self.apply_wallpaper(&id, true, true),
        };
        if ok {
            self.undo_visible(false);
            self.set_status("The previous background was restored.", false);
        }
        ok
    }

    pub fn render_active(&mut self) {
        let current = self.stored_wallpaper();
        let preview_id = self.preview_id.clone();
        for tile in &mut self.grid {
            tile.classes.clear();
            if tile.id == preview_id {
                tile.classes.insert("is-preview".into());
            }
            if tile.id == current {
                tile.classes.insert("is-applied".into());
            }
        }
    }

    pub fn update_preview(&mut self) {
        self.canvas_data_fit = if self.fit { "true".into() } else { "false".into() };
        self.render_active();
    }

    pub fn preview(&mut self, id: &str) {
        self.preview_id = if Self::is_known(id) { id.to_string() } else { "default".into() };
        self.update_preview();
        let label = Self::label(&self.preview_id);
        let message = translate(
            "photos-wallpaper-selected",
            "Previewing { $name }.",
            &[("name", label.as_str())],
        );
        self.set_status(&message, false);
    }

    pub fn restore_for_user(&mut self) {
        if !self.authorized {
            return;
        }
        let scope = self.user_id.clone();
        let owner = self.storage.get("gb-wallpaper-owner");
        let mine = self.storage.get(&self.user_key());
        let Some(mine) = mine else {
            if owner.as_deref().map(|value| value != scope.as_str()).unwrap_or(false) {
                self.apply_wallpaper("default", true, true);
            }
            return;
        };
        if owner.as_deref() == Some(scope.as_str()) && self.stored_wallpaper() == mine {
            return;
        }
        if mine == "photo" {
            if let Some(photo) = self.read_photo() {
                self.commit_photo(&photo.path, &photo.name, "", &photo.fit, &photo.position, true, true);
            } else {
                self.apply_wallpaper("default", true, true);
            }
        } else {
            let id = if mine == "photo" { "default".to_string() } else { mine };
            self.apply_wallpaper(&id, true, true);
        }
    }

    pub fn tile_has_class(&self, id: &str, class: &str) -> bool {
        self.grid
            .iter()
            .find(|tile| tile.id == id)
            .map(|tile| tile.classes.contains(class))
            .unwrap_or(false)
    }
}

