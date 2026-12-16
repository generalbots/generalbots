use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Post {
    pub route: String,
    pub payload: Value,
    pub room: String,
    pub thread: Option<String>,
    pub submitted_draft: String,
    pub sent_attachments: Vec<String>,
    pub resolved: bool,
}

#[derive(Clone, Debug)]
struct FailedSend {
    room: String,
    thread: Option<String>,
    payload: Value,
    attachments: Vec<String>,
}

pub struct MeetModel {
    pub storage: BTreeMap<String, String>,
    pub room_id: Option<String>,
    pub thread_root: Option<String>,
    pub main_input: String,
    pub thread_input: String,
    pub status: String,
    pub sending: bool,
    pub pending_attachments: Vec<String>,
    pub posts: Vec<Post>,
    pub reads: usize,
    pub reload_pending: bool,
    client_seq: usize,
    last_failed: Option<FailedSend>,
}

impl MeetModel {
    pub fn new() -> Self {
        Self::with_storage(BTreeMap::new())
    }

    pub fn with_storage(storage: BTreeMap<String, String>) -> Self {
        Self {
            storage,
            room_id: None,
            thread_root: None,
            main_input: String::new(),
            thread_input: String::new(),
            status: String::new(),
            sending: false,
            pending_attachments: Vec::new(),
            posts: Vec::new(),
            reads: 0,
            reload_pending: false,
            client_seq: 0,
            last_failed: None,
        }
    }

    pub fn draft_value(&self, room: &str, thread: Option<&str>) -> Option<String> {
        let key = format!("meet:draft:{room}:{}", thread.unwrap_or("root"));
        self.storage.get(&key).cloned()
    }

    pub fn save_draft(&mut self, room: &str, thread: Option<&str>, text: &str) {
        let key = format!("meet:draft:{room}:{}", thread.unwrap_or("root"));
        if !text.trim().is_empty() {
            self.storage.insert(key, text.to_string());
        } else {
            self.storage.remove(&key);
        }
    }

    fn load_draft(&self, room: &str, thread: Option<&str>) -> String {
        self.draft_value(room, thread).unwrap_or_default()
    }

    pub fn select_room(&mut self, room: &str) {
        if let Some(current) = self.room_id.clone() {
            if !self.main_input.is_empty() {
                let text = self.main_input.clone();
                self.save_draft(&current, None, &text);
            }
            if let Some(root) = self.thread_root.clone() {
                if !self.thread_input.is_empty() {
                    let text = self.thread_input.clone();
                    self.save_draft(&current, Some(&root), &text);
                }
            }
        }
        self.room_id = Some(room.to_string());
        self.thread_root = None;
        self.thread_input.clear();
        self.main_input = self.load_draft(room, None);
        self.reads += 1;
    }

    pub fn open_thread(&mut self, root: &str) {
        if self.room_id.is_none() {
            return;
        }
        self.thread_root = Some(root.to_string());
        let room = self.room_id.clone().unwrap_or_default();
        self.thread_input = self.load_draft(&room, Some(root));
        self.reads += 1;
    }

    pub fn type_input(&mut self, thread: bool, text: &str) {
        if thread && self.thread_root.is_none() {
            return;
        }
        if let Some(room) = self.room_id.clone() {
            if thread {
                self.thread_input = text.to_string();
                let root = self.thread_root.clone();
                self.save_draft(&room, root.as_deref(), text);
            } else {
                self.main_input = text.to_string();
                self.save_draft(&room, None, text);
            }
        }
    }

    pub fn enter(&mut self, thread: bool, shift: bool, composing: bool, repeat: bool) -> bool {
        if shift || composing {
            return false;
        }
        if repeat {
            return true;
        }
        self.submit(thread);
        true
    }

    pub fn submit(&mut self, thread: bool) {
        if thread && self.thread_root.is_none() {
            return;
        }
        if self.sending {
            self.status =
                "Still sending the previous message. This draft stays here.".to_string();
            return;
        }
        let text = if thread {
            self.thread_input.clone()
        } else {
            self.main_input.clone()
        };
        if text.trim().is_empty() && self.pending_attachments.is_empty() {
            self.status = "Write a message first".to_string();
            return;
        }
        if thread {
            self.thread_input.clear();
        } else {
            self.main_input.clear();
        }
        let root = if thread {
            self.thread_root.clone()
        } else {
            None
        };
        self.send(&text, root.clone(), root);
    }

    fn send(&mut self, text: &str, thread_root: Option<String>, reply_to: Option<String>) {
        let content = text.trim().to_string();
        let attachments = self.pending_attachments.clone();
        let draft_thread = thread_root.clone();
        if content.is_empty() && attachments.is_empty() {
            self.status = "Write a message first".to_string();
            return;
        }
        if self.sending {
            self.status =
                "Still sending the previous message. This draft stays here.".to_string();
            return;
        }
        let room = match self.room_id.clone() {
            Some(value) => value,
            None => return,
        };
        let submitted_draft = self.load_draft(&room, draft_thread.as_deref());
        let retrying = match &self.last_failed {
            Some(failed) => {
                failed.room == room
                    && failed.thread == draft_thread
                    && failed.payload["content"].as_str().unwrap_or_default() == content.as_str()
                    && failed.attachments == attachments
            }
            None => false,
        };
        let client_message_id = if retrying {
            self.last_failed
                .as_ref()
                .and_then(|failed| failed.payload["client_message_id"].as_str())
                .unwrap_or_default()
                .to_string()
        } else {
            self.client_seq += 1;
            format!("id-{}", self.client_seq)
        };
        let payload = json!({
            "content": content.clone(),
            "attachments": attachments.clone(),
            "channel_id": Value::Null,
            "client_message_id": client_message_id,
            "reply_to": reply_to,
            "thread_root_id": thread_root,
        });
        self.sending = true;
        self.status = "Sending…".to_string();
        self.posts.push(Post {
            route: format!("/{room}/messages"),
            payload,
            room,
            thread: draft_thread,
            submitted_draft,
            sent_attachments: attachments,
            resolved: false,
        });
    }

    pub fn resolve_post(&mut self, index: usize, ok: bool) {
        let post = match self.posts.get(index) {
            Some(value) => value.clone(),
            None => return,
        };
        if post.resolved {
            return;
        }
        if let Some(entry) = self.posts.get_mut(index) {
            entry.resolved = true;
        }
        if ok {
            self.last_failed = None;
            self.pending_attachments
                .retain(|reference| !post.sent_attachments.contains(reference));
            if self.load_draft(&post.room, post.thread.as_deref()) == post.submitted_draft {
                self.save_draft(&post.room, post.thread.as_deref(), "");
            }
            if self.room_id.as_deref() == Some(post.room.as_str()) {
                self.reload_pending = true;
                self.reads += 1;
            }
        } else {
            if self.load_draft(&post.room, post.thread.as_deref()) == post.submitted_draft {
                let content = post.payload["content"].as_str().unwrap_or_default().to_string();
                self.save_draft(&post.room, post.thread.as_deref(), &content);
            }
            self.last_failed = Some(FailedSend {
                room: post.room.clone(),
                thread: post.thread.clone(),
                payload: post.payload.clone(),
                attachments: post.sent_attachments.clone(),
            });
            if self.room_id.as_deref() == Some(post.room.as_str()) {
                let thread_matches = match &post.thread {
                    Some(root) => self.thread_root.as_deref() == Some(root.as_str()),
                    None => true,
                };
                let target_empty = if post.thread.is_some() {
                    self.thread_input.is_empty()
                } else {
                    self.main_input.is_empty()
                };
                if thread_matches && target_empty {
                    let content = post.payload["content"].as_str().unwrap_or_default().to_string();
                    if post.thread.is_some() {
                        self.thread_input = content;
                    } else {
                        self.main_input = content;
                    }
                }
            }
            self.status = "Something went wrong".to_string();
        }
        self.sending = false;
    }

    pub fn resolve_reload(&mut self) {
        if !self.reload_pending {
            return;
        }
        self.reload_pending = false;
        let room = match self.room_id.clone() {
            Some(value) => value,
            None => return,
        };
        let draft = self.load_draft(&room, None);
        if !draft.is_empty() && self.main_input.is_empty() {
            self.main_input = draft;
            self.status = "Draft restored".to_string();
        }
    }

    pub fn settle(&mut self) {
        while self.reload_pending {
            self.resolve_reload();
        }
    }

    pub fn upload_files(&mut self, names: &[&str]) {
        let room = match self.room_id.clone() {
            Some(value) => value,
            None => return,
        };
        for (index, name) in names.iter().enumerate() {
            let reference = format!(
                "default.gbai/meet/{room}/{}-{name}",
                self.posts.len() + index + 1
            );
            self.pending_attachments.push(reference);
        }
        self.status = format!(
            "{} attachment(s) ready",
            self.pending_attachments.len()
        );
    }
}
