use crate::apps_ui::batch_55::folder_root::recipients_model::RecipientsModel;
use crate::apps_ui::batch_55::folder_root::support::json_str;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub const ACCOUNT: &str = "account-1";
pub const DRAFT_KEY: &str = "gb-mail-draft:https://mail.example:account-1";

#[derive(Default)]
pub struct Store {
    data: BTreeMap<String, String>,
    failing: bool,
}

pub type SharedStore = Rc<RefCell<Store>>;

pub fn make_store() -> SharedStore {
    Rc::new(RefCell::new(Store::default()))
}

pub fn make_failing_store() -> SharedStore {
    Rc::new(RefCell::new(Store { data: BTreeMap::new(), failing: true }))
}

pub fn store_get(store: &SharedStore, key: &str) -> Option<String> {
    store.borrow().data.get(key).cloned()
}

pub fn store_set(store: &SharedStore, key: &str, value: &str) -> bool {
    let mut store = store.borrow_mut();
    if store.failing {
        return false;
    }
    store.data.insert(key.to_string(), value.to_string());
    true
}

#[derive(Clone, Debug)]
pub struct UploadCall {
    pub url: String,
    pub body: Value,
}

#[derive(Clone, Debug, Default)]
pub struct SaveResult {
    pub server_saved: bool,
    pub durable: bool,
}

pub struct App {
    store: SharedStore,
    pub recips: RecipientsModel,
    pub subject: String,
    body: String,
    in_reply_to: String,
    attachments: Vec<Value>,
    pending_attachments: Vec<Value>,
    pub status_text: String,
    pub status_kind: String,
    pub retry_offered: bool,
    pub calls: Vec<UploadCall>,
    pub closes: usize,
    timer_pending: bool,
    begin_pending: bool,
    pending_offer: Option<Value>,
    offer_shown: bool,
}

impl App {
    pub fn boot(store: SharedStore) -> Self {
        Self {
            store,
            recips: RecipientsModel::new(),
            subject: String::new(),
            body: String::new(),
            in_reply_to: String::new(),
            attachments: Vec::new(),
            pending_attachments: Vec::new(),
            status_text: String::new(),
            status_kind: String::new(),
            retry_offered: false,
            calls: Vec::new(),
            closes: 0,
            timer_pending: false,
            begin_pending: false,
            pending_offer: None,
            offer_shown: false,
        }
    }

    pub fn type_input(&mut self, name: &str, text: &str) {
        self.recips.type_text(name, text);
        self.timer_pending = true;
    }

    pub fn press_enter(&mut self, name: &str) {
        self.recips.press_enter(name);
        self.timer_pending = true;
    }

    pub fn compose_start(&mut self, name: &str) {
        self.recips.compose_start(name);
    }

    pub fn compose_end(&mut self, name: &str, text: &str) {
        self.recips.compose_end(name, text);
        self.timer_pending = true;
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
            "inReplyTo": self.in_reply_to.clone(),
            "draftId": "",
            "updatedAt": "2026-12-14T00:00:00.000Z",
            "attachments": self.attachments.clone(),
        })
    }

    fn write_local(&mut self, data: &Value) -> bool {
        let raw = data.to_string();
        store_set(&self.store, DRAFT_KEY, &raw)
    }

    fn show_local_failure(&mut self) {
        self.status_text = "Draft not kept on this device: the browser storage write failed. Your text stays in this window.".to_string();
        self.status_kind = "error".to_string();
        self.retry_offered = true;
        self.offer_shown = false;
    }

    fn report_local(&mut self, stored: bool) {
        if stored {
            self.status_text = "Draft kept on this device".to_string();
            self.status_kind = "saved".to_string();
            self.retry_offered = false;
            self.offer_shown = false;
        } else {
            self.show_local_failure();
        }
    }

    fn status(&mut self, text: &str, kind: &str) {
        self.status_text = text.to_string();
        self.status_kind = kind.to_string();
    }

    fn persist_local_silent(&mut self) {
        if self.pending_offer.is_some() {
            return;
        }
        let data = self.snapshot();
        self.write_local(&data);
    }

    pub fn flush(&mut self) {
        if self.begin_pending {
            self.begin_pending = false;
            if let Some(data) = self.pending_offer.clone() {
                if RecipientsModel::can_restore(&data) {
                    let has_intent = !self.recips.value_for("to").is_empty()
                        || !self.recips.has_invalid().is_empty()
                        || RecipientsModel::has_work_state(&self.recips.capture())
                        || !self.subject.trim().is_empty()
                        || !self.body.trim().is_empty()
                        || !self.pending_attachments.is_empty();
                    if has_intent {
                        self.offer_shown = true;
                        self.status_text.clear();
                        self.status_kind.clear();
                    } else {
                        self.apply(&data);
                    }
                } else {
                    self.pending_offer = None;
                }
            }
        }
        if self.timer_pending {
            self.timer_pending = false;
            if self.pending_offer.is_some() && self.offer_shown {
                return;
            }
            let data = self.snapshot();
            let stored = self.write_local(&data);
            self.report_local(stored);
        }
    }

    pub fn begin(&mut self) {
        self.pending_offer =
            store_get(&self.store, DRAFT_KEY).and_then(|raw| serde_json::from_str(&raw).ok());
        self.begin_pending = true;
    }

    fn apply(&mut self, data: &Value) {
        self.recips.restore(data);
        self.subject = json_str(data, "subject").to_string();
        self.in_reply_to = json_str(data, "inReplyTo").to_string();
        self.body = json_str(data, "body").to_string();
        self.attachments = data
            .get("attachments")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.pending_offer = None;
        self.offer_shown = false;
        self.status_text = "Draft restored".to_string();
        self.status_kind = "success".to_string();
    }

    pub fn record(&self) -> Option<Value> {
        let raw = store_get(&self.store, DRAFT_KEY)?;
        serde_json::from_str(&raw).ok()
    }

    fn upload_payload(data: &Value) -> Value {
        let mut payload = json!({
            "account_id": json_str(data, "accountId"),
            "to": json_str(data, "to"),
            "subject": json_str(data, "subject"),
            "body_html": json_str(data, "body"),
            "attachments": data.get("attachments").and_then(Value::as_array).cloned().unwrap_or_default()
                .into_iter().map(|item| json!({
                    "name": json_str(&item, "name"),
                    "type": json_str(&item, "type"),
                    "size": item.get("size").cloned().unwrap_or(json!(0)),
                })).collect::<Vec<_>>(),
        });
        let cc = json_str(data, "cc");
        if !cc.is_empty() {
            payload["cc"] = json!(cc);
        }
        let bcc = json_str(data, "bcc");
        if !bcc.is_empty() {
            payload["bcc"] = json!(bcc);
        }
        payload
    }

    fn save_outcome(&mut self, explicit: bool) -> SaveResult {
        let data = self.snapshot();
        let local_stored = self.write_local(&data);
        let mut result = SaveResult { server_saved: false, durable: local_stored };
        if !local_stored {
            self.show_local_failure();
            let payload = Self::upload_payload(&data);
            self.calls.push(UploadCall {
                url: "/api/email/draft/auto".to_string(),
                body: payload,
            });
            result.server_saved = true;
            result.durable = !RecipientsModel::has_pending_value(&data);
            return result;
        }
        let payload = Self::upload_payload(&data);
        self.calls.push(UploadCall {
            url: "/api/email/draft/auto".to_string(),
            body: payload,
        });
        result.server_saved = true;
        result.durable = true;
        if explicit {
            self.status("Draft saved", "success");
        } else {
            self.status("Draft saved", "success");
        }
        result
    }

    pub fn save(&mut self, explicit: bool) -> bool {
        self.save_outcome(explicit).server_saved
    }

    pub fn minimize(&mut self) -> SaveResult {
        let result = self.save_outcome(false);
        if result.durable {
            self.closes += 1;
        }
        result
    }

    pub fn blur(&mut self, name: &str) {
        self.recips.blur(name);
        self.persist_local_silent();
    }

    pub fn rotate(&mut self) {
        self.persist_local_silent();
    }

    pub fn interrupt(&mut self) {
        self.persist_local_silent();
    }
}
