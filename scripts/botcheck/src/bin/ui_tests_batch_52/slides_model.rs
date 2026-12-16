use super::slides_catalog::{catalog_item, Cache, FetchCall, Item, Toast};
use serde_json::json;
use std::collections::BTreeMap;

pub(super) struct SlidesHub {
    pub(super) selected_id: Option<String>,
    pub(super) option_cache: Option<Cache>,
    pub(super) media_generation: u64,
    pub(super) media_source_choice: String,
    pub(super) fields: BTreeMap<String, String>,
    pub(super) insert_disabled: bool,
    pub(super) preview_image: Option<String>,
    pub(super) preview_video: Option<String>,
    pub(super) preview_caption: Option<String>,
    pub(super) status: String,
    pub(super) dialog_open: bool,
    pub(super) toasts: Vec<Toast>,
    pub(super) recent: Vec<String>,
    pub(super) deck: String,
    pub(super) fetch_calls: Vec<FetchCall>,
    pub(super) share_link_ok: bool,
    pub(super) share_link_url: String,
    pub(super) next_uid: usize,
}

impl SlidesHub {
    pub(super) fn new() -> Self {
        Self {
            selected_id: None,
            option_cache: None,
            media_generation: 0,
            media_source_choice: String::new(),
            fields: BTreeMap::new(),
            insert_disabled: true,
            preview_image: None,
            preview_video: None,
            preview_caption: None,
            status: String::new(),
            dialog_open: false,
            toasts: Vec::new(),
            recent: Vec::new(),
            deck: "<deck>".to_string(),
            fetch_calls: Vec::new(),
            share_link_ok: true,
            share_link_url: "/link/B.png".to_string(),
            next_uid: 0,
        }
    }

    pub(super) fn set_deck(&mut self, deck: &str) {
        self.deck = deck.to_string();
    }

    pub(super) fn set_share_link_ok(&mut self, ok: bool) {
        self.share_link_ok = ok;
    }

    pub(super) fn set_share_link_url(&mut self, url: &str) {
        self.share_link_url = url.to_string();
    }

    pub(super) fn clear_calls(&mut self) {
        self.fetch_calls.clear();
    }

    pub(super) fn calls_to(&self, path: &str) -> Vec<&FetchCall> {
        self.fetch_calls.iter().filter(|call| call.url == path).collect()
    }

    pub(super) fn last_call(&self, path: &str) -> Option<&FetchCall> {
        self.fetch_calls.iter().rev().find(|call| call.url == path)
    }

    pub(super) fn open(&mut self) {
        if self.dialog_open {
            return;
        }
        self.selected_id = None;
        self.option_cache = None;
        self.media_generation += 1;
        self.media_source_choice.clear();
        self.dialog_open = true;
        self.preview_image = None;
        self.preview_video = None;
        self.preview_caption = None;
        self.status = "<slides-insert-status-ready>".to_string();
    }

    pub(super) fn close(&mut self) {
        self.dialog_open = false;
        self.option_cache = None;
        self.media_generation += 1;
        self.media_source_choice.clear();
    }

    pub(super) fn select(&mut self, id: &str) {
        let item = match catalog_item(id) {
            Some(item) => item,
            None => return,
        };
        self.reset_media();
        self.selected_id = Some(id.to_string());
        self.media_source_choice = item.media_source.to_string();
        self.fields = item
            .fields
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect();
        self.preview_image = None;
        self.preview_video = None;
        self.preview_caption = None;
        self.render_preview(&item);
        self.sync_insert_state(&item);
    }

    fn reset_media(&mut self) {
        self.option_cache = None;
        self.media_generation += 1;
        self.media_source_choice.clear();
        self.preview_image = None;
        self.preview_video = None;
        self.preview_caption = None;
        self.insert_disabled = true;
    }

    pub(super) fn current_item(&self) -> Option<Item> {
        self.selected_id.as_deref().and_then(catalog_item)
    }

    pub(super) fn field_value(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }

    pub(super) fn option_cache_none(&self) -> bool {
        self.option_cache.is_none()
    }

    pub(super) fn option_cache_source(&self) -> Option<&str> {
        self.option_cache.as_ref().map(Cache::source)
    }

    pub(super) fn item_field_names(&self) -> Vec<String> {
        self.current_item()
            .map(|item| item.fields.iter().map(|(name, _)| (*name).to_string()).collect())
            .unwrap_or_default()
    }

    pub(super) fn first_label_key(&self) -> Option<&'static str> {
        self.current_item().map(|item| item.first_label_key)
    }

    pub(super) fn option_value(&self, name: &str) -> String {
        self.fields.get(name).cloned().unwrap_or_default()
    }

    fn active_source(&self, item: &Item) -> String {
        if !self.media_source_choice.is_empty() {
            self.media_source_choice.clone()
        } else {
            item.media_source.to_string()
        }
    }

    fn clear_other_sources(&mut self, keep: &str) {
        let names: &[&str] = match keep {
            "url" => &["drivePath", "file"],
            "drive" => &["url", "file"],
            "file" => &["url", "drivePath"],
            _ => &[],
        };
        for name in names {
            if let Some(field) = self.fields.get_mut(*name) {
                field.clear();
            }
        }
    }

    pub(super) fn stage_source(&mut self, source: &str, src: &str) {
        self.media_generation += 1;
        self.media_source_choice = source.to_string();
        self.option_cache = if src.is_empty() {
            None
        } else {
            Some(Cache {
                source: source.to_string(),
                src: src.to_string(),
            })
        };
        self.clear_other_sources(source);
    }

    fn staged_src(&self, item: &Item) -> String {
        let source = self.active_source(item);
        if source == "url" {
            return self.option_value("url");
        }
        if source == "drive" || source == "file" {
            return match &self.option_cache {
                Some(cache) if cache.source == source => cache.src.clone(),
                _ => String::new(),
            };
        }
        match &self.option_cache {
            Some(cache) if !cache.src.is_empty() => cache.src.clone(),
            _ => self.option_value("url"),
        }
    }

    pub(super) fn supported_video(src: &str) -> bool {
        let trimmed = src.trim();
        let clean = trimmed
            .split(|ch| ch == '?' || ch == '#')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        [".mp4", ".m4v", ".webm", ".mov", ".ogv"]
            .iter()
            .any(|ext| clean.ends_with(ext))
    }

    pub(super) fn video_mime(src: &str) -> &'static str {
        let clean = src
            .split(|ch| ch == '?' || ch == '#')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if clean.ends_with(".webm") {
            "video/webm"
        } else if clean.ends_with(".ogv") {
            "video/ogg"
        } else if clean.ends_with(".m4v") {
            "video/x-m4v"
        } else if clean.ends_with(".mov") {
            "video/quicktime"
        } else {
            "video/mp4"
        }
    }

    pub(super) fn type_field(&mut self, name: &str, value: &str) {
        self.fields.insert(name.to_string(), value.to_string());
        let item = match self.current_item() {
            Some(item) => item,
            None => return,
        };
        if name == "drivePath" {
            self.stage_source("drive", "");
            self.render_preview(&item);
            self.sync_insert_state(&item);
            return;
        }
        if name == "url" || name == "src" {
            let current = self.option_value(name);
            self.stage_source("url", &current);
            self.render_preview(&item);
            self.sync_insert_state(&item);
            return;
        }
        self.sync_insert_state(&item);
    }

    pub(super) fn render_preview(&mut self, item: &Item) {
        self.preview_image = None;
        self.preview_video = None;
        self.preview_caption = None;
        let src = self.staged_src(item);
        if item.kind == "image" {
            if !src.is_empty() {
                self.preview_image = Some(src);
            }
        } else if item.kind == "video" {
            if !src.is_empty() && Self::supported_video(&src) {
                self.preview_video = Some(src);
            } else if !src.is_empty() {
                self.preview_caption = Some("<slides-insert-video-unsupported>".to_string());
            }
        }
    }

    fn is_selection_ready(&self, item: &Item) -> bool {
        let source = self.active_source(item);
        if source.is_empty() {
            return true;
        }
        if source == "url" {
            let src = self.option_value("url").trim().to_string();
            if src.is_empty() {
                return false;
            }
            return if item.kind == "video" {
                Self::supported_video(&src)
            } else {
                true
            };
        }
        if source == "drive" {
            return !self.option_value("drivePath").trim().is_empty()
                || !self.staged_src(item).is_empty();
        }
        if source == "file" {
            return !self.staged_src(item).is_empty();
        }
        true
    }

    pub(super) fn sync_insert_state(&mut self, item: &Item) -> bool {
        let ready = self.is_selection_ready(item);
        self.insert_disabled = !ready;
        ready
    }

    pub(super) fn option_values(&self, item: &Item) -> BTreeMap<String, String> {
        let mut values: BTreeMap<String, String> = self.fields.clone();
        let source = self.active_source(item);
        let cache = self.option_cache.as_ref();
        if source.is_empty() {
            if let Some(cache) = cache {
                values.insert("source".to_string(), cache.source.clone());
                values.insert("src".to_string(), cache.src.clone());
            }
            return values;
        }
        values.remove("url");
        values.remove("drivePath");
        values.remove("file");
        if source == "url" {
            let typed = self.option_value("url");
            if !typed.trim().is_empty() {
                values.insert("src".to_string(), typed);
            }
        } else if let Some(cache) = cache {
            if cache.source == source && !cache.src.is_empty() {
                values.insert("src".to_string(), cache.src.clone());
            }
        }
        if source == "drive" {
            let drive_path = self.option_value("drivePath");
            if !drive_path.trim().is_empty() {
                values.insert("drivePath".to_string(), drive_path);
            }
        }
        values
    }

    pub(super) fn source_keys(values: &BTreeMap<String, String>) -> String {
        let mut keys: Vec<&str> = values
            .keys()
            .map(String::as_str)
            .filter(|key| matches!(*key, "src" | "url" | "drivePath" | "file"))
            .collect();
        keys.sort();
        keys.join(",")
    }

    pub(super) fn option_values_selected(&self) -> BTreeMap<String, String> {
        match self.current_item() {
            Some(item) => self.option_values(&item),
            None => BTreeMap::new(),
        }
    }

    pub(super) fn source_keys_selected(&self) -> String {
        Self::source_keys(&self.option_values_selected())
    }

    pub(super) fn resolve_url_path(&self, url: &str) -> String {
        if url.starts_with("http://") || url.starts_with("https://") {
            url.to_string()
        } else {
            format!("http://localhost{url}")
        }
    }

    pub(super) fn resolve_drive_call(&mut self, path: &str) -> Option<String> {
        self.fetch_calls.push(FetchCall {
            url: "/api/files/share-link".to_string(),
            body: json!({ "bucket": "", "path": path, "scope": "user" }),
        });
        if !self.share_link_ok {
            return None;
        }
        Some(self.resolve_url_path(&self.share_link_url.clone()))
    }

}
