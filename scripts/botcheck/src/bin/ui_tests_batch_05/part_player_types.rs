use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// 7. issue_3387_player_queue.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlMedia {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) kind: String,
    pub(crate) size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlItem {
    pub(crate) id: Option<String>,
    pub(crate) media_path: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) kind: Option<String>,
    pub(crate) size: u64,
}

impl PlItem {
    pub(crate) fn from_media(media: &PlMedia) -> Self {
        Self {
            id: None,
            media_path: None,
            path: Some(media.path.clone()),
            title: None,
            name: Some(media.name.clone()),
            kind: Some(media.kind.clone()),
            size: media.size,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlEntry {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) size: u64,
}

pub(crate) fn pl_extension(name: &str) -> String {
    match name.rfind('.') {
        Some(index) => name[index + 1..].to_lowercase(),
        None => String::new(),
    }
}

pub(crate) fn pl_kind_for(name: &str) -> Option<String> {
    let ext = pl_extension(name);
    if ext.is_empty() {
        return None;
    }
    let kinds: [(&str, &[&str]); 4] = [
        (
            "audio",
            &["mp3", "wav", "ogg", "oga", "flac", "aac", "m4a", "opus", "wma", "aiff", "aif"],
        ),
        ("video", &["mp4", "webm", "ogv", "mov", "mkv", "m4v"]),
        (
            "image",
            &["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "bmp"],
        ),
        (
            "document",
            &["pdf", "txt", "md", "csv", "json", "html", "htm"],
        ),
    ];
    for (kind, extensions) in kinds {
        if extensions.contains(&ext.as_str()) {
            return Some(kind.to_string());
        }
    }
    None
}

pub(crate) fn pl_inline_doc(ext: &str) -> bool {
    ["pdf", "txt", "md", "csv", "json"].contains(&ext)
}

pub(crate) fn pl_base_name(path: &str) -> String {
    path.split('/').last().unwrap_or(path).to_string()
}

pub(crate) fn pl_first_nonempty(values: &[&Option<String>]) -> Option<String> {
    for value in values {
        if let Some(text) = value.as_ref() {
            if !text.is_empty() {
                return Some(text.to_string());
            }
        }
    }
    None
}

pub(crate) fn pl_item_name(item: &PlItem) -> String {
    if let Some(name) = pl_first_nonempty(&[&item.title, &item.name]) {
        return name;
    }
    let path = item
        .media_path
        .clone()
        .or_else(|| item.path.clone())
        .unwrap_or_default();
    pl_base_name(&path)
}

pub(crate) fn pl_is_playable_item(item: &PlItem) -> bool {
    let path = item
        .media_path
        .clone()
        .or_else(|| item.path.clone())
        .unwrap_or_default();
    if path.is_empty() {
        return false;
    }
    let name = pl_item_name(item);
    let kind = item
        .kind
        .clone()
        .filter(|value| !value.is_empty())
        .or_else(|| pl_kind_for(&name))
        .unwrap_or_default();
    if kind.is_empty() {
        return false;
    }
    if kind == "document" {
        return pl_inline_doc(&pl_extension(&name));
    }
    ["audio", "video", "image"].contains(&kind.as_str())
}

#[derive(Clone, Debug)]
pub(crate) struct FakeMedia {
    pub(crate) paused: bool,
    pub(crate) current_time: f64,
    pub(crate) duration: f64,
    pub(crate) volume: f64,
    pub(crate) muted: bool,
    pub(crate) playback_rate: f64,
    pub(crate) removed_attributes: Vec<String>,
    pub(crate) loaded: usize,
}

impl FakeMedia {
    pub(crate) fn new() -> Self {
        Self {
            paused: false,
            current_time: 0.0,
            duration: 0.0,
            volume: 1.0,
            muted: false,
            playback_rate: 1.0,
            removed_attributes: Vec::new(),
            loaded: 0,
        }
    }

    pub(crate) fn play(&mut self) {
        self.paused = false;
    }

    pub(crate) fn pause(&mut self) {
        self.paused = true;
    }

    pub(crate) fn remove_attribute(&mut self, name: &str) {
        self.removed_attributes.push(name.to_string());
    }

    pub(crate) fn load(&mut self) {
        self.loaded += 1;
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PlCall {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) body: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Playlist {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) items: Vec<PlItem>,
}

#[derive(Clone, Debug)]
pub(crate) struct LibraryRow {
    pub(crate) path: String,
    pub(crate) kind: String,
}

#[derive(Clone, Debug)]
pub(crate) struct QueueRow {
    pub(crate) id: Option<String>,
    pub(crate) path: String,
    pub(crate) classes: HashSet<String>,
    pub(crate) text: String,
}

#[derive(Clone, Debug)]
pub(crate) enum RetryAction {
    Reorder {
        previous: Vec<PlItem>,
        desired: Vec<String>,
    },
    Remove(String),
}

#[derive(Clone, Debug)]
pub(crate) struct QueueBanner {
    pub(crate) hidden: bool,
    pub(crate) message: Option<String>,
    pub(crate) retry: Option<RetryAction>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MockServer {
    pub(crate) fail_put: bool,
    pub(crate) fail_delete: bool,
    pub(crate) playlists_payload: Vec<Value>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PlError {
    pub(crate) status: Option<u16>,
    pub(crate) code: Option<String>,
    pub(crate) message: Option<String>,
    pub(crate) name: Option<String>,
}

pub(crate) struct PlayerModel {
    pub(crate) media: Vec<PlMedia>,
    pub(crate) filter: String,
    pub(crate) query: String,
    pub(crate) library_rows: Vec<LibraryRow>,
    pub(crate) library_text: String,
    pub(crate) library_counter: String,
    pub(crate) current: Option<PlEntry>,
    pub(crate) player: Option<Rc<RefCell<FakeMedia>>>,
    pub(crate) video: Rc<RefCell<FakeMedia>>,
    pub(crate) audio: Rc<RefCell<FakeMedia>>,
    pub(crate) blob_url: Option<String>,
    pub(crate) playlists: Vec<Value>,
    pub(crate) playlist: Option<Playlist>,
    pub(crate) queue: Vec<PlItem>,
    pub(crate) queue_index: i64,
    pub(crate) skipped_missing: i64,
    pub(crate) media_request: i64,
    pub(crate) calls: Vec<PlCall>,
    pub(crate) server: MockServer,
    pub(crate) queue_rows: Vec<QueueRow>,
    pub(crate) now_playing_text: String,
    pub(crate) now_playing_hidden: bool,
    pub(crate) player_next_text: String,
    pub(crate) banner: QueueBanner,
    pub(crate) online: bool,
    pub(crate) captured_played: Option<PlEntry>,
    pub(crate) override_play_entry: bool,
    pub(crate) fullscreen_element: Option<String>,
    pub(crate) fullscreen_requests: u32,
    pub(crate) fullscreen_exits: u32,
    pub(crate) playback_rate: f64,
}

