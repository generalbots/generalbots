use super::support::{base64_decode, base64_encode};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const DRAFT_KEY: &str = "gb-mail-draft:https://mail.example:account-1";

#[derive(Clone, Debug)]
pub struct FileAttachment {
    pub name: String,
    pub bytes: Vec<u8>,
    pub mime: String,
    pub session: Option<String>,
    pub conversation: Option<String>,
    pub unavailable: bool,
}

#[derive(Clone, Debug)]
struct DraftAttachment {
    name: String,
    mime: String,
    size: usize,
    data_url: String,
    conversation: String,
    session: String,
}
#[derive(Clone, Debug)]
pub struct Notice {
    pub message: String,
    pub kind: String,
}

pub struct MailComposer {
    pub session_id: String,
    session_counter: u32,
    pub files: Vec<FileAttachment>,
    pub chips: Vec<String>,
    to: String,
    cc: String,
    bcc: String,
    subject: String,
    thread: String,
    body: String,
    pub modal_open: bool,
    pub closes: usize,
    store: BTreeMap<String, String>,
    pub sends: Vec<Value>,
    saves: Vec<Value>,
    pub notices: Vec<Notice>,
    pub draft_state: String,
    draft_state_kind: String,
    pending_offer: Option<Value>,
    offer_pending: bool,
    begin_pending: bool,
    form_draft_id: Option<String>,
}

fn drop_message(names: &[String]) -> String {
    let name = names.first().map(String::as_str).unwrap_or("");
    let suffix = if name.is_empty() {
        "Reattach the files this message needs.".to_string()
    } else {
        format!("Reattach {name} if this message needs it.")
    };
    format!("A file from another conversation was not added. {suffix}")
}

impl MailComposer {
    pub fn new() -> Self {
        Self {
            session_id: String::new(),
            session_counter: 0,
            files: Vec::new(),
            chips: Vec::new(),
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            subject: String::new(),
            thread: String::new(),
            body: String::new(),
            modal_open: false,
            closes: 0,
            store: BTreeMap::new(),
            sends: Vec::new(),
            saves: Vec::new(),
            notices: Vec::new(),
            draft_state: String::new(),
            draft_state_kind: String::new(),
            pending_offer: None,
            offer_pending: false,
            begin_pending: false,
            form_draft_id: None,
        }
    }

    fn conversation(&self) -> String { self.thread.trim().to_string() }

    fn reset_attachments(&mut self) {
        self.session_counter += 1;
        self.session_id = format!("compose-session-{}", self.session_counter);
        self.files.clear();
        self.chips.clear();
    }

    fn announce(&mut self, message: String) {
        self.draft_state = message.clone();
        self.draft_state_kind = "warning".to_string();
        self.notices.push(Notice {
            message,
            kind: "warning".to_string(),
        });
    }

    fn status(&mut self, message: &str, kind: &str) {
        self.draft_state = message.to_string();
        self.draft_state_kind = kind.to_string();
    }

    pub fn pick(&mut self, name: &str, bytes: &[u8]) {
        let session = self.session_id.clone();
        let conversation = self.conversation();
        self.files.push(FileAttachment {
            name: name.to_string(),
            bytes: bytes.to_vec(),
            mime: "text/plain".to_string(),
            session: Some(session),
            conversation: Some(conversation),
            unavailable: false,
        });
        self.chips.push(name.to_string());
    }

    pub fn push_late(&mut self, name: &str, bytes: &[u8], session: &str, conversation: &str) {
        self.files.push(FileAttachment {
            name: name.to_string(),
            bytes: bytes.to_vec(),
            mime: "text/plain".to_string(),
            session: Some(session.to_string()),
            conversation: Some(conversation.to_string()),
            unavailable: false,
        });
    }

    fn claim(&mut self) -> Vec<FileAttachment> {
        let session_id = self.session_id.clone();
        let conversation = self.conversation();
        let existing = std::mem::take(&mut self.files);
        let mut kept = Vec::new();
        let mut dropped: Vec<FileAttachment> = Vec::new();
        for file in existing {
            if let Some(owner) = file.session.as_deref() {
                if !owner.is_empty() && owner != session_id {
                    dropped.push(file);
                    continue;
                }
            }
            if let Some(source) = file.conversation.as_deref() {
                if source != conversation {
                    dropped.push(file);
                    continue;
                }
            }
            kept.push(file);
        }
        self.files = kept.clone();
        if !dropped.is_empty() {
            for file in &dropped {
                if let Some(index) = self.chips.iter().position(|chip| chip == &file.name) {
                    self.chips.remove(index);
                }
            }
            let names: Vec<String> = dropped.iter().map(|file| file.name.clone()).collect();
            self.announce(drop_message(&names));
        }
        kept
    }

    fn meta(&mut self) -> Vec<DraftAttachment> {
        let kept = self.claim();
        let session_id = self.session_id.clone();
        let conversation = self.conversation();
        kept.into_iter()
            .map(|file| DraftAttachment {
                name: file.name,
                mime: file.mime.clone(),
                size: file.bytes.len(),
                data_url: format!(
                    "data:{};base64,{}",
                    file.mime,
                    base64_encode(&file.bytes)
                ),
                conversation: file.conversation.unwrap_or_else(|| conversation.clone()),
                session: file.session.unwrap_or_else(|| session_id.clone()),
            })
            .collect()
    }

    fn attachment_value(item: &DraftAttachment) -> Value {
        json!({
            "name": item.name.clone(),
            "type": item.mime.clone(),
            "size": item.size,
            "dataUrl": item.data_url.clone(),
            "conversation": item.conversation.clone(),
            "session": item.session.clone(),
        })
    }

    fn snapshot_data(&mut self) -> Value {
        let attachments: Vec<Value> = self
            .meta()
            .iter()
            .map(Self::attachment_value)
            .collect();
        json!({
            "accountId": "account-1",
            "to": self.to.clone(),
            "cc": self.cc.clone(),
            "bcc": self.bcc.clone(),
            "subject": self.subject.clone(),
            "body": self.body.clone(),
            "inReplyTo": self.thread.clone(),
            "draftId": self.form_draft_id.clone().unwrap_or_default(),
            "attachments": attachments,
        })
    }

    fn save_outcome(&mut self) -> bool {
        let data = self.snapshot_data();
        self.store.insert(DRAFT_KEY.to_string(), data.to_string());
        self.saves.push(data);
        self.form_draft_id = Some("draft-A".to_string());
        true
    }

    pub fn minimize(&mut self) {
        if self.save_outcome() {
            self.modal_open = false;
            self.closes += 1;
        }
    }

    pub fn draft_snapshot(&self) -> Option<Value> {
        self.store
            .get(DRAFT_KEY)
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
    }

    pub fn restore_attachments(&mut self, attachments: &Value) -> Vec<String> {
        let conversation = self.conversation();
        let session_id = self.session_id.clone();
        let items = attachments.as_array().cloned().unwrap_or_default();
        let mut dropped = Vec::new();
        for item in items {
            let name = item.get("name").and_then(Value::as_str).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let item_conv = item
                .get("conversation")
                .and_then(Value::as_str)
                .map(str::to_string);
            if let Some(source) = item_conv.as_deref() {
                if source != conversation {
                    dropped.push(name.to_string());
                    continue;
                }
            }
            let size = item.get("size").and_then(Value::as_u64).unwrap_or(0) as usize;
            if self.files.iter().any(|file| {
                file.name == name
                    && (file.bytes.len() == size || file.bytes.is_empty() || size == 0)
            }) {
                continue;
            }
            let data_url = item.get("dataUrl").and_then(Value::as_str).unwrap_or("");
            if data_url.is_empty() {
                self.files.push(FileAttachment {
                    name: name.to_string(),
                    bytes: Vec::new(),
                    mime: item
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("application/octet-stream")
                        .to_string(),
                    session: Some(session_id.clone()),
                    conversation: Some(conversation.clone()),
                    unavailable: true,
                });
                continue;
            }
            let encoded = data_url.split_once(',').map(|(_, body)| body).unwrap_or("");
            let bytes = base64_decode(encoded);
            let mime = item
                .get("type")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .unwrap_or("text/plain")
                .to_string();
            self.files.push(FileAttachment {
                name: name.to_string(),
                bytes,
                mime,
                session: Some(session_id.clone()),
                conversation: Some(conversation.clone()),
                unavailable: false,
            });
            self.chips.push(name.to_string());
        }
        if !dropped.is_empty() {
            self.announce(drop_message(&dropped));
        }
        dropped
    }

    fn can_restore(data: &Value) -> bool {
        let text = |key: &str| {
            data.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .len()
                > 0
        };
        text("subject")
            || text("body")
            || text("to")
            || text("cc")
            || text("bcc")
            || data
                .get("attachments")
                .and_then(Value::as_array)
                .map(|items| !items.is_empty())
                .unwrap_or(false)
    }

    fn apply_draft(&mut self, data: &Value) {
        self.to = data.get("to").and_then(Value::as_str).unwrap_or("").to_string();
        self.cc = data.get("cc").and_then(Value::as_str).unwrap_or("").to_string();
        self.bcc = data.get("bcc").and_then(Value::as_str).unwrap_or("").to_string();
        self.subject = data
            .get("subject")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.thread = data
            .get("inReplyTo")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.body = data.get("body").and_then(Value::as_str).unwrap_or("").to_string();
        self.form_draft_id = data
            .get("draftId")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        self.reset_attachments();
        let attachments = data
            .get("attachments")
            .cloned()
            .unwrap_or_else(|| json!([]));
        let dropped = self.restore_attachments(&attachments);
        self.pending_offer = None;
        self.offer_pending = false;
        if dropped.is_empty() {
            self.status("Draft restored", "success");
        }
    }

    pub fn open_compose(&mut self) {
        self.modal_open = true;
        self.to.clear();
        self.cc.clear();
        self.bcc.clear();
        self.subject.clear();
        self.thread.clear();
        self.body.clear();
        self.draft_state.clear();
        self.draft_state_kind.clear();
        self.form_draft_id = None;
        self.reset_attachments();
        self.pending_offer = self.draft_snapshot();
        self.offer_pending = false;
        self.begin_pending = true;
    }

    pub fn pump(&mut self) {
        if !self.begin_pending {
            return;
        }
        self.begin_pending = false;
        let draft = match self.pending_offer.clone() {
            Some(draft) => draft,
            None => return,
        };
        if !Self::can_restore(&draft) {
            self.pending_offer = None;
            return;
        }
        let has_intent = !self.to.trim().is_empty()
            || !self.cc.trim().is_empty()
            || !self.bcc.trim().is_empty()
            || !self.subject.trim().is_empty()
            || !self.body.trim().is_empty();
        if has_intent {
            self.offer_pending = true;
            self.status("An unsent draft is available.", "info");
        } else {
            self.apply_draft(&draft);
        }
    }

    pub fn start_message(&mut self, to: &str, subject: &str, thread: &str, body: &str) {
        self.open_compose();
        self.to = to.to_string();
        self.subject = subject.to_string();
        self.thread = thread.to_string();
        self.body = body.to_string();
        self.pump();
    }

    pub fn submit(&mut self) {
        let kept = self.claim();
        let attachments: Vec<Value> = kept
            .iter()
            .map(|file| {
                json!({
                    "filename": file.name.clone(),
                    "mime": file.mime.clone(),
                    "content_base64": base64_encode(&file.bytes),
                })
            })
            .collect();
        let payload = json!({
            "to": self.to.clone(),
            "subject": self.subject.clone(),
            "body": self.body.clone(),
            "attachments": attachments,
        });
        self.sends.push(payload);
        self.store.remove(DRAFT_KEY);
        self.form_draft_id = None;
        self.modal_open = false;
        self.closes += 1;
        self.to.clear();
        self.subject.clear();
        self.thread.clear();
        self.body.clear();
        self.reset_attachments();
    }
}
