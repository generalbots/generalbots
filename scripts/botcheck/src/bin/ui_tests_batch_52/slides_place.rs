use super::slides_catalog::{catalog_item, FetchCall, Item, Toast};
use super::slides_model::SlidesHub;
use serde_json::json;
use std::collections::BTreeMap;

impl SlidesHub {
    fn place(
        &mut self,
        item: &Item,
        options: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        if item.kind == "video" {
            return self.place_video(item, options);
        }
        let mut src = options.get("src").cloned().unwrap_or_default();
        let drive_path = options.get("drivePath").cloned().unwrap_or_default();
        if !drive_path.is_empty() && src.is_empty() {
            let resolved = self.resolve_drive_call(&drive_path);
            match resolved {
                Some(url) => src = url,
                None => return Err("<slides-insert-drive-link-failed>".to_string()),
            }
        }
        self.next_uid += 1;
        let deck = self.deck.clone();
        let payload = json!({
            "presentation_id": deck,
            "slide_index": 0,
            "slide_id": "0",
            "element_id": format!("<uid{}>", self.next_uid),
            "element_type": if item.kind == "image" { "image" } else { item.kind },
            "x": 0,
            "y": 0,
            "width": item.width,
            "height": item.height,
            "rotation": 0,
            "src": src,
            "alt": options.get("alt").cloned().unwrap_or_default(),
            "fit": options.get("fit").cloned().unwrap_or_else(|| "contain".to_string()),
        });
        self.fetch_calls.push(FetchCall {
            url: "/api/slides/element/add".to_string(),
            body: payload,
        });
        Ok(())
    }

    fn place_video(
        &mut self,
        item: &Item,
        options: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let mut src = options.get("src").cloned().unwrap_or_default();
        let drive_path = options.get("drivePath").cloned().unwrap_or_default();
        if src.is_empty() && !drive_path.is_empty() {
            match self.resolve_drive_call(&drive_path) {
                Some(url) => src = url,
                None => return Err("<slides-insert-video-unsupported>".to_string()),
            }
        }
        if !Self::supported_video(&src) {
            return Err("<slides-insert-video-unsupported>".to_string());
        }
        self.next_uid += 1;
        let deck = self.deck.clone();
        let payload = json!({
            "presentation_id": deck,
            "slide_index": 0,
            "media": {
                "id": format!("<uid{}>", self.next_uid),
                "media_type": "video",
                "mime": Self::video_mime(&src),
                "src": src,
                "poster": null,
                "autoplay": false,
                "loop_playback": false,
                "muted": false,
                "controls": true,
                "start_time": null,
                "end_time": null,
                "volume": null,
                "x": 0,
                "y": 0,
                "width": item.width,
                "height": item.height,
            },
        });
        self.fetch_calls.push(FetchCall {
            url: "/api/slides/media".to_string(),
            body: payload,
        });
        Ok(())
    }

    pub(super) fn place_by_id(
        &mut self,
        item_id: &str,
        options: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let item = catalog_item(item_id).ok_or_else(|| "missing item".to_string())?;
        self.place(&item, options)
    }

    fn remember(&mut self, id: &str) {
        self.recent.retain(|item| item != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(12);
    }

    pub(super) fn do_insert(&mut self) {
        let item = match self.current_item() {
            Some(item) => item,
            None => {
                self.status = "<slides-insert-status-ready>".to_string();
                return;
            }
        };
        if !self.sync_insert_state(&item) {
            self.status = "<slides-insert-status-ready>".to_string();
            return;
        }
        let options = self.option_values(&item);
        if item.kind == "video" && !Self::supported_video(&options.get("src").cloned().unwrap_or_default()) {
            self.status = "<slides-insert-video-unsupported>".to_string();
            return;
        }
        self.insert_disabled = true;
        self.status = "<slides-insert-inserting>".to_string();
        match self.place(&item, &options) {
            Ok(()) => {
                self.remember(&item.id);
                self.close();
                self.toasts.push(Toast {
                    kind: "success".to_string(),
                });
            }
            Err(_) => {
                self.insert_disabled = false;
                self.status = "<slides-insert-status-failed>".to_string();
            }
        }
    }
}

pub(super) fn option_map(src: Option<&str>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Some(src) = src {
        map.insert("src".to_string(), src.to_string());
    }
    map
}
