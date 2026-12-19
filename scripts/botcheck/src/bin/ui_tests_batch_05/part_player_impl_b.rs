use super::*;

impl PlayerModel {
    pub(crate) fn persist_order(&mut self, previous: Vec<PlItem>, desired_ids: Vec<String>) {
        let playlist_id = match &self.playlist {
            Some(playlist) => playlist.id.clone(),
            None => return,
        };
        let url = format!(
            "/api/player/playlists/{}/reorder",
            encode_uri_component(&playlist_id)
        );
        let body = match serde_json::to_string(&json!({"item_ids": desired_ids})) {
            Ok(body) => body,
            Err(error) => {
                assert!(false, "reorder body serializes: {error}");
                return;
            }
        };
        self.calls.push(PlCall {
            method: "PUT".to_string(),
            url: url.clone(),
            body: Some(body.clone()),
        });
        let failed = self.server.fail_put && url.contains("/reorder");
        if failed {
            if let Some(playlist) = self.playlist.as_mut() {
                playlist.items = previous.clone();
            }
            self.render_queue();
            self.set_banner_error(
                "Could not save the new order: write refused".to_string(),
                RetryAction::Reorder {
                    previous,
                    desired: desired_ids,
                },
            );
        } else {
            self.clear_banner();
        }
    }

    pub(crate) fn load_playlists(&mut self) {
        self.calls.push(PlCall {
            method: "GET".to_string(),
            url: "/api/player/playlists".to_string(),
            body: None,
        });
        self.playlists = self.server.playlists_payload.clone();
        let current_id = self.playlist.as_ref().map(|playlist| playlist.id.clone());
        if let Some(id) = current_id {
            let exists = self
                .playlists
                .iter()
                .any(|entry| entry.get("id").and_then(|v| v.as_str()) == Some(id.as_str()));
            if !exists {
                self.playlist = None;
            }
        }
    }

    pub(crate) fn queue_remove(&mut self, item_id: &str) {
        let playlist = match self.playlist.clone() {
            Some(playlist) => playlist,
            None => return,
        };
        let previous = playlist.items.clone();
        let remaining: Vec<PlItem> = playlist
            .items
            .iter()
            .filter(|item| item.id.as_deref() != Some(item_id))
            .cloned()
            .collect();
        if let Some(playlist) = self.playlist.as_mut() {
            playlist.items = remaining;
        }
        self.render_queue();
        let url = format!(
            "/api/player/playlists/{}/items/{}",
            encode_uri_component(&playlist.id),
            encode_uri_component(item_id)
        );
        self.calls.push(PlCall {
            method: "DELETE".to_string(),
            url: url.clone(),
            body: None,
        });
        let failed = self.server.fail_delete && url.contains("/items/");
        if failed {
            if let Some(playlist) = self.playlist.as_mut() {
                playlist.items = previous;
            }
            self.render_queue();
            self.set_banner_error(
                "Could not remove the item: delete refused".to_string(),
                RetryAction::Remove(item_id.to_string()),
            );
        } else {
            self.load_playlists();
            self.clear_banner();
        }
    }

    pub(crate) fn click_banner_retry(&mut self) {
        let action = self.banner.retry.take();
        self.banner.hidden = true;
        match action {
            Some(RetryAction::Reorder { previous, desired }) => {
                self.apply_order(&desired);
                self.persist_order(previous, desired);
            }
            Some(RetryAction::Remove(item_id)) => {
                self.queue_remove(&item_id);
            }
            None => {}
        }
    }

    pub(crate) fn revoke_blob(&mut self) {
        if let Some(url) = self.blob_url.take() {
            self.calls.push(PlCall {
                method: "revoke".to_string(),
                url,
                body: None,
            });
        }
    }

    pub(crate) fn stop_playback(&mut self) {
        let video = self.video.clone();
        let audio = self.audio.clone();
        for media in [video, audio] {
            let mut guard = media.borrow_mut();
            guard.pause();
            guard.remove_attribute("src");
            guard.load();
        }
        self.revoke_blob();
        self.player = None;
        self.blob_url = None;
    }

    pub(crate) fn play_entry_start(&mut self, entry: &PlEntry) {
        self.media_request += 1;
        self.stop_playback();
        self.current = Some(entry.clone());
        let queued = self.queue.iter().position(|item| {
            item.media_path.clone().or_else(|| item.path.clone()).unwrap_or_default()
                == entry.path
        });
        match queued {
            None => {
                let filtered: Vec<PlItem> = self
                    .media
                    .iter()
                    .filter(|media| self.library_matches(media))
                    .map(PlItem::from_media)
                    .collect();
                self.queue = filtered;
                self.queue_index = self
                    .queue
                    .iter()
                    .position(|item| item.path.as_deref() == Some(entry.path.as_str()))
                    .map(|index| index as i64)
                    .unwrap_or(-1);
            }
            Some(index) => self.queue_index = index as i64,
        }
        self.skipped_missing = 0;
        self.render_next();
        self.render_now_playing();
        // The download fetch stays pending in the rapid-switch fixture.
    }

    pub(crate) fn toggle_play_pause(&mut self) {
        if let Some(player) = self.player.clone() {
            let mut guard = player.borrow_mut();
            if guard.paused {
                guard.play();
            } else {
                guard.pause();
            }
        }
    }

    pub(crate) fn toggle_mute(&mut self) {
        if let Some(player) = self.player.clone() {
            let mut guard = player.borrow_mut();
            guard.muted = !guard.muted;
        }
    }

    pub(crate) fn set_volume(&mut self, value: f64) {
        if let Some(player) = self.player.clone() {
            let mut guard = player.borrow_mut();
            guard.volume = (value / 100.0).max(0.0).min(1.0);
            if guard.volume > 0.0 {
                guard.muted = false;
            }
        }
    }

    pub(crate) fn toggle_fullscreen(&mut self) {
        if self.fullscreen_element.is_some() {
            self.fullscreen_exits += 1;
            self.fullscreen_element = None;
        } else {
            self.fullscreen_requests += 1;
        }
    }

    pub(crate) fn queue_play_at(&mut self, index: i64) {
        let item = match self.queue.get(index as usize) {
            Some(item) => item.clone(),
            None => return,
        };
        self.queue_index = index;
        let path = item
            .media_path
            .clone()
            .or_else(|| item.path.clone())
            .unwrap_or_default();
        let name = pl_first_nonempty(&[&item.title, &item.name])
            .unwrap_or_else(|| pl_base_name(&path));
        let kind = item
            .kind
            .clone()
            .filter(|value| !value.is_empty())
            .or_else(|| pl_kind_for(&name))
            .unwrap_or_else(|| "audio".to_string());
        let entry = PlEntry {
            path,
            name,
            kind,
            size: item.size,
        };
        if self.override_play_entry {
            self.captured_played = Some(entry);
            return;
        }
        self.play_entry_start(&entry);
    }

    pub(crate) fn queue_step(&mut self, delta: i64, _automatic: bool) {
        if self.queue.is_empty() {
            return;
        }
        let next = self.queue_index + delta;
        if next < 0 {
            self.queue_play_at(0);
            return;
        }
        if next >= self.queue.len() as i64 {
            return;
        }
        self.queue_play_at(next);
    }

    pub(crate) fn queue_ids(&self) -> Vec<String> {
        self.queue_rows
            .iter()
            .map(|row| row.id.clone().unwrap_or_default())
            .collect()
    }
}

