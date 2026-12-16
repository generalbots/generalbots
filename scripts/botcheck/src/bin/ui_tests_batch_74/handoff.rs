use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Session {
    pub user_id: String,
    pub session_id: String,
    pub organization_id: String,
    pub bot_id: String,
}

impl Session {
    pub fn new(user: &str, session: &str, org: &str, bot: &str) -> Self {
        Self {
            user_id: user.to_string(),
            session_id: session.to_string(),
            organization_id: org.to_string(),
            bot_id: bot.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct QueueRow {
    pub id: String,
    pub user_name: String,
    pub agent_id: String,
    pub agent_name: String,
    pub channel: String,
    pub status: String,
    pub wait_seconds: i64,
}

impl QueueRow {
    pub fn new(id: &str, user_name: &str) -> Self {
        Self {
            id: id.to_string(),
            user_name: user_name.to_string(),
            agent_id: String::new(),
            agent_name: String::new(),
            channel: String::new(),
            status: String::new(),
            wait_seconds: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AgentRow {
    pub id: String,
    pub name: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct TransferEventInput {
    pub id: String,
    pub kind: String,
    pub created_at: String,
    pub payload_agent_name: String,
    pub payload_reason: String,
}

#[derive(Clone, Debug)]
pub struct TransferSuccess {
    pub queue: Option<QueueRow>,
    pub event: Option<TransferEventInput>,
}

#[derive(Clone, Debug)]
pub struct ApiRequest {
    pub url: String,
    pub body: Value,
}

#[derive(Clone, Debug)]
pub struct ThreadEvent {
    pub key: String,
    pub text: String,
}

#[derive(Clone, Debug)]
struct DraftValues {
    agent: String,
    reason: String,
    notes: String,
}

#[derive(Clone, Debug)]
struct DraftEntry {
    values: DraftValues,
    token: u64,
}

#[derive(Clone, Debug)]
struct Dialog {
    id: String,
    scope: String,
    token: u64,
}

#[derive(Clone, Debug)]
struct TransferEvent {
    key: String,
    queue_id: String,
    agent_name: String,
    channel: String,
    reason: String,
    created_at: String,
}

#[derive(Clone, Debug)]
struct PendingCall {
    id: String,
    dialog_token: u64,
    dialog_scope: String,
    sent_token: u64,
    reason_text: String,
    agent_name: String,
    item_user_name: String,
    item_channel: String,
}

pub struct HandoffHarness {
    pub session: Session,
    pub state_queue: Vec<QueueRow>,
    pub state_agents: Vec<AgentRow>,
    pub state_current: Option<QueueRow>,
    pub modal_display: String,
    pub current_transfer_id: Option<String>,
    pub agent_value: String,
    pub agent_label: String,
    pub reason_value: String,
    pub reason_label: String,
    pub notes_value: String,
    pub status_text: String,
    pub state_data: String,
    pub confirm_disabled: bool,
    pub active_element: String,
    pub thread_events: Vec<ThreadEvent>,
    pub requests: Vec<ApiRequest>,
    pub load_queue_calls: usize,
    pub load_agents_calls: usize,
    reason_options: Vec<String>,
    drafts: HashMap<String, DraftEntry>,
    pending: HashMap<String, Dialog>,
    events: HashMap<String, TransferEvent>,
    active: Option<Dialog>,
    transfer_workspace: String,
    next_token: u64,
    opener: String,
    calls: Vec<PendingCall>,
}

pub fn time_label(value: &str) -> String {
    if value.len() >= 19 {
        if let (Ok(hour), Ok(minute), Ok(second)) = (
            value.get(11..13).unwrap_or("").parse::<u32>(),
            value.get(14..16).unwrap_or("").parse::<u32>(),
            value.get(17..19).unwrap_or("").parse::<u32>(),
        ) {
            let suffix = if hour < 12 { "AM" } else { "PM" };
            let shown = match hour % 12 {
                0 => 12,
                other => other,
            };
            return format!("{shown}:{minute:02}:{second:02} {suffix}");
        }
    }
    String::new()
}

impl HandoffHarness {
    pub fn new(session: Session) -> Self {
        let mut harness = Self {
            session,
            state_queue: Vec::new(),
            state_agents: Vec::new(),
            state_current: None,
            modal_display: "none".to_string(),
            current_transfer_id: None,
            agent_value: String::new(),
            agent_label: String::new(),
            reason_value: String::new(),
            reason_label: String::new(),
            notes_value: String::new(),
            status_text: String::new(),
            state_data: String::new(),
            confirm_disabled: false,
            active_element: String::new(),
            thread_events: Vec::new(),
            requests: Vec::new(),
            load_queue_calls: 0,
            load_agents_calls: 0,
            reason_options: Vec::new(),
            drafts: HashMap::new(),
            pending: HashMap::new(),
            events: HashMap::new(),
            active: None,
            transfer_workspace: String::new(),
            next_token: 1,
            opener: String::new(),
            calls: Vec::new(),
        };
        harness.transfer_workspace = harness.workspace_identity();
        harness
    }

    pub fn set_reason_options(&mut self, options: &[&str]) {
        self.reason_options = options.iter().map(|value| value.to_string()).collect();
    }

    pub fn set_agent_value(&mut self, value: &str) {
        self.agent_value = value.to_string();
    }

    pub fn set_reason_value(&mut self, value: &str) {
        self.reason_value = value.to_string();
    }

    pub fn set_notes(&mut self, value: &str) {
        self.notes_value = value.to_string();
    }

    pub fn choose_agent(&mut self, value: &str, label: &str) {
        self.agent_value = value.to_string();
        self.agent_label = if value.is_empty() {
            String::new()
        } else {
            label.to_string()
        };
    }

    pub fn choose_reason(&mut self, value: &str, label: &str) {
        self.reason_value = value.to_string();
        self.reason_label = if value.is_empty() {
            String::new()
        } else {
            label.to_string()
        };
    }

    fn workspace_identity(&self) -> String {
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}",
            self.session.user_id,
            self.session.session_id,
            self.session.organization_id,
            self.session.bot_id
        )
    }

    fn current_values(&self) -> DraftValues {
        DraftValues {
            agent: self.agent_value.clone(),
            reason: self.reason_value.clone(),
            notes: self.notes_value.clone(),
        }
    }

    fn capture_draft(&mut self, id: &str) -> u64 {
        let draft = self.current_values();
        if let Some(previous) = self.drafts.get(id) {
            if previous.values.agent == draft.agent
                && previous.values.reason == draft.reason
                && previous.values.notes == draft.notes
            {
                return previous.token;
            }
        }
        let token = self.next_token;
        self.next_token += 1;
        self.drafts.insert(
            id.to_string(),
            DraftEntry {
                values: draft,
                token,
            },
        );
        token
    }

    fn sync_transfer_workspace(&mut self) {
        let scope = self.workspace_identity();
        if scope == self.transfer_workspace {
            return;
        }
        self.transfer_workspace = scope;
        self.drafts.clear();
        self.pending.clear();
        self.events.clear();
        self.agent_value.clear();
        self.reason_value.clear();
        self.notes_value.clear();
        self.close_transfer_modal(false);
    }

    pub fn open_transfer(&mut self, id: &str) {
        self.sync_transfer_workspace();
        if let Some(active) = self.active.clone() {
            self.capture_draft(&active.id);
        }
        let token = self.next_token;
        self.next_token += 1;
        let active = Dialog {
            id: id.to_string(),
            scope: self.transfer_workspace.clone(),
            token,
        };
        self.active = Some(active.clone());
        self.opener = self.active_element.clone();
        self.current_transfer_id = Some(id.to_string());
        self.modal_display = "flex".to_string();
        let draft = self.drafts.get(id).map(|entry| entry.values.clone());
        let default_reason = match self.reason_options.first() {
            Some(value) => value.clone(),
            None => String::new(),
        };
        self.reason_value = match &draft {
            Some(values) if !values.reason.is_empty() => values.reason.clone(),
            _ => default_reason,
        };
        self.notes_value = match &draft {
            Some(values) => values.notes.clone(),
            None => String::new(),
        };
        self.agent_value = match &draft {
            Some(values) => values.agent.clone(),
            None => String::new(),
        };
        self.confirm_disabled = self.pending.contains_key(id);
        self.status_text.clear();
        let preview_state = if self.pending.contains_key(id) {
            "pending"
        } else {
            "proposed"
        };
        self.state_data = preview_state.to_string();
        self.active_element = "transferAgentSelect".to_string();
        let _ = active;
    }

    pub fn close_transfer_modal(&mut self, preserve: bool) {
        if let Some(active) = self.active.clone() {
            if preserve && active.scope == self.workspace_identity() {
                self.capture_draft(&active.id);
            }
        }
        self.active = None;
        self.modal_display = "none".to_string();
        self.current_transfer_id = None;
        self.active_element = self.opener.clone();
        self.opener.clear();
    }

    pub fn confirm_transfer(&mut self) -> Option<usize> {
        self.sync_transfer_workspace();
        let dialog = self.active.clone()?;
        if self.pending.contains_key(&dialog.id) {
            return None;
        }
        let id = dialog.id.clone();
        if self.agent_value.is_empty() {
            self.status_text = "Select agent…".to_string();
            self.active_element = "transferAgentSelect".to_string();
            return None;
        }
        let item = self
            .state_queue
            .iter()
            .find(|row| row.id == id)
            .cloned();
        let item_user_name = item
            .as_ref()
            .map(|row| row.user_name.clone())
            .unwrap_or_default();
        let item_channel = item
            .as_ref()
            .map(|row| row.channel.clone())
            .unwrap_or_default();
        let reason_text = self.reason_label.clone();
        let sent_token = self.capture_draft(&id);
        let sent = match self.drafts.get(&id) {
            Some(entry) => entry.values.clone(),
            None => self.current_values(),
        };
        let agent_name = if self.agent_label.is_empty() {
            sent.agent.clone()
        } else {
            self.agent_label.clone()
        };
        self.pending.insert(id.clone(), dialog.clone());
        self.confirm_disabled = true;
        self.state_data = "pending".to_string();
        self.status_text = "Pending".to_string();
        let body = json!({
            "agent_id": sent.agent,
            "reason": sent.reason,
            "notes": sent.notes
        });
        let index = self.requests.len();
        self.requests.push(ApiRequest {
            url: format!("/api/handoff/transfer/{id}"),
            body,
        });
        self.calls.push(PendingCall {
            id,
            dialog_token: dialog.token,
            dialog_scope: dialog.scope,
            sent_token,
            reason_text,
            agent_name,
            item_user_name,
            item_channel,
        });
        Some(index)
    }

    fn append_timeline(&mut self, transfer: &TransferEvent) {
        let item = match &self.state_current {
            Some(row) => row,
            None => return,
        };
        if transfer.queue_id != item.id {
            return;
        }
        if self
            .thread_events
            .iter()
            .any(|event| event.key == transfer.key)
        {
            return;
        }
        let reason_part = if transfer.reason.is_empty() {
            String::new()
        } else {
            format!(" · {}", transfer.reason)
        };
        let text = format!(
            "Transfer event Accepted · {} · {}{} {}",
            if transfer.agent_name.is_empty() {
                "—".to_string()
            } else {
                transfer.agent_name.clone()
            },
            transfer.channel,
            reason_part,
            time_label(&transfer.created_at)
        );
        self.thread_events.push(ThreadEvent {
            key: transfer.key.clone(),
            text,
        });
    }

    fn append_last_transfer(&mut self, id: &str) {
        let transfer = match self.events.get(id) {
            Some(event) => event.clone(),
            None => return,
        };
        if transfer.queue_id != id {
            return;
        }
        self.append_timeline(&transfer);
    }

    pub fn open_conversation(&mut self, id: &str) {
        self.state_current = self
            .state_queue
            .iter()
            .find(|row| row.id == id)
            .cloned();
        self.thread_events.clear();
    }

    pub fn append_conversation_events(&mut self, events: &[TransferEventInput]) {
        for event in events {
            if event.kind != "transferred" {
                continue;
            }
            let current = match &self.state_current {
                Some(row) => row.clone(),
                None => continue,
            };
            let transfer = TransferEvent {
                key: event.id.clone(),
                queue_id: current.id.clone(),
                agent_name: event.payload_agent_name.clone(),
                channel: current.channel.clone(),
                reason: event.payload_reason.clone(),
                created_at: event.created_at.clone(),
            };
            self.append_timeline(&transfer);
        }
        if let Some(current) = self.state_current.clone() {
            self.append_last_transfer(&current.id);
        }
    }

    fn adopt_queue_entry(&mut self, entry: QueueRow) {
        if let Some(index) = self
            .state_queue
            .iter()
            .position(|row| row.id == entry.id)
        {
            self.state_queue[index] = entry.clone();
        } else {
            self.state_queue.insert(0, entry.clone());
        }
        let matches_current = self
            .state_current
            .as_ref()
            .map(|row| row.id == entry.id)
            .unwrap_or(false);
        if matches_current {
            self.state_current = Some(entry);
        }
    }

    fn refresh_owner(&mut self, id: &str) {
        self.load_queue_calls += 1;
        self.load_agents_calls += 1;
        let latest = self
            .state_queue
            .iter()
            .find(|row| row.id == id)
            .cloned();
        if let Some(latest) = latest {
            let matches_current = self
                .state_current
                .as_ref()
                .map(|row| row.id == id)
                .unwrap_or(false);
            if matches_current {
                self.state_current = Some(latest);
            }
        }
    }

    pub fn complete_success(&mut self, index: usize, result: TransferSuccess) {
        let call = match self.calls.get(index).cloned() {
            Some(value) => value,
            None => return,
        };
        if call.dialog_scope == self.workspace_identity() {
            if let Some(event) = result.event {
                let last = TransferEvent {
                    key: event.id,
                    queue_id: call.id.clone(),
                    agent_name: if event.payload_agent_name.is_empty() {
                        call.agent_name.clone()
                    } else {
                        event.payload_agent_name
                    },
                    channel: call.item_channel.clone(),
                    reason: call.reason_text.clone(),
                    created_at: event.created_at,
                };
                self.events.insert(call.id.clone(), last.clone());
                self.append_timeline(&last);
            }
            let updated = result.queue;
            if let Some(entry) = updated.clone() {
                self.adopt_queue_entry(entry);
            }
            let owns_dialog = self
                .active
                .as_ref()
                .map(|dialog| dialog.token == call.dialog_token)
                .unwrap_or(false);
            let sent_matches = self
                .drafts
                .get(&call.id)
                .map(|entry| entry.token == call.sent_token)
                .unwrap_or(false);
            if sent_matches {
                self.drafts.remove(&call.id);
            }
            if owns_dialog {
                self.state_data = "accepted".to_string();
                self.close_transfer_modal(false);
            }
            let label = if call.item_user_name.is_empty() {
                call.id.clone()
            } else {
                call.item_user_name.clone()
            };
            let _ = format!("{label} transferred to {}.", call.agent_name);
            if updated.is_none() {
                self.refresh_owner(&call.id);
            }
        }
        if self
            .pending
            .get(&call.id)
            .map(|dialog| dialog.token == call.dialog_token)
            .unwrap_or(false)
        {
            self.pending.remove(&call.id);
            let active_matches = self
                .active
                .as_ref()
                .map(|dialog| dialog.id == call.id)
                .unwrap_or(false);
            if active_matches {
                self.confirm_disabled = false;
            }
        }
    }

    pub fn fail_transfer(&mut self, index: usize, status: Option<u16>, message: &str) {
        let call = match self.calls.get(index).cloned() {
            Some(value) => value,
            None => return,
        };
        if call.dialog_scope == self.workspace_identity() {
            let active_matches = self
                .active
                .as_ref()
                .map(|dialog| dialog.token == call.dialog_token)
                .unwrap_or(false);
            if active_matches {
                self.state_data = "proposed".to_string();
                self.status_text = if status == Some(409) {
                    "The recipient became unavailable. The draft and original owner are unchanged."
                        .to_string()
                } else {
                    format!("Transfer failed: {message}")
                };
                self.active_element = "transfer-preview-status".to_string();
            }
            if status == Some(409) {
                self.refresh_owner(&call.id);
            }
        }
        if self
            .pending
            .get(&call.id)
            .map(|dialog| dialog.token == call.dialog_token)
            .unwrap_or(false)
        {
            self.pending.remove(&call.id);
            let active_matches = self
                .active
                .as_ref()
                .map(|dialog| dialog.id == call.id)
                .unwrap_or(false);
            if active_matches {
                self.confirm_disabled = false;
            }
        }
    }
}
