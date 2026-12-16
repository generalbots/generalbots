use super::util::{paths_join, read};
use regex::Regex;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Attachment {
    path: String,
    conversation: String,
    name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ActiveElement {
    Body,
    Preview,
    PreviewBody,
    AttachmentName { path: String, conversation: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Body {
    Empty,
    Image,
    FileCard {
        note_role: String,
        note_text: String,
        buttons: Vec<String>,
    },
    Other,
}

struct Host {
    messages: Vec<Vec<Attachment>>,
}

impl Host {
    fn new() -> Self {
        Self {
            messages: Vec::new(),
        }
    }

    fn add_group(&mut self, conversation: &str, paths: &[&str]) {
        let cards = paths
            .iter()
            .map(|path| Attachment {
                path: (*path).to_string(),
                conversation: conversation.to_string(),
                name: path.split('/').last().unwrap_or(path).to_string(),
            })
            .collect();
        self.messages.push(cards);
    }

    fn conversation_matches(card: &Attachment, conversation: &str) -> bool {
        conversation.is_empty() || card.conversation.is_empty() || card.conversation == conversation
    }

    fn attachment_card(&self, path: &str, conversation: &str) -> Option<&Attachment> {
        for message in &self.messages {
            for card in message {
                if card.path == path && Self::conversation_matches(card, conversation) {
                    return Some(card);
                }
            }
        }
        None
    }

    fn discover_siblings(&self, path: &str, conversation: &str) -> Vec<String> {
        for message in &self.messages {
            let found = message.iter().any(|card| {
                card.path == path && Self::conversation_matches(card, conversation)
            });
            if found {
                let mut out = Vec::new();
                for card in message {
                    if Self::conversation_matches(card, conversation)
                        && !out.contains(&card.path)
                    {
                        out.push(card.path.clone());
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }
        if path.is_empty() {
            Vec::new()
        } else {
            vec![path.to_string()]
        }
    }
}

#[derive(Clone)]
struct PendingFetch {
    generation: u64,
    path: String,
}

struct PreviewEnv {
    conversation: String,
    initial_path: String,
    host: Host,
    state_conversation: String,
    path: String,
    files: Vec<String>,
    index: i64,
    generation: u64,
    name: String,
    position: String,
    prev_disabled: bool,
    next_disabled: bool,
    body: Body,
    pending: Vec<PendingFetch>,
    wm_closed: Vec<String>,
    wm_active: String,
    active_element: ActiveElement,
}

fn mime_of(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "html" | "htm" => "text/html",
        "csv" => "text/csv",
        "json" => "application/json",
        "txt" | "log" | "py" | "js" | "sh" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn sibling_paths(list: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for path in list {
        if !path.is_empty() && !out.contains(path) {
            out.push(path.clone());
        }
    }
    out
}

impl PreviewEnv {
    fn new(conversation: &str, path: &str) -> Self {
        Self {
            conversation: conversation.to_string(),
            initial_path: path.to_string(),
            host: Host::new(),
            state_conversation: String::new(),
            path: String::new(),
            files: Vec::new(),
            index: -1,
            generation: 0,
            name: String::new(),
            position: String::new(),
            prev_disabled: true,
            next_disabled: true,
            body: Body::Empty,
            pending: Vec::new(),
            wm_closed: Vec::new(),
            wm_active: "preview".to_string(),
            active_element: ActiveElement::Body,
        }
    }

    fn add_group(&mut self, conversation: &str, paths: &[&str]) {
        self.host.add_group(conversation, paths);
    }

    fn load(&mut self) {
        let conversation = self.conversation.clone();
        let path = self.initial_path.clone();
        self.open(&conversation, &path, None);
    }

    fn current_name(&self) -> String {
        self.path
            .split('/')
            .last()
            .filter(|part| !part.is_empty())
            .unwrap_or("file")
            .to_string()
    }

    fn render_nav(&mut self) {
        let count = self.files.len();
        if count > 1 {
            self.position = format!("{} of {}", self.index + 1, count);
        } else if !self.path.is_empty() {
            self.position = "1 file".to_string();
        } else {
            self.position.clear();
        }
        self.prev_disabled = self.index <= 0;
        self.next_disabled = self.index < 0 || self.index >= count as i64 - 1;
    }

    fn open(&mut self, conversation: &str, path: &str, files: Option<Vec<String>>) {
        let supplied = files.map(|list| sibling_paths(&list)).unwrap_or_default();
        let mut list = if !supplied.is_empty() {
            supplied
        } else {
            self.host.discover_siblings(path, conversation)
        };
        if !path.is_empty() && !list.iter().any(|item| item == path) {
            list.insert(0, path.to_string());
        }
        let mut chosen = path.to_string();
        if chosen.is_empty() && !list.is_empty() {
            chosen = list[0].clone();
        }
        self.state_conversation = conversation.to_string();
        self.path = chosen;
        self.files = list;
        self.index = self
            .files
            .iter()
            .position(|item| item == &self.path)
            .map(|idx| idx as i64)
            .unwrap_or(-1);
        self.generation += 1;
        self.name = self.current_name();
        self.render_nav();
        self.active_element = ActiveElement::Preview;
        if self.state_conversation.is_empty() || self.path.is_empty() {
            self.body = Body::Empty;
            return;
        }
        self.body = Body::Empty;
        self.pending.push(PendingFetch {
            generation: self.generation,
            path: self.path.clone(),
        });
    }

    fn render(&mut self, bytes: usize) {
        let mime = mime_of(&self.path);
        if mime.starts_with("image/") {
            self.body = Body::Image;
        } else if mime == "application/zip" || mime == "application/octet-stream" {
            let mut buttons = vec!["Download".to_string()];
            buttons.push("Open in app".to_string());
            self.body = Body::FileCard {
                note_role: "status".to_string(),
                note_text: "Preview is not available for this type; download or open in an app."
                    .to_string(),
                buttons,
            };
        } else {
            let _ = bytes;
            self.body = Body::Other;
        }
    }

    fn resolve_index(&mut self, index: usize, bytes: usize) {
        if index >= self.pending.len() {
            return;
        }
        let entry = self.pending.remove(index);
        if entry.generation != self.generation {
            return;
        }
        let _ = entry.path;
        self.render(bytes);
    }

    fn resolve_all(&mut self, bytes: usize) {
        let waiting = std::mem::take(&mut self.pending);
        for entry in waiting {
            if entry.generation == self.generation {
                self.render(bytes);
            }
        }
    }

    fn navigate(&mut self, delta: i64) {
        if self.files.is_empty() {
            return;
        }
        let next = self.index + delta;
        if next < 0 || next >= self.files.len() as i64 {
            return;
        }
        let path = self.files[next as usize].clone();
        let conversation = self.state_conversation.clone();
        let files = self.files.clone();
        self.open(&conversation, &path, Some(files));
    }

    fn next(&mut self) {
        self.navigate(1);
    }

    fn previous(&mut self) {
        self.navigate(-1);
    }

    fn preview_owns_focus(&self) -> bool {
        matches!(
            self.active_element,
            ActiveElement::Preview | ActiveElement::PreviewBody
        ) || self.wm_active.starts_with("preview")
    }

    fn focus_attachment(&mut self, path: &str, conversation: &str) {
        if self.host.attachment_card(path, conversation).is_some() {
            self.active_element = ActiveElement::AttachmentName {
                path: path.to_string(),
                conversation: conversation.to_string(),
            };
        }
    }

    fn close_preview(&mut self) {
        self.wm_closed.push("preview".to_string());
        self.wm_active = "chat".to_string();
        let path = self.path.clone();
        let conversation = self.state_conversation.clone();
        if !path.is_empty() {
            self.focus_attachment(&path, &conversation);
        }
    }

    fn emit_keydown(&mut self, key: &str, alt: bool) -> bool {
        if key == "Escape" {
            if !self.preview_owns_focus() {
                return false;
            }
            self.close_preview();
            true
        } else if alt && key == "ArrowLeft" {
            if !self.preview_owns_focus() {
                return false;
            }
            self.navigate(-1);
            true
        } else if alt && key == "ArrowRight" {
            if !self.preview_owns_focus() {
                return false;
            }
            self.navigate(1);
            true
        } else {
            false
        }
    }

    fn has_image(&self) -> bool {
        matches!(self.body, Body::Image)
    }

    fn image_count(&self) -> usize {
        if matches!(self.body, Body::Image) {
            1
        } else {
            0
        }
    }

    fn file_card(&self) -> Option<(String, String, Vec<String>)> {
        match &self.body {
            Body::FileCard {
                note_role,
                note_text,
                buttons,
            } => Some((note_role.clone(), note_text.clone(), buttons.clone())),
            _ => None,
        }
    }
}

#[test]
fn issue_3492_preview_host_selection_and_navigation() {
    let mut env = PreviewEnv::new("conv-a", "output/a2.png");
    env.add_group(
        "conv-a",
        &["output/a1.png", "output/a2.png", "output/a3.png"],
    );
    env.add_group("conv-b", &["output/b1.png", "output/b2.png"]);
    env.load();
    assert_eq!(
        paths_join(&env.files),
        "output/a1.png|output/a2.png|output/a3.png"
    );
    assert_eq!(env.index, 1);
    assert_eq!(env.name, "a2.png");
    assert_eq!(env.position, "2 of 3");
    assert!(!env.prev_disabled);
    assert!(!env.next_disabled);
    env.resolve_all(3);
    assert!(env.has_image());

    let mut env = PreviewEnv::new("conv-a", "output/a1.png");
    env.add_group(
        "conv-a",
        &["output/a1.png", "output/a2.png", "output/a3.png"],
    );
    env.load();
    env.resolve_all(3);
    env.next();
    assert_eq!(env.path, "output/a2.png");
    assert_eq!(env.position, "2 of 3");
    assert!(!env.prev_disabled);
    assert!(!env.next_disabled);
    env.resolve_all(3);
    env.next();
    assert_eq!(env.path, "output/a3.png");
    assert!(env.next_disabled);
    assert!(!env.prev_disabled);
    let before = env.pending.len();
    env.next();
    assert_eq!(env.path, "output/a3.png");
    assert_eq!(env.pending.len(), before);
    env.resolve_all(3);
    env.previous();
    assert_eq!(env.path, "output/a2.png");
    env.resolve_all(3);
    env.active_element = ActiveElement::PreviewBody;
    assert!(env.emit_keydown("ArrowRight", true));
    assert_eq!(env.path, "output/a3.png");
    env.resolve_all(3);
    assert!(env.emit_keydown("ArrowLeft", true));
    assert_eq!(env.path, "output/a2.png");
    env.resolve_all(3);

    let mut env = PreviewEnv::new("conv-a", "output/a2.png");
    env.add_group(
        "conv-a",
        &["output/a1.png", "output/a2.png", "output/a3.png"],
    );
    env.add_group(
        "conv-b",
        &["output/b1.png", "output/b2.png", "output/b3.png"],
    );
    env.load();
    env.resolve_all(3);
    env.open(
        "conv-b",
        "output/b2.png",
        Some(vec![
            "output/b1.png".to_string(),
            "output/b2.png".to_string(),
        ]),
    );
    assert_eq!(paths_join(&env.files), "output/b1.png|output/b2.png");
    assert_eq!(env.index, 1);
    assert_eq!(env.position, "2 of 2");
    env.resolve_all(3);
    assert_eq!(env.path, "output/b2.png");
    env.next();
    assert_eq!(env.path, "output/b2.png");
    assert!(env.next_disabled);

    let mut env = PreviewEnv::new("conv-a", "output/a1.png");
    env.add_group(
        "conv-a",
        &["output/a1.png", "output/a2.png", "output/a3.png"],
    );
    env.load();
    env.resolve_all(3);
    env.pending.clear();
    env.next();
    assert_eq!(env.pending.len(), 1);
    env.previous();
    assert_eq!(env.pending.len(), 2);
    assert_eq!(env.path, "output/a1.png");
    env.resolve_index(1, 3);
    assert!(env.has_image());
    env.resolve_index(0, 9);
    assert_eq!(env.path, "output/a1.png");
    assert_eq!(env.name, "a1.png");
    assert_eq!(env.image_count(), 1);
    assert_eq!(env.pending.len(), 0);
}

#[test]
fn issue_3492_preview_unsupported_focus_and_single_file() {
    let mut env = PreviewEnv::new("conv-a", "output/report.zip");
    env.load();
    env.resolve_all(3);
    assert_eq!(mime_of("output/report.zip"), "application/zip");
    let card = env.file_card();
    assert!(card.is_some());
    if let Some((role, note, labels)) = card {
        assert_eq!(role, "status");
        let note_re = Regex::new("Preview is not available for this type");
        assert!(note_re.map(|re| re.is_match(&note)).unwrap_or(false));
        assert!(labels.iter().any(|item| item == "Download"));
        assert!(labels.iter().any(|item| item == "Open in app"));
    }
    assert_eq!(env.name, "report.zip");

    let mut env = PreviewEnv::new("conv-a", "output/a1.png");
    env.add_group("conv-a", &["output/a1.png", "output/a2.png"]);
    env.add_group("conv-b", &["output/b1.png"]);
    env.load();
    env.resolve_all(3);
    env.next();
    env.resolve_all(3);
    assert_eq!(env.path, "output/a2.png");
    assert_eq!(env.active_element, ActiveElement::Preview);
    env.active_element = ActiveElement::PreviewBody;
    assert!(env.emit_keydown("Escape", false));
    assert!(env.wm_closed.iter().any(|id| id == "preview"));
    assert_eq!(env.wm_active, "chat");
    assert!(env
        .host
        .attachment_card("output/a2.png", "conv-a")
        .is_some());
    assert_eq!(
        env.active_element,
        ActiveElement::AttachmentName {
            path: "output/a2.png".to_string(),
            conversation: "conv-a".to_string(),
        }
    );

    let mut env = PreviewEnv::new("conv-a", "output/only.txt");
    env.load();
    assert_eq!(paths_join(&env.files), "output/only.txt");
    assert_eq!(env.position, "1 file");
    assert!(env.prev_disabled);
    assert!(env.next_disabled);
    env.resolve_all(3);

    let source = read("botserver/src/apps/commands/app_deep_links_extra.rs");
    assert!(source.contains("key: \"files\""));
    assert!(source.contains("key: \"siblings\""));
}
