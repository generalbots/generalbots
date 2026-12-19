use super::*;

impl PhotosEnv {
    pub(super) fn commit_photo(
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

    pub(super) fn set_photo(&mut self, path: &str, name: &str, url: &str, fit: &str, position: &str) -> bool {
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

    pub(super) fn undo_last(&mut self) -> bool {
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

    pub(super) fn restore_for_user(&mut self) {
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

    pub(super) fn restore_photo(&mut self) {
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

    pub(super) fn update_preview(&mut self) {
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

    pub(super) fn preview(&mut self, id: &str) {
        self.preview_id = find_wallpaper(id).to_string();
        self.update_preview();
        let label = wallpaper_label(self.find_preview());
        self.set_status("photosWallpaperStatus", &format!("Previewing {label}."));
    }

    pub(super) fn apply_lb_preview(&mut self) {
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

    pub(super) fn lightbox_open(&mut self, path: &str, name: &str) {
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

    pub(super) fn lightbox_apply_background(&mut self) {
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

    pub(super) fn click(&mut self, id: &str) {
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

    pub(super) fn set_value(&mut self, id: &str, value: &str) {
        if let Some(element) = self.elements.get_mut(id) {
            element.value = value.to_string();
        }
    }

    pub(super) fn dispatch_change(&mut self, id: &str) {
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

    pub(super) fn style(&self, id: &str, key: &str) -> String {
        self.elements
            .get(id)
            .and_then(|element| element.style.get(key))
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn attr(&self, id: &str, key: &str) -> String {
        self.elements
            .get(id)
            .and_then(|element| element.attrs.get(key))
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn text(&self, id: &str) -> String {
        self.elements
            .get(id)
            .map(|element| element.text.clone())
            .unwrap_or_default()
    }

    pub(super) fn hidden(&self, id: &str) -> bool {
        self.elements
            .get(id)
            .map(|element| element.hidden)
            .unwrap_or(false)
    }
}

pub(super) fn apply_photo_via_lightbox(env: &mut PhotosEnv) -> Result<(), String> {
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

pub(super) fn wallpaper_event_seen(env: &PhotosEnv, name: &str) -> bool {
    env.events
        .iter()
        .any(|event| event.0 == "gb-wallpaper-changed" && event.1.as_deref() == Some(name))
}
