use super::*;

impl PlayerModel {
    pub(crate) fn new(server: MockServer) -> Self {
        Self {
            media: Vec::new(),
            filter: "all".to_string(),
            query: String::new(),
            library_rows: Vec::new(),
            library_text: String::new(),
            library_counter: String::new(),
            current: None,
            player: None,
            video: Rc::new(RefCell::new(FakeMedia::new())),
            audio: Rc::new(RefCell::new(FakeMedia::new())),
            blob_url: None,
            playlists: Vec::new(),
            playlist: None,
            queue: Vec::new(),
            queue_index: -1,
            skipped_missing: 0,
            media_request: 0,
            calls: Vec::new(),
            server,
            queue_rows: Vec::new(),
            now_playing_text: String::new(),
            now_playing_hidden: true,
            player_next_text: String::new(),
            banner: QueueBanner {
                hidden: true,
                message: None,
                retry: None,
            },
            online: true,
            captured_played: None,
            override_play_entry: false,
            fullscreen_element: None,
            fullscreen_requests: 0,
            fullscreen_exits: 0,
            playback_rate: 1.0,
        }
    }

    pub(crate) fn library_matches(&self, media: &PlMedia) -> bool {
        if self.filter != "all" && media.kind != self.filter {
            return false;
        }
        if self.query.is_empty() {
            return true;
        }
        media.name.to_lowercase().contains(self.query.as_str())
    }

    pub(crate) fn render_library(&mut self) {
        let rows: Vec<PlMedia> = self
            .media
            .iter()
            .filter(|media| self.library_matches(media))
            .cloned()
            .collect();
        self.library_counter = format!("{} files", rows.len());
        self.library_rows = rows
            .iter()
            .map(|media| LibraryRow {
                path: media.path.clone(),
                kind: media.kind.clone(),
            })
            .collect();
        if self.media.is_empty() {
            self.library_rows.clear();
            self.library_text = "No media in your Drive yet. Upload audio, video, images or documents from Drive and they appear here.".to_string();
            return;
        }
        if rows.is_empty() {
            self.library_text = if !self.query.is_empty() && self.filter != "all" {
                format!(
                    "No {} files match \"{}\".",
                    self.filter, self.query
                )
            } else if !self.query.is_empty() {
                format!("No files match \"{}\".", self.query)
            } else {
                "No files match this filter.".to_string()
            };
            return;
        }
        self.library_text.clear();
    }

    pub(crate) fn set_query(&mut self, value: &str) {
        self.query = value.trim().to_lowercase();
        self.render_library();
    }

    pub(crate) fn set_filter(&mut self, kind: &str) {
        self.filter = if kind.is_empty() {
            "all".to_string()
        } else {
            kind.to_string()
        };
        self.render_library();
    }

    pub(crate) fn render_library_error(&mut self, error: &PlError) {
        self.library_rows.clear();
        let is_network = error.name.as_deref() == Some("TypeError")
            || error
                .message
                .as_deref()
                .map(|message| {
                    let lower = message.to_lowercase();
                    lower.contains("failed to fetch")
                        || lower.contains("networkerror")
                        || lower.contains("load failed")
                })
                .unwrap_or(false);
        if error.code.as_deref() == Some("offline") || !self.online || is_network {
            self.library_text =
                "You are offline. Reconnect to browse your media.".to_string();
            return;
        }
        self.library_text = match error.status {
            Some(401) => "Sign in to view your Drive media.".to_string(),
            Some(403) => "You do not have permission to open this media.".to_string(),
            _ => format!(
                "Could not load your Drive media.{}",
                match error.message.as_deref() {
                    Some(message) if !message.is_empty() => format!(" ({message})"),
                    _ => String::new(),
                }
            ),
        };
    }

    pub(crate) fn render_now_playing(&mut self) {
        match &self.current {
            None => {
                self.now_playing_hidden = true;
                self.now_playing_text.clear();
            }
            Some(current) => {
                self.now_playing_hidden = false;
                self.now_playing_text = if current.kind == "document" {
                    format!("Viewing: {}", current.name)
                } else {
                    format!("Now playing: {}", current.name)
                };
            }
        }
    }

    pub(crate) fn next_playable(&self) -> Option<PlItem> {
        if self.queue.is_empty() {
            return None;
        }
        let mut index = self.queue_index + 1;
        if index < 0 {
            index = 0;
        }
        let mut cursor = index as usize;
        while cursor < self.queue.len() {
            if pl_is_playable_item(&self.queue[cursor]) {
                return Some(self.queue[cursor].clone());
            }
            cursor += 1;
        }
        None
    }

    pub(crate) fn render_next(&mut self) {
        match self.next_playable() {
            None => {
                self.player_next_text.clear();
            }
            Some(next) => {
                self.player_next_text =
                    format!("Up next: {} · Playable", pl_item_name(&next));
            }
        }
    }

    pub(crate) fn render_queue(&mut self) {
        self.render_now_playing();
        let items: Vec<PlItem> = self
            .playlist
            .as_ref()
            .map(|playlist| playlist.items.clone())
            .unwrap_or_default();
        self.queue_rows.clear();
        if items.is_empty() {
            return;
        }
        let current_path = self
            .current
            .as_ref()
            .map(|current| current.path.clone())
            .unwrap_or_default();
        let current_index = items
            .iter()
            .position(|item| item.media_path.as_deref().unwrap_or("") == current_path)
            .map(|index| index as i64)
            .unwrap_or(-1);
        let from = if current_index == -1 {
            0
        } else {
            current_index + 1
        };
        let mut next_index: i64 = -1;
        let mut cursor = from;
        while cursor < items.len() as i64 {
            if pl_is_playable_item(&items[cursor as usize]) {
                next_index = cursor;
                break;
            }
            cursor += 1;
        }
        for (index, item) in items.iter().enumerate() {
            let path = item.media_path.clone().unwrap_or_default();
            let label = if let Some(title) = item.title.as_deref().filter(|value| !value.is_empty()) {
                title.to_string()
            } else {
                pl_base_name(&path)
            };
            let mut classes = HashSet::new();
            classes.insert("playlist-item".to_string());
            if index as i64 == next_index {
                classes.insert("up-next".to_string());
            }
            if self
                .current
                .as_ref()
                .map(|current| current.path == path)
                .unwrap_or(false)
            {
                classes.insert("playing".to_string());
            }
            let mut text = format!("{} {}", index + 1, label);
            if index as i64 == next_index {
                text.push_str(" Up next Playable");
            }
            text.push_str(" ↑ ↓ ✕");
            self.queue_rows.push(QueueRow {
                id: item.id.clone(),
                path,
                classes,
                text,
            });
        }
    }

    pub(crate) fn set_banner_error(&mut self, message: String, retry: RetryAction) {
        self.banner = QueueBanner {
            hidden: false,
            message: Some(message),
            retry: Some(retry),
        };
    }

    pub(crate) fn clear_banner(&mut self) {
        self.banner = QueueBanner {
            hidden: true,
            message: None,
            retry: None,
        };
    }

    pub(crate) fn apply_order(&mut self, ids: &[String]) {
        let playlist = match &self.playlist {
            Some(playlist) => playlist.clone(),
            None => return,
        };
        let mut map: HashMap<String, PlItem> = HashMap::new();
        for item in &playlist.items {
            if let Some(id) = &item.id {
                map.insert(id.clone(), item.clone());
            }
        }
        let ordered: Vec<PlItem> = ids
            .iter()
            .filter_map(|id| map.get(id).cloned())
            .collect();
        if ordered.len() != playlist.items.len() {
            return;
        }
        if let Some(playlist) = self.playlist.as_mut() {
            playlist.items = ordered;
        }
        self.render_queue();
    }

    pub(crate) fn queue_move_to_optimistic(
        &mut self,
        item_id: &str,
        index: i64,
    ) -> Option<(Vec<PlItem>, Vec<String>)> {
        let playlist = self.playlist.as_ref()?;
        let items = playlist.items.clone();
        let from = items
            .iter()
            .position(|item| item.id.as_deref() == Some(item_id))?;
        let len = items.len();
        let target = index.max(0).min(len as i64 - 1) as usize;
        if from == target {
            return None;
        }
        let previous = items.clone();
        let mut next_items = items;
        let moved = next_items.remove(from);
        next_items.insert(target, moved);
        let desired: Vec<String> = next_items
            .iter()
            .filter_map(|item| item.id.clone())
            .collect();
        if let Some(playlist) = self.playlist.as_mut() {
            playlist.items = next_items;
        }
        self.render_queue();
        Some((previous, desired))
    }

}
