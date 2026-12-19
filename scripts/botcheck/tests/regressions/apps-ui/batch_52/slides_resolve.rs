use super::slides_catalog::{Cache, FetchCall, PendingDrive, PendingRead};
use super::slides_model::SlidesHub;
use serde_json::json;

impl SlidesHub {
    pub(super) fn click_resolve_immediate(&mut self) {
        let item = match self.current_item() {
            Some(item) => item,
            None => return,
        };
        let path = self.option_value("drivePath");
        let resolved = self.resolve_drive_call(&path);
        match resolved {
            None => {
                self.status = "<slides-insert-drive-link-failed>".to_string();
            }
            Some(url) => {
                self.stage_source("drive", &url);
                self.render_preview(&item);
                self.sync_insert_state(&item);
                self.status = "<slides-insert-drive-attached>".to_string();
            }
        }
    }

    pub(super) fn begin_resolve_deferred(&mut self) -> Option<PendingDrive> {
        let item = self.current_item()?;
        let path = self.option_value("drivePath");
        self.fetch_calls.push(FetchCall {
            url: "/api/files/share-link".to_string(),
            body: json!({ "bucket": "", "path": path, "scope": "user" }),
        });
        Some(PendingDrive {
            generation: self.media_generation,
            item_id: item.id.to_string(),
        })
    }

    pub(super) fn release_resolve(&mut self, pending: &PendingDrive, ok: bool) {
        if pending.generation != self.media_generation || !self.dialog_open {
            return;
        }
        if self.selected_id.as_deref() != Some(pending.item_id.as_str()) {
            return;
        }
        if !ok {
            self.status = "<slides-insert-drive-link-failed>".to_string();
            return;
        }
        let item = match self.current_item() {
            Some(item) => item,
            None => return,
        };
        let url = self.resolve_url_path(&self.share_link_url.clone());
        self.stage_source("drive", &url);
        self.render_preview(&item);
        self.sync_insert_state(&item);
        self.status = "<slides-insert-drive-attached>".to_string();
    }

    pub(super) fn pick_file(&mut self, size: Option<usize>) -> Option<PendingRead> {
        let item = match self.current_item() {
            Some(item) => item,
            None => return None,
        };
        match size {
            None => {
                self.stage_source("file", "");
                self.render_preview(&item);
                self.sync_insert_state(&item);
                None
            }
            Some(bytes) => {
                self.stage_source("file", "");
                if bytes > 1024 * 1024 {
                    self.status = "<slides-insert-file-too-large>".to_string();
                    if let Some(field) = self.fields.get_mut("file") {
                        field.clear();
                    }
                    self.render_preview(&item);
                    self.sync_insert_state(&item);
                    return None;
                }
                self.render_preview(&item);
                self.sync_insert_state(&item);
                Some(PendingRead {
                    generation: self.media_generation,
                })
            }
        }
    }

    pub(super) fn complete_file_read(&mut self, pending: &PendingRead, data: &str) {
        if pending.generation != self.media_generation || !self.dialog_open {
            return;
        }
        let item = match self.current_item() {
            Some(item) => item,
            None => return,
        };
        self.option_cache = Some(Cache {
            source: "file".to_string(),
            src: data.to_string(),
        });
        self.render_preview(&item);
        self.sync_insert_state(&item);
    }

}
