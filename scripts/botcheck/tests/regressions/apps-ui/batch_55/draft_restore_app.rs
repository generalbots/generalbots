use crate::apps_ui::batch_55::folder_root::recipients_model::RecipientsModel;
use crate::apps_ui::batch_55::folder_root::support::json_str;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const ACCOUNT: &str = "account-1";
const DRAFT_KEY: &str = "gb-mail-draft:https://mail.example:account-1";

#[derive(Default)]
pub struct Store {
    data: BTreeMap<String, String>,
}

pub type SharedStore = Rc<RefCell<Store>>;

pub fn make_store() -> SharedStore {
    Rc::new(RefCell::new(Store::default()))
}

fn store_get(store: &SharedStore, key: &str) -> Option<String> {
    store.borrow().data.get(key).cloned()
}

fn store_set(store: &SharedStore, key: &str, value: &str) {
    store
        .borrow_mut()
        .data
        .insert(key.to_string(), value.to_string());
}

pub fn seed_draft(store: &SharedStore, subject: &str, body: &str) {
    let value = json!({
        "accountId": ACCOUNT,
        "to": "ana@example.com",
        "cc": "",
        "bcc": "",
        "recipients": {
            "to": {"tokens": [{"name": "", "email": "ana@example.com", "valid": true}], "pending": ""},
            "cc": {"tokens": [], "pending": ""},
            "bcc": {"tokens": [], "pending": ""},
        },
        "subject": subject,
        "body": body,
        "inReplyTo": "",
        "draftId": "",
        "updatedAt": "2026-12-14T00:00:00.000Z",
        "attachments": [],
    });
    store_set(store, DRAFT_KEY, &value.to_string());
}

#[derive(Clone, Debug)]
pub struct ConfirmOptions {
    pub title: String,
    pub confirm_label: String,
    pub cancel_label: String,
    pub destructive: bool,
}

#[derive(Clone, Debug)]
pub struct ModalCall {
    pub message: String,
    pub options: ConfirmOptions,
}

pub struct DraftApp {
    store: SharedStore,
    pub recips: RecipientsModel,
    pub subject: String,
    pub thread: String,
    pub body: String,
    pub pending_attachments: Vec<Value>,
    pub draft_state_text: String,
    pub offer_button: bool,
    pub offer_text: String,
    pending_offer: Option<Value>,
    begin_pending: bool,
    autosave_pending: bool,
    offer_shown: bool,
    modal_enabled: bool,
    pub modal_calls: Vec<ModalCall>,
    pending_modal: Option<Value>,
    pub native_confirm: usize,
}

impl DraftApp {
    pub fn boot(
        store: SharedStore,
        modal_enabled: bool,
        subject: &str,
        body: &str,
        in_reply_to: &str,
        attachments: Vec<Value>,
    ) -> Self {
        Self {
            store,
            recips: RecipientsModel::new(),
            subject: subject.to_string(),
            thread: in_reply_to.to_string(),
            body: body.to_string(),
            pending_attachments: attachments,
            draft_state_text: String::new(),
            offer_button: false,
            offer_text: String::new(),
            pending_offer: None,
            begin_pending: false,
            autosave_pending: false,
            offer_shown: false,
            modal_enabled,
            modal_calls: Vec::new(),
            pending_modal: None,
            native_confirm: 0,
        }
    }

    pub fn begin(&mut self) {
        self.pending_offer = store_get(&self.store, DRAFT_KEY)
            .and_then(|raw| serde_json::from_str(&raw).ok());
        self.begin_pending = true;
    }

    fn composer_has_intent(&self) -> bool {
        !self.recips.value_for("to").is_empty()
            || RecipientsModel::has_work_state(&self.recips.capture())
            || !self.subject.trim().is_empty()
            || !self.body.trim().is_empty()
    }

    fn in_progress(&self) -> bool {
        if !self.thread.trim().is_empty()
            || !self.subject.trim().is_empty()
            || !self.body.trim().is_empty()
            || RecipientsModel::has_work_state(&self.recips.capture())
        {
            return true;
        }
        !self.pending_attachments.is_empty()
    }

    fn show_offer(&mut self) {
        self.offer_shown = true;
        self.offer_button = true;
        self.offer_text = "Restore draft".to_string();
        self.draft_state_text.clear();
    }

    pub fn flush(&mut self) {
        if self.begin_pending {
            self.begin_pending = false;
            if let Some(data) = self.pending_offer.clone() {
                if RecipientsModel::can_restore(&data) {
                    if self.composer_has_intent() {
                        self.show_offer();
                    } else {
                        self.apply(&data);
                    }
                } else {
                    self.pending_offer = None;
                }
            }
        }
        if self.autosave_pending {
            self.autosave_pending = false;
            if self.pending_offer.is_some() && self.offer_shown {
                return;
            }
            let data = self.snapshot();
            store_set(&self.store, DRAFT_KEY, &data.to_string());
        }
    }

    pub fn autosave(&mut self) {
        if self.offer_shown && self.pending_offer.is_some() {
            return;
        }
        self.autosave_pending = true;
    }

    fn snapshot(&self) -> Value {
        let state = self.recips.capture();
        let heading = RecipientsModel::project(&state);
        json!({
            "accountId": ACCOUNT,
            "to": heading[0],
            "cc": heading[1],
            "bcc": heading[2],
            "recipients": state.to_json(),
            "subject": self.subject.clone(),
            "body": self.body.clone(),
            "inReplyTo": self.thread.clone(),
            "draftId": "",
            "updatedAt": "2026-12-14T00:00:00.000Z",
            "attachments": self.pending_attachments.clone(),
        })
    }

    pub fn record(&self) -> Option<Value> {
        let raw = store_get(&self.store, DRAFT_KEY)?;
        serde_json::from_str(&raw).ok()
    }

    fn apply(&mut self, data: &Value) {
        self.recips.restore(data);
        self.subject = json_str(data, "subject").to_string();
        self.thread = json_str(data, "inReplyTo").to_string();
        self.body = json_str(data, "body").to_string();
        self.pending_attachments = data
            .get("attachments")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.pending_offer = None;
        self.offer_shown = false;
        self.offer_button = false;
        self.offer_text.clear();
        self.draft_state_text = "Draft restored".to_string();
    }

    pub fn click_offer(&mut self) {
        if !self.offer_button {
            return;
        }
        let Some(data) = self.pending_offer.clone() else {
            return;
        };
        if !self.in_progress() {
            self.apply(&data);
            return;
        }
        if !self.modal_enabled {
            return;
        }
        let raw_subject = json_str(&data, "subject").trim();
        let subject = if raw_subject.is_empty() {
            "(No subject)"
        } else {
            raw_subject
        };
        let message = format!(
            "Restore “{subject}”? It replaces the recipient, subject and text in this composer. Your reply stays if you keep writing."
        );
        self.modal_calls.push(ModalCall {
            message,
            options: ConfirmOptions {
                title: "Replace the reply you are writing?".to_string(),
                confirm_label: "Replace with draft".to_string(),
                cancel_label: "Keep writing reply".to_string(),
                destructive: true,
            },
        });
        self.pending_modal = Some(data);
    }

    pub fn resolve_modal(&mut self, confirmed: bool) {
        if let Some(data) = self.pending_modal.take() {
            if confirmed {
                self.apply(&data);
            }
        }
    }

    pub fn clear_composer(&mut self) {
        self.subject.clear();
        self.thread.clear();
        self.body.clear();
        self.pending_attachments.clear();
    }
}

pub fn open_offer(store: SharedStore) -> DraftApp {
    let mut app = DraftApp::boot(
        store,
        true,
        "Re: Invoice 4471",
        "<p>Beta reply in progress</p>",
        "<message-4471@example>",
        Vec::new(),
    );
    app.begin();
    app.flush();
    assert!(app.offer_button, "the unsent draft is offered");
    assert_eq!(app.offer_text, "Restore draft");
    app
}
