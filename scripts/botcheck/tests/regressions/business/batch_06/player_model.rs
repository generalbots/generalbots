use std::collections::HashMap;

use super::common::translate;

#[derive(Clone, Debug)]
pub struct Media {
    pub id: u64,
    pub duration: f64,
    pub current_time: f64,
    pub volume: f64,
    pub seekable_len: Option<usize>,
}

impl Media {
    pub fn stub(id: u64, duration: f64, current_time: f64) -> Self {
        Self { id, duration, current_time, volume: 0.5, seekable_len: None }
    }
}

#[derive(Clone, Debug)]
pub struct Current {
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct QueueItem {
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct PlaylistItem {
    pub id: String,
    pub media_path: String,
}

#[derive(Clone, Debug)]
pub struct Playlist {
    pub id: String,
    pub items: Vec<PlaylistItem>,
}

#[derive(Clone, Debug)]
pub struct MediaItem {
    pub path: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct MountedHandoff {
    pub id: String,
    pub entity_type: String,
    pub entity_name: String,
    pub context: String,
    pub current_path: Option<String>,
}

pub struct Player {
    pub player: Option<Media>,
    pub current: Option<Current>,
    pub seekable: Option<bool>,
    pub queue: Vec<QueueItem>,
    pub queue_index: isize,
    pub skipped_missing: usize,
    pub playlist: Option<Playlist>,
    pub storage: HashMap<String, String>,
    pub status_text: String,
    pub dragging: bool,
    pub track_width: f64,
    pub track_aria_disabled: Option<String>,
    pub track_not_seekable: bool,
    pub preview_hidden: bool,
    pub playlist_rows: Vec<String>,
    pub last_put_ids: Option<Vec<String>>,
    pub put_calls: usize,
    pub post_calls: usize,
    pub last_step: Option<(isize, bool)>,
    pub override_queue_step: bool,
    pub media_library: Vec<MediaItem>,
    pub mounted: Option<MountedHandoff>,
}

impl Player {
    pub fn new() -> Self {
        Self {
            player: None,
            current: None,
            seekable: None,
            queue: Vec::new(),
            queue_index: -1,
            skipped_missing: 0,
            playlist: None,
            storage: HashMap::new(),
            status_text: String::new(),
            dragging: false,
            track_width: 200.0,
            track_aria_disabled: None,
            track_not_seekable: false,
            preview_hidden: false,
            playlist_rows: Vec::new(),
            last_put_ids: None,
            put_calls: 0,
            post_calls: 0,
            last_step: None,
            override_queue_step: false,
            media_library: Vec::new(),
            mounted: None,
        }
    }

    pub fn format_time(value: f64) -> String {
        if !value.is_finite() || value < 0.0 {
            return "0:00".into();
        }
        let whole = value.floor() as i64;
        let minutes = whole / 60;
        let rest = whole % 60;
        if minutes >= 60 {
            let hours = minutes / 60;
            format!("{hours}:{:02}:{rest:02}", minutes % 60)
        } else {
            format!("{minutes}:{rest:02}")
        }
    }

    pub fn announce(&mut self, message: &str) {
        self.status_text = message.to_string();
    }

    pub fn seek_by(&mut self, seconds: f64) {
        if self.player.is_none() {
            return;
        }
        if self.seekable == Some(false) {
            self.announce("This source cannot be seeked.");
            return;
        }
        if let Some(media) = self.player.as_mut() {
            let duration = if media.duration.is_finite() { media.duration } else { 0.0 };
            media.current_time = duration.min((media.current_time + seconds).max(0.0));
        }
    }

    pub fn seek_to_ratio(&mut self, ratio: f64) {
        if self.player.is_none() {
            return;
        }
        if self.seekable == Some(false) {
            self.announce("This source cannot be seeked.");
            return;
        }
        if let Some(media) = self.player.as_mut() {
            if !media.duration.is_finite() || media.duration <= 0.0 {
                return;
            }
            let clamped = ratio.min(1.0).max(0.0);
            media.current_time = clamped * media.duration;
        }
    }

    pub fn set_volume(&mut self, percent: f64) {
        if let Some(media) = self.player.as_mut() {
            media.volume = (percent / 100.0).min(1.0).max(0.0);
        }
    }

    pub fn update_seek_availability(&mut self, media: &Media) {
        let duration = if media.duration.is_finite() { media.duration } else { 0.0 };
        let has_seekable = match media.seekable_len {
            None => true,
            Some(len) => len > 0,
        };
        let seekable = duration > 0.0 && has_seekable;
        self.track_aria_disabled = Some(if seekable { "false".into() } else { "true".into() });
        self.track_not_seekable = !seekable;
        if !seekable {
            self.preview_hidden = true;
        }
    }

    pub fn ratio(&self, client_x: f64) -> f64 {
        if self.track_width == 0.0 {
            0.0
        } else {
            client_x / self.track_width
        }
    }

    pub fn pointer_down(&mut self, client_x: f64) {
        if self.player.is_none() || self.seekable == Some(false) {
            return;
        }
        self.dragging = true;
        let ratio = self.ratio(client_x);
        self.seek_to_ratio(ratio);
    }

    pub fn pointer_move(&mut self, client_x: f64) {
        if !self.dragging {
            return;
        }
        let ratio = self.ratio(client_x);
        self.seek_to_ratio(ratio);
    }

    pub fn pointer_up(&mut self) {
        self.dragging = false;
    }

    pub fn track_keydown(&mut self, key: &str) {
        if self.player.is_none() || self.seekable == Some(false) {
            return;
        }
        match key {
            "ArrowRight" => self.seek_by(5.0),
            "ArrowLeft" => self.seek_by(-5.0),
            "Home" => self.seek_to_ratio(0.0),
            "End" => self.seek_to_ratio(1.0),
            _ => {}
        }
    }

    pub fn doc_keydown(&mut self, key: &str, is_typing: bool) {
        if is_typing || self.player.is_none() {
            return;
        }
        match key {
            "ArrowLeft" => self.seek_by(-10.0),
            "ArrowRight" => self.seek_by(10.0),
            "ArrowUp" => {
                let volume = self.player.as_ref().map(|media| media.volume).unwrap_or(0.0);
                self.set_volume((volume * 100.0 + 10.0).min(100.0));
            }
            "ArrowDown" => {
                let volume = self.player.as_ref().map(|media| media.volume).unwrap_or(0.0);
                self.set_volume((volume * 100.0 - 10.0).max(0.0));
            }
            _ => {}
        }
    }

    pub fn time(&self) -> f64 {
        self.player.as_ref().map(|media| media.current_time).unwrap_or(0.0)
    }

    pub fn position_key(path: &str) -> String {
        format!("gb-player-position:{path}")
    }

    pub fn read_position(&self, path: &str) -> f64 {
        if path.is_empty() {
            return 0.0;
        }
        let value = self
            .storage
            .get(&Self::position_key(path))
            .and_then(|raw| raw.parse::<f64>().ok())
            .unwrap_or(0.0);
        if value.is_finite() && value > 0.0 {
            value
        } else {
            0.0
        }
    }

    pub fn write_position(&mut self, path: &str, seconds: f64) {
        if path.is_empty() {
            return;
        }
        if seconds.is_finite() && seconds > 1.0 {
            self.storage.insert(Self::position_key(path), format!("{}", seconds.floor() as i64));
        } else {
            self.storage.remove(&Self::position_key(path));
        }
    }

    pub fn clear_position(&mut self, path: &str) {
        if !path.is_empty() {
            self.storage.remove(&Self::position_key(path));
        }
    }

    pub fn restore_position(&mut self, media: &mut Media) {
        let path = match self.current.as_ref() {
            Some(current) if !current.path.is_empty() => current.path.clone(),
            _ => return,
        };
        if !media.duration.is_finite() || media.duration <= 6.0 {
            return;
        }
        let saved = self.read_position(&path);
        if saved <= 0.0 || saved >= media.duration - 5.0 {
            return;
        }
        media.current_time = saved;
        let formatted = Self::format_time(saved);
        let message = translate(
            "player-resumed-at",
            "Resuming at {time}.",
            &[("time", formatted.as_str())],
        );
        self.announce(&message);
    }

    pub fn save_current_position(&mut self) {
        let (duration, time) = match self.player.as_ref() {
            Some(media) => (
                if media.duration.is_finite() { media.duration } else { 0.0 },
                media.current_time,
            ),
            None => return,
        };
        let path = match self.current.as_ref() {
            Some(current) if !current.path.is_empty() => current.path.clone(),
            _ => return,
        };
        if duration > 0.0 && time >= duration - 5.0 {
            self.clear_position(&path);
        } else {
            self.write_position(&path, time);
        }
    }

    pub fn handle_missing_item(&mut self, path: &str) {
        self.queue.retain(|item| item.path != path);
        self.skipped_missing += 1;
        if self.current.as_ref().map(|current| current.path.as_str()) == Some(path) {
            self.current = None;
        }
        if self.skipped_missing > 5 || self.queue.is_empty() {
            self.skipped_missing = 0;
            self.announce("This item is no longer available. Choose another file from the library.");
            return;
        }
        self.announce("This item is no longer available. Skipping to the next playable item.");
        self.queue_index = (self.queue_index - 1).max(-1);
        if self.override_queue_step {
            self.last_step = Some((1, true));
        } else {
            self.queue_step(1, true);
        }
    }

    pub fn queue_step(&mut self, delta: isize, automatic: bool) {
        if self.queue.is_empty() {
            if !automatic {
                self.announce("Nothing queued");
            }
            return;
        }
        let next = self.queue_index + delta;
        if next < 0 {
            self.queue_index = 0;
            return;
        }
        if next as usize >= self.queue.len() {
            if !automatic {
                self.announce("End of the queue.");
            }
            return;
        }
        self.queue_index = next;
        if let Some(item) = self.queue.get(next as usize).cloned() {
            self.current = Some(Current { path: item.path, name: item.name });
        }
    }

    pub fn render_queue(&mut self) {
        self.playlist_rows = self
            .playlist
            .as_ref()
            .map(|playlist| playlist.items.iter().map(|item| item.id.clone()).collect())
            .unwrap_or_default();
    }

    pub fn queue_move_to(&mut self, item_id: &str, index: isize) {
        let Some(playlist) = self.playlist.clone() else {
            return;
        };
        let mut items = playlist.items.clone();
        let Some(from) = items.iter().position(|item| item.id == item_id) else {
            return;
        };
        let target = index.max(0).min(items.len() as isize - 1) as usize;
        if from == target {
            return;
        }
        let moved = items.remove(from);
        items.insert(target, moved);
        let desired_ids: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
        self.playlist = Some(Playlist { id: playlist.id, items });
        self.render_queue();
        self.last_put_ids = Some(desired_ids);
        self.put_calls += 1;
    }

    pub fn ask_about_playback(&mut self) {
        let seconds = self
            .player
            .as_ref()
            .filter(|media| media.current_time.is_finite())
            .map(|media| media.current_time)
            .unwrap_or(0.0);
        let time = Self::format_time(seconds);
        let current = self.current.clone();
        let label = match &current {
            Some(entry) => translate(
                "player-help-context",
                "{name} at {time}",
                &[("name", entry.name.as_str()), ("time", time.as_str())],
            ),
            None => translate("player-help-context-empty", "Playback at {time}", &[("time", time.as_str())]),
        };
        let entity_name = current.as_ref().map(|entry| entry.name.clone()).unwrap_or_else(|| label.clone());
        self.mounted = Some(MountedHandoff {
            id: "player-playback".into(),
            entity_type: "app".into(),
            entity_name,
            context: label,
            current_path: current.as_ref().map(|entry| entry.path.clone()),
        });
    }

    pub fn recheck(&self, mounted: &MountedHandoff) -> (bool, Option<String>) {
        let Some(path) = mounted.current_path.as_ref() else {
            return (false, Some("Choose media before asking about a playback point.".into()));
        };
        let available = self.media_library.iter().any(|item| &item.path == path);
        if available {
            (true, None)
        } else {
            (false, Some("This media is no longer in your library.".into()))
        }
    }
}

